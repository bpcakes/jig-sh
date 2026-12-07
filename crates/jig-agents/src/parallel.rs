use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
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
    preflight: C,
    work: F,
    mut on_complete: P,
    panicked: H,
    stopped: S,
) -> Vec<T>
where
    Home: Clone + Sync,
    T: Send,
    C: Fn(&Home) -> Option<T> + Sync,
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
            let preflight = &preflight;
            let work = &work;
            let panicked = &panicked;
            scope.spawn(move || {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(home) = homes.get(index).cloned() else {
                        break;
                    };
                    let result = preflight(&home).unwrap_or_else(|| {
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(home)))
                            .unwrap_or_else(|_| panicked())
                    });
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
