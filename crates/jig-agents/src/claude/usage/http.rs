use std::error::Error;
use std::io;
use std::time::Duration;

use crate::agent_provider::Retry;
use reqwest::{Client, StatusCode, header};
use serde_json::Value;

pub(super) const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";
const RESPONSE_LIMIT: usize = 64 * 1024;

pub(super) fn client() -> Result<Client, String> {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(5))
        .connect_timeout(Duration::from_secs(3))
        .user_agent(concat!("jig/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| "Could not initialize Claude usage HTTP client".into())
}

#[derive(Debug)]
pub(super) struct Failure {
    pub message: String,
    pub retry: Retry,
}

impl From<&str> for Failure {
    fn from(message: &str) -> Self {
        Self {
            message: message.to_owned(),
            retry: Retry::Never,
        }
    }
}

impl Failure {
    fn transport(error: reqwest::Error, message: &str) -> Self {
        let mut failure = Self::from(message);
        if error.is_timeout() || transient_io_error(&error) {
            failure.retry = Retry::Transient;
        }
        failure
    }
}

// Connection and body errors include permanent TLS and protocol failures.
// Retry only when the underlying I/O cause identifies an interrupted transfer.
fn transient_io_error(error: &reqwest::Error) -> bool {
    let mut cause = error.source();
    while let Some(source) = cause {
        if let Some(io) = source.downcast_ref::<io::Error>() {
            return matches!(
                io.kind(),
                io::ErrorKind::ConnectionReset
                    | io::ErrorKind::ConnectionAborted
                    | io::ErrorKind::BrokenPipe
                    | io::ErrorKind::Interrupted
            );
        }
        cause = source.source();
    }
    false
}

pub(super) async fn fetch(
    client: &Client,
    token: &str,
    url: &str,
    cancelled: &(dyn Fn() -> bool + Sync),
) -> Result<Value, Failure> {
    let request = async {
        let mut authorization = header::HeaderValue::from_str(&format!("Bearer {token}"))
            .map_err(|_| "Claude OAuth token is not a valid HTTP credential")?;
        authorization.set_sensitive(true);
        let mut response = client
            .get(url)
            .header(header::AUTHORIZATION, authorization)
            .header("anthropic-beta", "oauth-2025-04-20")
            .header(header::ACCEPT, "application/json")
            .send()
            .await
            .map_err(|e| Failure::transport(e, "Claude usage request failed or timed out"))?;
        match response.status() {
            StatusCode::OK => {}
            StatusCode::UNAUTHORIZED => {
                return Err("Claude login expired; sign in again with Claude".into());
            }
            StatusCode::FORBIDDEN => {
                return Err("Claude login cannot read subscription usage".into());
            }
            StatusCode::TOO_MANY_REQUESTS => {
                return Err("Claude usage is rate limited; try again later".into());
            }
            status => {
                let retry = if matches!(status.as_u16(), 408 | 500 | 502..=504)
                    && !response.headers().contains_key(header::RETRY_AFTER)
                {
                    Retry::Transient
                } else {
                    Retry::Never
                };
                return Err(Failure {
                    message: format!("Claude usage request returned HTTP {}", status.as_u16()),
                    retry,
                });
            }
        }
        let mut body = Vec::new();
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|e| Failure::transport(e, "Could not read Claude usage response"))?
        {
            if chunk.len() > RESPONSE_LIMIT.saturating_sub(body.len()) {
                return Err("Claude usage response exceeded the size limit".into());
            }
            body.extend_from_slice(&chunk);
        }
        serde_json::from_slice(&body).map_err(|_| "Claude usage response was not valid JSON".into())
    };
    tokio::pin!(request);
    loop {
        if cancelled() {
            return Err(super::CANCELLED.into());
        }
        tokio::select! {
            result = &mut request => return result,
            () = tokio::time::sleep(Duration::from_millis(25)) => {},
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::dns::{Name, Resolve, Resolving};
    use std::sync::Arc;

    // Inject typed causes through reqwest's connector without contacting a server.
    struct FailingResolver(io::ErrorKind);

    impl Resolve for FailingResolver {
        fn resolve(&self, _: Name) -> Resolving {
            let kind = self.0;
            Box::pin(async move { Err(io::Error::from(kind).into()) })
        }
    }

    #[test]
    fn connection_phase_alone_does_not_authorize_retries() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        for (cause, expected) in [
            // rustls wraps certificate validation errors as InvalidData.
            (io::ErrorKind::InvalidData, Retry::Never),
            (io::ErrorKind::PermissionDenied, Retry::Never),
            (io::ErrorKind::Other, Retry::Never),
            (io::ErrorKind::TimedOut, Retry::Transient),
            (io::ErrorKind::ConnectionReset, Retry::Transient),
            (io::ErrorKind::ConnectionAborted, Retry::Transient),
            (io::ErrorKind::BrokenPipe, Retry::Transient),
            (io::ErrorKind::Interrupted, Retry::Transient),
        ] {
            let client = Client::builder()
                .no_proxy()
                .dns_resolver(Arc::new(FailingResolver(cause)))
                .build()
                .unwrap();
            let error = runtime
                .block_on(client.get("https://example.invalid/usage").send())
                .unwrap_err();
            assert!(error.is_connect(), "{cause:?}");
            assert_eq!(
                Failure::transport(error, "request failed").retry,
                expected,
                "{cause:?}"
            );
        }
    }
}
