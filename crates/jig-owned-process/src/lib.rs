mod bash_environment;
mod pipe;
mod process;

pub mod unix;

pub use bash_environment::{
    BASH_CONTROL_ENVIRONMENT_KEYS, is_exported_bash_function_environment_key,
    sanitize_bash_environment,
};
pub use pipe::{ChildPipe, NonblockingPipe};
pub use process::interaction;
pub use process::{
    BoundedProcessOutput, OwnedProcessObserver, OwnedProcessOutputStream, OwnedProcessTreeError,
    OwnedProcessTreeOutput, ProcessOutputLimits, ProcessOutputOverflowPolicy, ProcessTreeCleanup,
    format_exit_status, require_success, run_checked_output, run_checked_output_with_context,
    run_checked_stdout_trimmed, run_owned_process_tree_with_output,
    run_owned_process_tree_with_output_and_cleanup, run_owned_process_tree_with_output_limits,
    run_owned_process_tree_with_output_limits_and_observer,
    run_owned_process_tree_with_output_policy_and_observer,
    run_owned_process_tree_with_output_policy_cleanup_and_observer,
};

#[cfg(test)]
mod test_env;
#[cfg(all(
    any(test, feature = "test-support"),
    any(target_os = "linux", target_os = "macos")
))]
pub mod test_process;
