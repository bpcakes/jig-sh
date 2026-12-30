use std::ffi::OsStr;
use std::io::{BufRead, Write};
use std::path::Path;
use std::time::Duration;

use jig_owned_process::interaction::OwnedProcessTreeInteractionError;
use serde_json::{Value as JsonValue, json};

use super::{
    APP_SERVER_INSPECTION_CANCELLED, AppServerAccountResponse, AppServerProtocol,
    app_server_exchange, response_result, run_app_server,
};
use crate::agent_provider::Retry;

pub(super) fn account_attempt(
    home: &Path,
    codex_bin: &OsStr,
    include_usage: bool,
    timeout: Duration,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> (
    Result<AppServerAccountResponse, OwnedProcessTreeInteractionError>,
    Retry,
) {
    let mut retry = Retry::Never;
    let result = run_app_server(home, codex_bin, timeout, |stdin, stdout, deadline| {
        app_server_exchange(stdin, stdout, deadline, cancelled, |protocol| {
            let result = protocol.account(include_usage);
            retry = protocol.retry.unwrap_or(Retry::Never);
            result
        })
    });
    (result, retry)
}

fn rpc_retry(error: &JsonValue) -> Retry {
    // Classify only explicit temporary failures before converting RPC
    // errors to display strings. Unknown errors get no short retry.
    match error["data"]["statusCode"]
        .as_i64()
        .or_else(|| error["code"].as_i64())
    {
        Some(408 | 500 | 502..=504) => Retry::Transient,
        Some(code) if code < 0 && error["message"] == "temporarily unavailable" => Retry::Transient,
        _ => Retry::Never,
    }
}

impl<W: Write, R: BufRead> AppServerProtocol<'_, W, R> {
    // Retrying reissues both requests. A permanent failure on either one
    // vetoes the retry, regardless of which response arrived first.
    pub(super) fn classified_result(
        &mut self,
        response: JsonValue,
        method: &str,
    ) -> Result<JsonValue, String> {
        let retry = response.get("error").map(rpc_retry).unwrap_or(Retry::Never);
        response_result(response, method).inspect_err(|_| {
            if self.retry != Some(Retry::Never) {
                self.retry = Some(retry);
            }
        })
    }

    fn read_account_response(&mut self) -> Result<JsonValue, String> {
        // Only a timeout marks the read itself transient. Do not let a previous
        // RPC's status turn invalid framing, JSON or EOF into a retry.
        let previous = self.retry.take();
        let response = self.read_next_response();
        self.retry = match (previous, response.is_err(), self.retry) {
            (Some(Retry::Never), _, _) | (_, true, None) => Some(Retry::Never),
            (prior, _, current) => current.or(prior),
        };
        response
    }

    pub(super) fn account(
        &mut self,
        include_usage: bool,
    ) -> Result<AppServerAccountResponse, String> {
        self.initialize()?;
        self.ensure_active()?;
        self.write_message(&json!({
            "method": "account/read",
            "id": 1,
            "params": { "refreshToken": false }
        }))?;
        if include_usage {
            self.ensure_active()?;
            self.write_message(&json!({
                "method": "account/rateLimits/read",
                "id": 2,
                "params": {}
            }))?;
        }

        let mut account = None;
        let mut rate_limits = None;
        let mut usage_complete = !include_usage;
        let mut usage_error = None;
        while account.is_none() || !usage_complete {
            let response = match self.read_account_response() {
                Ok(response) => response,
                Err(error)
                    if account.is_some()
                        && !usage_complete
                        && error != APP_SERVER_INSPECTION_CANCELLED =>
                {
                    usage_error = Some(format!("account/rateLimits/read unavailable: {error}"));
                    break;
                }
                Err(error) => {
                    account = Some(Err(error));
                    break;
                }
            };
            match response.get("id").and_then(JsonValue::as_u64) {
                Some(1) => {
                    let result = self.classified_result(response, "account/read");
                    // A transient account failure still needs the in-flight usage
                    // response before we can decide whether to retry.
                    if let Err(error) = &result
                        && self.retry == Some(Retry::Never)
                    {
                        return Err(error.clone());
                    }
                    if result
                        .as_ref()
                        .is_ok_and(|r| r.get("account").is_some_and(JsonValue::is_null))
                    {
                        usage_complete = true;
                        rate_limits = None;
                        usage_error = None;
                    }
                    account = Some(result);
                }
                Some(2) if include_usage => {
                    usage_complete = true;
                    match self.classified_result(response, "account/rateLimits/read") {
                        Ok(result) => rate_limits = Some(result),
                        Err(error) => usage_error = Some(error),
                    }
                }
                _ => {}
            }
        }

        let account = account.expect("account response checked above");
        // An account error bypasses normal usage rendering. A successful RPC
        // with no usable quota payload must still veto a retry of the pair.
        if account.is_err()
            && let Some(limits) = &rate_limits
        {
            let buckets = super::super::inspection::normalize_rate_limits(limits);
            if !crate::selection::usable_quota(&buckets, "codex", chrono::Utc::now().timestamp()) {
                self.retry = Some(Retry::Never);
            }
        }
        Ok(AppServerAccountResponse {
            account: account?,
            rate_limits,
            usage_error,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_second_response_vetoes_a_transient_first_failure() {
        let oversized = "x".repeat(super::super::APP_SERVER_PROTOCOL_MESSAGE_LIMIT + 1);
        for id in [1, 2] {
            for bad in ["not-json", &oversized, ""] {
                let input = format!(
                    "{}\n{}\n{bad}\n",
                    json!({"id":0,"result":{}}),
                    json!({"id":id,"error":{"code":503}})
                );
                let mut protocol =
                    AppServerProtocol::new(std::io::sink(), input.as_bytes(), None, &|| false);
                assert!(protocol.account(true).is_err());
                assert_eq!(protocol.retry, Some(Retry::Never));
            }
        }
    }

    #[test]
    fn transient_account_failure_requires_a_usable_usage_result_or_transient_error() {
        let account = json!({"id":1, "error":{"code":503}});
        for (result, expected) in [
            (json!({}), Retry::Never),
            (
                json!({"rateLimits":{"primary":{"usedPercent":-1}}}),
                Retry::Never,
            ),
            (
                json!({"rateLimits":{"primary":{"usedPercent":5},"secondary":{"usedPercent":"invalid"}}}),
                Retry::Never,
            ),
            (
                json!({"rateLimits":{"primary":{"usedPercent":5,"windowDurationMins":0}}}),
                Retry::Never,
            ),
            (
                json!({"rateLimits":{"primary":{"usedPercent":"unknown"}}}),
                Retry::Never,
            ),
            (
                json!({"rateLimits":{"primary":{"usedPercent":15}}}),
                Retry::Transient,
            ),
        ] {
            let usage = json!({"id":2,"result":result});
            for (first, second) in [(&usage, &account), (&account, &usage)] {
                let input = format!("{}\n{first}\n{second}\n", json!({"id":0,"result":{}}));
                let mut protocol =
                    AppServerProtocol::new(std::io::sink(), input.as_bytes(), None, &|| false);
                assert!(protocol.account(true).is_err());
                assert_eq!(protocol.retry, Some(expected), "{input}");
            }
        }
    }

    #[test]
    fn both_concurrent_rpcs_must_allow_a_retry_in_either_order() {
        for (account_code, usage_code, expected) in [
            (503, 429, Retry::Never),
            (503, 403, Retry::Never),
            (403, 503, Retry::Never),
            (503, 502, Retry::Transient),
        ] {
            let account = json!({"id":1, "error":{"code":account_code}});
            let usage = json!({"id":2, "error":{"data":{"statusCode":usage_code}}});
            for (first, second) in [(&usage, &account), (&account, &usage)] {
                let input = format!("{}\n{first}\n{second}\n", json!({"id":0,"result":{}}));
                let mut protocol =
                    AppServerProtocol::new(std::io::sink(), input.as_bytes(), None, &|| false);
                assert!(protocol.account(true).is_err());
                assert_eq!(protocol.retry, Some(expected), "{input}");
            }
        }
    }
}
