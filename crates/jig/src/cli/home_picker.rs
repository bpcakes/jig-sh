use anyhow::Result;

pub(super) const START_FAILURE: &str =
    "Home picker was not started because the process-wide signal session is unavailable";
pub(super) const RETIREMENT_FAILURE: &str =
    "Home picker signal supervision could not retire safely";

pub(super) fn supervise<T>(
    pick: impl FnOnce(Box<dyn Fn() -> bool + Send + Sync>) -> Result<T>,
) -> Result<T> {
    crate::signal_supervision::supervise(START_FAILURE, RETIREMENT_FAILURE, pick)
}
