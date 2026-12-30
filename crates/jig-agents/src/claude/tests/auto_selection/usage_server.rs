use std::io::{self, Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
pub(super) struct TestUsageServer {
    pub(super) url: String,
    seen: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl TestUsageServer {
    pub(super) fn finish(mut self) -> Vec<String> {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            handle.join().unwrap();
        }
        self.seen.lock().unwrap().clone()
    }
}

impl Drop for TestUsageServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

pub(super) fn spawn_usage_server(
    responses: Vec<(&'static str, String)>,
    on_request: impl Fn(&str) + Send + 'static,
) -> TestUsageServer {
    spawn_responses(move |auth| {
        on_request(auth);
        let body = responses
            .iter()
            .find(|(token, _)| auth.contains(token))
            .map(|(_, body)| body.clone())
            .unwrap_or_else(|| r#"{"five_hour":{"utilization":100}}"#.into());
        (200, body)
    })
}

pub(super) fn spawn_responses(
    mut response: impl FnMut(&str) -> (u16, String) + Send + 'static,
) -> TestUsageServer {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen_thread = seen.clone();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = stop.clone();
    let handle = std::thread::spawn(move || {
        // Exits promptly when `finish()` or `Drop` sets `stop`, avoiding a
        // wall-clock cutoff that could expire prematurely on a loaded runner.
        while !stop_thread.load(Ordering::Acquire) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    stream.set_nonblocking(false).unwrap();
                    stream
                        .set_read_timeout(Some(Duration::from_secs(3)))
                        .unwrap();
                    let mut request = Vec::new();
                    let mut byte = [0];
                    while !request.ends_with(b"\r\n\r\n") {
                        stream.read_exact(&mut byte).unwrap();
                        request.push(byte[0]);
                    }
                    let text = String::from_utf8(request).unwrap();
                    let auth = text
                        .lines()
                        .find(|line| line.to_ascii_lowercase().starts_with("authorization:"))
                        .unwrap()
                        .to_owned();
                    seen_thread.lock().unwrap().push(auth.clone());
                    let (status, body) = response(&auth);
                    let reply = format!(
                        "HTTP/1.1 {status} Example\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(reply.as_bytes());
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(error) => panic!("usage server accept failed: {error}"),
            }
        }
    });
    TestUsageServer {
        url,
        seen,
        stop,
        handle: Some(handle),
    }
}
