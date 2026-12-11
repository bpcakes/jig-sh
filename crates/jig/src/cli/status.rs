use clap::Subcommand;

mod render;
pub(super) mod run;

#[derive(Debug, Subcommand)]
pub(crate) enum StatusCommand {
    /// Show one durable repository run and its target results.
    Run {
        #[arg(value_name = "RUN_ID")]
        run_id: String,
    },
}
