use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use serde_json::Value;

use super::assessment::{self, Assessment, Reason};
use crate::agent_provider::{AgentProvider, Choice, HomeInspection, Retry};

/// Inspection is cooperative; owned child cleanup completes before returning.
pub(super) const INSPECTION_TIMEOUT: Duration = Duration::from_secs(10);
pub(super) const MAX_ATTEMPTS: u64 = 3;

pub enum Progress {
    Attempt {
        number: u64,
        limit: u64,
        budget: Duration,
    },
    Waiting {
        completed: usize,
        total: usize,
        elapsed: Duration,
    },
    Retry {
        delay: Duration,
    },
}

pub(super) struct Sample {
    pub details: Value,
    pub at: i64,
    retry: Retry,
}

pub(super) struct Observations {
    pub samples: Vec<Option<Sample>>,
    pub attempts: u64,
    pub timed_out: bool,
}

impl Observations {
    pub fn assess<P: AgentProvider>(
        &self,
        provider: &P,
        choices: &[Choice<P::Home>],
        bucket: &str,
        now: i64,
    ) -> Vec<Assessment> {
        choices
            .iter()
            .zip(&self.samples)
            .map(|(choice, sample)| {
                if choice.auto_excluded || provider.is_auto_excluded(&choice.selection) {
                    Assessment::unavailable(Reason::Excluded)
                } else if let Some(sample) = sample {
                    assessment::assess(&sample.details, bucket, now)
                } else {
                    Assessment::unavailable(Reason::InspectionUnavailable)
                }
            })
            .collect()
    }
}

pub(super) struct Session<'a> {
    pub inspection: &'a dyn HomeInspection,
    pub cancelled: &'a (dyn Fn() -> bool + Sync),
    pub progress: &'a (dyn Fn(Progress) + Sync),
    pub timeout: Duration,
    pub started: Instant,
}

impl Session<'_> {
    pub fn collect<P: AgentProvider>(
        &self,
        provider: &P,
        choices: &[Choice<P::Home>],
        bucket: &str,
    ) -> Result<Observations> {
        let start = self.started;
        let mut observations = Observations {
            samples: (0..choices.len()).map(|_| None).collect(),
            attempts: 0,
            timed_out: false,
        };
        let mut indices: Vec<_> = choices
            .iter()
            .enumerate()
            .filter_map(|(i, choice)| (!choice.auto_excluded).then_some(i))
            .collect();
        loop {
            let budget = self.timeout.saturating_sub(start.elapsed());
            observations.attempts += 1;
            if observations.attempts > 1 {
                (self.progress)(Progress::Attempt {
                    number: observations.attempts,
                    limit: MAX_ATTEMPTS,
                    budget,
                });
            }
            if indices.is_empty() {
                break;
            }
            observations.timed_out = self.pass(&mut indices, budget, &mut observations.samples)?;
            let delay = Duration::from_millis(250 * observations.attempts);
            if observations.attempts >= MAX_ATTEMPTS || start.elapsed() + delay >= self.timeout {
                break;
            }
            indices.retain(|&i| {
                observations.samples[i]
                    .as_ref()
                    .is_some_and(|s| s.retry == Retry::Transient)
            });
            if indices.is_empty() {
                break;
            }
            let assessed =
                observations.assess(provider, choices, bucket, chrono::Utc::now().timestamp());
            if assessed.iter().any(|a| a.reason == Reason::Eligible) {
                break;
            }
            indices.retain(|&i| {
                matches!(
                    assessed[i].reason,
                    Reason::InspectionError | Reason::UsageUnavailable
                )
            });
            if indices.is_empty() {
                break;
            }
            (self.progress)(Progress::Retry { delay });
            let wait = Instant::now();
            while wait.elapsed() < delay {
                if (self.cancelled)() {
                    bail!("Automatic home selection was cancelled");
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            indices.retain(|&i| !provider.is_auto_excluded(&choices[i].selection));
            if indices.is_empty() || start.elapsed() >= self.timeout {
                break;
            }
        }
        Ok(observations)
    }

    fn pass(
        &self,
        indices: &mut Vec<usize>,
        timeout: Duration,
        samples: &mut [Option<Sample>],
    ) -> Result<bool> {
        let cancelled = self.cancelled;
        let progress = self.progress;
        let started = Instant::now();
        let total = indices.len();
        let completed = AtomicUsize::new(0);
        let stopped = || cancelled() || started.elapsed() >= timeout;
        // Preserve the last completed observation until a replacement arrives.
        let mut received = vec![false; samples.len()];
        std::thread::scope(|scope| {
            // Cancellation polls must stay independent of progress callbacks.
            let (done, finished) = mpsc::channel::<()>();
            let count = &completed;
            let _heartbeat = std::thread::Builder::new().spawn_scoped(scope, move || {
                while let Err(mpsc::RecvTimeoutError::Timeout) =
                    finished.recv_timeout(Duration::from_secs(2))
                {
                    if stopped() {
                        break;
                    }
                    progress(Progress::Waiting {
                        completed: count.load(Ordering::Relaxed),
                        total,
                        elapsed: started.elapsed(),
                    });
                }
            });
            let result = self.inspection.inspect_selected(
                indices,
                &mut |index, details, retry| {
                    if stopped() {
                        return Ok(());
                    }
                    let sample = samples
                        .get_mut(index)
                        .ok_or("Inspection returned an unknown home index")?;
                    if indices.binary_search(&index).is_err() {
                        return Ok(());
                    }
                    if !std::mem::replace(&mut received[index], true) {
                        completed.fetch_add(1, Ordering::Relaxed);
                    }
                    *sample = Some(Sample {
                        details,
                        retry,
                        at: chrono::Utc::now().timestamp(),
                    });
                    Ok(())
                },
                &stopped,
            );
            drop(done);
            result
        })
        .map_err(anyhow::Error::msg)?;
        if cancelled() {
            bail!("Automatic home selection was cancelled");
        }
        indices.retain(|&i| received[i]);
        Ok(started.elapsed() >= timeout)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    struct Stalled;

    impl HomeInspection for Stalled {
        fn inspect(
            &self,
            _: &mut dyn FnMut(usize, Value) -> Result<(), String>,
            stopped: &(dyn Fn() -> bool + Sync),
        ) -> Result<(), String> {
            assert!(stopped());
            Ok(())
        }
    }

    #[test]
    fn unfinished_retry_preserves_previous_error_and_timestamp() {
        let session = Session {
            inspection: &Stalled,
            cancelled: &|| false,
            progress: &|_| {},
            timeout: INSPECTION_TIMEOUT,
            started: Instant::now(),
        };
        let mut samples = [Some(Sample {
            details: json!({"inspection_error": "timeout"}),
            at: 42,
            retry: Retry::Transient,
        })];
        let mut indices = vec![0];
        assert!(
            session
                .pass(&mut indices, Duration::ZERO, &mut samples)
                .unwrap()
        );
        assert!(indices.is_empty());
        let retained = samples[0].as_ref().unwrap();
        assert_eq!(retained.at, 42);
        assert_eq!(retained.details["inspection_error"], "timeout");
    }
}
