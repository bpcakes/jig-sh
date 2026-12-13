//! Internal provider boundary for agent homes and transparent launches.
//!
//! Providers own discovery, credentials, configuration identity, and report schemas.
//! The CLI owns orchestration; terminal code receives only display metadata and updates.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::Result;
use serde_json::Value;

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

/// Emits normalized, secret-free reports keyed by original discovery index.
/// Implementations must observe cancellation and retire their children before returning.
pub trait HomeInspection: Send + Sync {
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

pub struct PreparedLaunch {
    pub command: Command,
    pub report: Value,
    pub error_context: String,
    pub launch_check: Option<LaunchCheck>,
}

/// A provider may verify the installed executable immediately before a real
/// handoff. The CLI supervises the probe and never runs it for a preview.
pub type LaunchCheck = Box<dyn FnOnce(&std::ffi::OsStr, &(dyn Fn() -> bool + Sync)) -> Result<()>>;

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
