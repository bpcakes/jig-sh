use std::fs;
use std::path::Path;
use std::process::{Child, Command, ExitStatus};
use std::time::{Duration, Instant};

// Each handoff runs several real Node helpers. The events below establish
// ordering. The deadline only bounds a hung fixture.
fn wait_for<T>(
    child: &mut Child,
    event: &str,
    mut observe: impl FnMut(&mut Child) -> Option<T>,
) -> T {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(result) = observe(child) {
            return result;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("timed out waiting for {event}");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

pub(super) fn wait_for_exit(child: &mut Child, event: &str) -> ExitStatus {
    wait_for(child, event, |child| child.try_wait().unwrap())
}

pub(super) fn wait_for_marker(child: &mut Child, marker: &Path) {
    let event = marker.display().to_string();
    wait_for(child, &event, |child| {
        if let Some(status) = child.try_wait().unwrap() {
            panic!("installer exited with {status} before {event}");
        }
        marker.is_file().then_some(())
    });
}

pub(super) fn start_waiter(mut command: Command, marker: &Path) -> Child {
    // Observe the waiter's first actual lock poll before releasing npm.
    // The generated checker still performs all lock operations and sleeps.
    let observer = marker.with_extension("bash");
    fs::write(
        &observer,
        r#"sleep() {
  if [ "${FUNCNAME[1]:-}" = acquire_install_lock ]; then
    : > "$INSTALL_WAITING"
  fi
  command sleep "$@"
}
"#,
    )
    .unwrap();
    let mut child = command
        .env("BASH_ENV", observer)
        .env("INSTALL_WAITING", marker)
        .spawn()
        .unwrap();
    wait_for_marker(&mut child, marker);
    child
}
