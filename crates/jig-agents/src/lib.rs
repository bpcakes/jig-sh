//! Agent providers Jig launches: Antigravity, Claude, and Codex home discovery, inspection,
//! credential lookup, and transparent launch preparation behind the shared
//! `AgentProvider` boundary.

pub mod agent_provider;
pub mod agy;
pub mod claude;
pub mod codex;
pub mod home_paths;
mod parallel;
pub mod selection;
mod session_id;

#[cfg(test)]
use jig_context::test_support as test_env;
