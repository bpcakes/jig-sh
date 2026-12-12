use clap::Subcommand;
use jig_commands::tool_defs;

use super::output;
use super::runtime_dispatch::RuntimeDispatch;
use crate::command::{self, RuntimeCommand};

pub(super) mod render;

#[derive(Debug, Subcommand)]
pub(crate) enum StateCommand {
    /// Summarize runtime-owned Jig state.
    #[command(name = tool_defs::cli_command::STATE_SUMMARY)]
    Summary,
    /// Diagnose state size, integrity, and legacy storage pathologies.
    #[command(name = tool_defs::cli_command::STATE_DIAGNOSE)]
    Diagnose,
}

impl StateCommand {
    pub(super) fn into_dispatch(self) -> RuntimeDispatch {
        let render: output::Render = match &self {
            Self::Summary => render::format_state_summary,
            Self::Diagnose => render::format_state_diagnose_summary,
        };
        RuntimeDispatch::new(RuntimeCommand::State(self.into()), render)
    }
}

impl From<StateCommand> for command::StateCommand {
    fn from(command: StateCommand) -> Self {
        match command {
            StateCommand::Summary => Self::Summary,
            StateCommand::Diagnose => Self::Diagnose,
        }
    }
}
