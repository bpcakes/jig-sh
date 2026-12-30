//! Internal provider boundary for agent homes and transparent launches.
//!
//! Providers own discovery, credentials, configuration identity, and report schemas.
//! The CLI owns orchestration; terminal code receives only display metadata and updates.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::Result;
use serde_json::{Value, json};

pub struct Metadata {
    pub command: &'static str,
    pub homes_command: &'static str,
    pub name: &'static str,
    pub executable: &'static str,
    pub executable_env: &'static str,
    pub usage: bool,
    /// Whether plain home listings inspect accounts (rather than only directories).
    pub inspect_on_list: bool,
    pub subscription_bucket: Option<&'static str>,
}

impl Metadata {
    pub fn executable(&self) -> OsString {
        std::env::var_os(self.executable_env).unwrap_or_else(|| self.executable.into())
    }
}

pub struct Choice<H> {
    pub selection: H,
    pub path: PathBuf,
    pub name: String,
    pub current: bool,
    pub auto_excluded: bool,
    pub details: Vec<(String, String)>,
}

pub struct Discovery<H> {
    pub choices: Vec<Choice<H>>,
    pub warnings: Vec<String>,
    pub inspection: Option<Box<dyn HomeInspection>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InspectionMode {
    Interactive,
    Headless,
}

/// Only providers can positively identify a short-lived inspection failure.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Retry {
    Never,
    Transient,
}

/// Emits normalized, secret-free reports keyed by original discovery index.
/// Implementations must observe cancellation and retire their children before returning.
pub trait HomeInspection: Send + Sync {
    /// Indices refer to the original discovery. Providers opting into short
    /// retries must filter work before reading credentials or starting probes.
    fn inspect_selected(
        &self,
        _indices: &[usize],
        emit: &mut dyn FnMut(usize, Value, Retry) -> Result<(), String>,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<(), String> {
        // Legacy inspectors run once and never schedule a second pass.
        self.inspect(
            &mut |index, details| emit(index, details, Retry::Never),
            cancelled,
        )
    }

    /// True if an error returned by the worker prevents safe handoff. Providers
    /// with this contract report ordinary unavailable quota in per-home updates.
    fn error_blocks_handoff(&self) -> bool {
        false
    }

    fn inspect(
        &self,
        emit: &mut dyn FnMut(usize, Value) -> Result<(), String>,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<(), String>;
}

/// A malformed window makes an inspection partial even when its siblings
/// are usable. Keep those readings available to all report consumers.
pub(crate) fn inspection_is_partial(details: &Value) -> bool {
    !details["inspection_error"].is_null()
        || !details["usage_error"].is_null()
        || details["rate_limits"].as_array().is_some_and(|buckets| {
            buckets.iter().any(|bucket| {
                ["primary", "secondary"]
                    .iter()
                    .any(|key| bucket[key]["invalid"] == true)
            })
        })
}

/// Common display fields for transparent agent launches. The executable
/// key and configuration fields are part of each provider's CLI contract.
pub(crate) fn command_report<'a>(
    command: &str,
    home: &Path,
    executable_key: &str,
    executable: &OsStr,
    args: impl Iterator<Item = &'a OsStr>,
) -> Value {
    let mut representation_lossy = home.to_str().is_none() || executable.to_str().is_none();
    let args = args
        .map(|arg| {
            representation_lossy |= arg.to_str().is_none();
            arg.to_string_lossy()
        })
        .collect::<Vec<_>>();
    json!({
        "schema_version": 1,
        "ok": true,
        "command": command,
        "dry_run": true,
        "home": home.to_string_lossy(),
        (executable_key): executable.to_string_lossy(),
        "args": args,
        "representation_lossy": representation_lossy,
    })
}

pub struct PreparedLaunch {
    pub command: Command,
    pub report: Value,
    pub error_context: String,
    pub launch_check: Option<LaunchCheck>,
}

/// A provider may verify the installed executable immediately before a real
/// handoff. The CLI supervises the probe and never runs it for a preview.
pub type LaunchCheck = Box<dyn FnOnce(&std::ffi::OsStr, &(dyn Fn() -> bool + Sync)) -> Result<()>>;

/// Configuration and credential identity are independent of picker formatting.
pub struct AutoIdentity {
    pub weight_name: String,
    pub credential_mode: Option<&'static str>,
}

pub trait AgentProvider {
    type Home;
    const METADATA: Metadata;

    fn resolve(&self, input: &Path) -> Result<Self::Home>;
    fn discover(&self, mode: InspectionMode) -> Result<Discovery<Self::Home>>;
    fn discover_with_cancellation(
        &self,
        mode: InspectionMode,
        _cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<Discovery<Self::Home>> {
        self.discover(mode)
    }
    fn auto_identity(&self, choice: &Choice<Self::Home>) -> AutoIdentity {
        AutoIdentity {
            weight_name: choice.name.clone(),
            credential_mode: None,
        }
    }

    /// Recheck a choice after the interactive wait, retaining provider-specific modes.
    fn revalidate(&self, home: &Self::Home) -> Result<Self::Home>;
    /// Recheck whether a validated choice is excluded from automatic selection.
    fn is_auto_excluded(&self, _home: &Self::Home) -> bool {
        false
    }
    /// Prepare exact argv/environment and a display-only report without spawning or reading auth.
    fn prepare(&self, home: &Self::Home, args: &[OsString]) -> Result<PreparedLaunch>;
    /// Providers retain their established report schema and inspection scheduling policy.
    fn homes_report(
        &self,
        usage: bool,
        cancelled: &(dyn Fn() -> bool + Sync),
        progress: &mut dyn FnMut(usize, usize),
    ) -> Result<Value>;
}

/// Optional capability: resolving sessions is not required of every agent provider.
pub trait SessionProvider: AgentProvider {
    /// Implementations must observe cancellation and retire their children before returning.
    fn resolve_session(
        &self,
        session: &str,
        cancelled: &(dyn Fn() -> bool + Sync),
        progress: &mut dyn FnMut(usize, usize),
    ) -> Result<Self::Home>;
}
