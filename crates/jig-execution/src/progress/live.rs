use std::fmt;
use std::io::Write;
use std::sync::{Mutex, atomic::Ordering, mpsc};

use super::{
    CLI_PROGRESS_DELIVERY_TIMEOUT, CLI_STDERR_DELIVERY_ABANDONED, CliProgress, Status,
    format_duration, independent_stderr_writer, stderr_delivery_abandoned,
};

/// Streams human progress without making subprocess supervision wait for stderr.
pub struct LiveProgress {
    style: CliProgress,
    sender: Option<mpsc::SyncSender<String>>,
    finished: Mutex<mpsc::Receiver<bool>>,
}

impl CliProgress {
    pub fn live(self) -> LiveProgress {
        let (sender, lines) = mpsc::sync_channel::<String>(16);
        let (done, finished) = mpsc::channel();
        let enabled = self.enabled && !stderr_delivery_abandoned();
        let sender = if enabled {
            std::thread::Builder::new()
                .name("jig-progress".into())
                .spawn(move || {
                    let result = independent_stderr_writer().and_then(|mut writer| {
                        for line in lines {
                            writer.write_all(line.as_bytes())?;
                            writer.flush()?;
                        }
                        Ok(())
                    });
                    let _ = done.send(result.is_ok());
                })
                .ok()
                .map(|_| sender)
        } else {
            None
        };
        LiveProgress {
            style: self,
            sender,
            finished: Mutex::new(finished),
        }
    }
}

impl LiveProgress {
    fn send(&self, line: String) {
        if let Some(sender) = &self.sender {
            let _ = sender.try_send(line);
        }
    }

    pub fn header(&self, action: impl fmt::Display) {
        self.send(self.style.render_header(action));
    }

    pub fn step(&self, label: &str, detail: impl fmt::Display) {
        self.send(self.style.render_line(label, detail, Status::Working));
    }

    pub fn info(&self, label: &str, detail: impl fmt::Display) {
        self.send(self.style.render_line(label, detail, Status::Info));
    }

    pub fn blocked(&self, detail: impl fmt::Display) {
        self.send(self.style.render_line("blocked", detail, Status::Blocked));
    }

    pub fn done(&self, detail: impl fmt::Display) {
        self.send(self.style.render_line(
            &detail.to_string(),
            format_duration(self.style.started_at.elapsed()),
            Status::Ok,
        ));
    }
}

impl Drop for LiveProgress {
    fn drop(&mut self) {
        if self.sender.take().is_some()
            && self
                .finished
                .get_mut()
                .unwrap()
                .recv_timeout(CLI_PROGRESS_DELIVERY_TIMEOUT)
                != Ok(true)
        {
            // A subsequent synchronous error diagnostic could block on the same pipe.
            CLI_STDERR_DELIVERY_ABANDONED.store(true, Ordering::Release);
        }
    }
}
