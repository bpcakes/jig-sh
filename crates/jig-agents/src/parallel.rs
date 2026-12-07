use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{OnceLock, mpsc};
use std::thread;

pub(crate) const MAX_PARALLEL_HOME_WORKERS: usize = 4;

/// Runs bounded work over exact homes while retaining input-order results.
///
/// Completion callbacks observe results as workers finish. Returning `false`
/// stops further callbacks but deliberately keeps draining worker results so
/// scoped threads finish before the caller observes its callback error.
pub(crate) fn execute_homes_parallel<Home, T, C, F, P, H, S>(
    homes: &[Home],
    max_parallel: usize,
    cancelled: C,
    work: F,
    mut on_complete: P,
    panicked: H,
    stopped: S,
) -> Vec<T>
where
    Home: Clone + Sync,
    T: Send,
    C: Fn() -> bool + Sync,
    F: Fn(Home) -> T + Sync,
    P: FnMut(usize, &mut T) -> bool,
    H: Fn() -> T + Sync,
    S: Fn() -> T,
{
    if homes.is_empty() {
        return Vec::new();
    }

    let worker_count = homes.len().min(max_parallel.max(1));
    let next = AtomicUsize::new(0);
    let (sender, receiver) = mpsc::channel();
    let mut results = (0..homes.len()).map(|_| None).collect::<Vec<_>>();
    let mut report_completions = true;
    thread::scope(|scope| {
        for _ in 0..worker_count {
            let sender = sender.clone();
            let next = &next;
            let cancelled = &cancelled;
            let work = &work;
            let panicked = &panicked;
            scope.spawn(move || {
                while !cancelled() {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(home) = homes.get(index).cloned() else {
                        break;
                    };
                    let result =
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(home)))
                            .unwrap_or_else(|_| panicked());
                    if sender.send((index, result)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(sender);
        for (index, mut result) in receiver {
            if report_completions {
                report_completions = on_complete(index, &mut result);
            }
            results[index] = Some(result);
        }
    });

    results
        .into_iter()
        .map(|result| result.unwrap_or_else(&stopped))
        .collect()
}

/// Stop scheduling on the first fatal error, cancel running probes, and join
/// the workers before returning that error to the caller.
pub(crate) fn try_for_each_home_parallel<H: Clone + Sync, T: Send>(
    homes: &[H],
    cancelled: &(dyn Fn() -> bool + Sync),
    work: impl Fn(H, &(dyn Fn() -> bool + Sync)) -> Result<T, String> + Sync,
    mut emit: impl FnMut(usize, T) -> Result<(), String>,
) -> Result<(), String> {
    let fatal = OnceLock::new();
    let stop = || fatal.get().is_some() || cancelled();
    execute_homes_parallel(
        homes,
        MAX_PARALLEL_HOME_WORKERS,
        stop,
        |home| match work(home, &stop) {
            Ok(details) => Some(details),
            Err(error) => {
                fatal.get_or_init(|| error);
                None
            }
        },
        |index, details| {
            if !stop()
                && let Some(details) = details.take()
                && let Err(error) = emit(index, details)
            {
                fatal.get_or_init(|| error);
            }
            !stop()
        },
        || {
            fatal.get_or_init(|| "Home inspection worker panicked".into());
            None
        },
        || None,
    );
    fatal.into_inner().map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Barrier;
    use std::time::{Duration, Instant};

    #[test]
    fn fatal_probe_and_delivery_errors_cancel_in_flight_work_and_skip_queued_homes() {
        let homes: Vec<_> = (0..20).collect();
        for probe_fails in [true, false] {
            let ready = Barrier::new(MAX_PARALLEL_HOME_WORKERS);
            let started = AtomicUsize::new(0);
            let retired = AtomicUsize::new(0);
            let result = try_for_each_home_parallel(
                &homes,
                &|| false,
                |index, stop| {
                    started.fetch_add(1, Ordering::Relaxed);
                    if index < MAX_PARALLEL_HOME_WORKERS {
                        ready.wait();
                    }
                    if index == 0 {
                        if probe_fails {
                            return Err("unconfirmed cleanup".into());
                        }
                        return Ok(());
                    }
                    let deadline = Instant::now() + Duration::from_secs(5);
                    while !stop() && Instant::now() < deadline {
                        thread::sleep(Duration::from_millis(1));
                    }
                    assert!(stop(), "in-flight probe did not receive cancellation");
                    retired.fetch_add(1, Ordering::Relaxed);
                    Ok(())
                },
                |_, ()| Err("delivery failed".into()),
            );
            let started = started.into_inner();
            assert_eq!(retired.into_inner(), started - 1);
            if probe_fails {
                assert_eq!(result.unwrap_err(), "unconfirmed cleanup");
                assert_eq!(started, MAX_PARALLEL_HOME_WORKERS);
            } else {
                assert_eq!(result.unwrap_err(), "delivery failed");
                // The worker publishing index zero can start its next probe
                // before the caller sees the delivery error.
                assert!(started <= MAX_PARALLEL_HOME_WORKERS + 1);
            }
        }
        try_for_each_home_parallel(
            &homes,
            &|| true,
            |_, _| -> Result<(), String> { panic!("probe after cancellation") },
            |_, _| panic!("update after cancellation"),
        )
        .unwrap();
    }
}
