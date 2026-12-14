#![cfg(unix)]

#[path = "shared/pty.rs"]
mod pty_support;
mod support;
#[path = "shared/vault_pty.rs"]
mod vault_pty;

use jig_vault::{FieldKind, SecretBytes, Vault};
use pty_support::{ChildGuard, read_available, wait_for_child_while_draining};
use secrecy::SecretString;
use std::{
    fs::File,
    io::Write,
    os::fd::AsRawFd,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use vault_pty::{
    make_stdin_controlling_terminal, pseudo_terminal, read_until, read_until_from, set_nonblocking,
    terminal_attributes,
};

const PASSPHRASE: &str = "correct horse battery staple";
const TIMEOUT: Duration = Duration::from_secs(30);

#[test]
fn cli_field_prompts_echo_only_text_and_cancel_without_overwriting() {
    let temp = support::tempdir().unwrap();
    let home = temp.path().join("ExampleVault");
    let vault = Vault::resolve_for_test(Some(home.clone())).unwrap();
    let passphrase = SecretString::from(PASSPHRASE.to_owned());
    vault.init(&passphrase).unwrap();
    let reference = "jig://ExampleProject/FIELD";
    let long_value = "L".repeat(jig_vault::MAX_SECRET_VALUE_LEN);
    let long_input = format!("{long_value}\n");
    // Exercise both implicit and explicit terminal prompt selection.
    for (text, explicit, input, expected, success) in [
        (
            true,
            false,
            b"visible-sentinel\n".as_slice(),
            b"visible-sentinel".as_slice(),
            true,
        ),
        (
            false,
            true,
            b"concealed-sentinel\n".as_slice(),
            b"concealed-sentinel".as_slice(),
            true,
        ),
        (
            true,
            true,
            b"\x04".as_slice(),
            b"preserved-value".as_slice(),
            false,
        ),
        (
            true,
            true,
            b"partial\x04".as_slice(),
            b"preserved-value".as_slice(),
            false,
        ),
        (true, true, b"\n".as_slice(), b"".as_slice(), true),
        (
            true,
            true,
            b"pending\x1b".as_slice(),
            b"preserved-value".as_slice(),
            false,
        ),
        (
            true,
            true,
            "start\x1b[D\x1b[3~\x1bOH\x1bOF\x1b[1;5C\x1bx\x1béend\n".as_bytes(),
            b"startend".as_slice(),
            true,
        ),
        (
            true,
            true,
            b"pending\x1b[\r".as_slice(),
            b"pending".as_slice(),
            true,
        ),
        (
            true,
            true,
            b"pending\x1bO\r".as_slice(),
            b"pending".as_slice(),
            true,
        ),
        (
            true,
            true,
            "pending\x1b[é\x1bOé\r".as_bytes(),
            "pendingéé".as_bytes(),
            true,
        ),
        (
            true,
            true,
            b"pending\x1b[[A\x1b[[B\x1b[[C\x1b[[D\x1b[[E\r".as_slice(),
            b"pending".as_slice(),
            true,
        ),
        (
            true,
            true,
            long_input.as_bytes(),
            long_value.as_bytes(),
            true,
        ),
        (
            true,
            false,
            b"\x03".as_slice(),
            b"preserved-value".as_slice(),
            false,
        ),
        (
            true,
            false,
            " café  \x7f\r".as_bytes(),
            " café ".as_bytes(),
            true,
        ),
    ] {
        vault
            .set_field(
                &passphrase,
                reference.parse().unwrap(),
                FieldKind::Text,
                SecretBytes::new(b"preserved-value".to_vec()),
            )
            .unwrap();
        let (mut master, slave) =
            pseudo_terminal(100, 30).expect("field prompt test requires a PTY");
        let terminal = slave.try_clone().unwrap();
        let original = terminal_attributes(&master);
        let mut command = Command::new(env!("CARGO_BIN_EXE_jig"));
        command
            .args(["vault", "field", "set", reference, "--home"])
            .arg(&home)
            .env("JIG_VAULT_PASSPHRASE", PASSPHRASE)
            .env_remove("JIG_VAULT_NEW_PASSPHRASE")
            .stdin(Stdio::from(slave.try_clone().unwrap()))
            .stdout(Stdio::from(slave.try_clone().unwrap()))
            .stderr(Stdio::from(slave));
        if text {
            command.arg("--text");
        }
        if explicit {
            command.arg("--value-prompt");
        }
        make_stdin_controlling_terminal(&mut command);
        let mut child = ChildGuard::new(command.spawn().unwrap());
        set_nonblocking(&master);
        let mut output = Vec::new();
        read_until(&mut master, &mut output, "Field value: ", TIMEOUT);
        send_input(&mut master, &terminal, &mut output, input);
        let status = wait_for_child_while_draining(&mut child, &mut master, &mut output, TIMEOUT)
            .unwrap_or_else(|| {
                panic!(
                    "field prompt did not finish (text={text}, input_len={}): {}",
                    input.len(),
                    String::from_utf8_lossy(&output[output.len().saturating_sub(800)..])
                )
            });
        let rendered = String::from_utf8_lossy(&output);
        assert_eq!(status.success(), success, "{rendered}");
        let restored = terminal_attributes(&master);
        assert_eq!(
            restored.c_lflag, original.c_lflag,
            "terminal local flags were not restored"
        );
        assert_eq!(
            restored.c_iflag, original.c_iflag,
            "terminal input flags were not restored"
        );
        assert!(!rendered.contains(PASSPHRASE));
        if text && input.starts_with(b"visible") {
            assert!(rendered.contains("visible-sentinel"));
        }
        if !text {
            assert!(!rendered.contains("concealed-sentinel"), "{rendered}");
        }
        if input.len() > jig_vault::MAX_SECRET_VALUE_LEN {
            assert!(
                output.len() < input.len(),
                "paste output must not amplify every character"
            );
        }
        let mut saved = Vec::new();
        vault
            .read_field_to(&passphrase, reference.parse().unwrap(), &mut saved)
            .unwrap();
        assert_eq!(saved, expected);
    }
}

fn send_input(master: &mut File, terminal: &File, output: &mut Vec<u8>, input: &[u8]) {
    let deadline = Instant::now() + TIMEOUT;
    let mut remaining = input;
    if input.starts_with(b"start") {
        master.write_all(b"start").unwrap();
        read_until(master, output, "Field value: start", TIMEOUT);
        // These Alt keys share CSI/SS3 prefixes. The prompt redraws only once
        // a prefix's ambiguity timeout has completed it, so wait for that
        // redraw rather than sleeping: on a loaded runner either side's timer
        // can overrun, merging the prefix with the next key.
        for prefix in [b"\x1b[", b"\x1bO"] {
            let offset = output.len();
            master.write_all(prefix).unwrap();
            read_until_from(master, output, offset, "Field value: start", TIMEOUT);
        }
        // Exercise a key sequence split across separate terminal reads,
        // including the readiness wait after its Escape prefix. Send the rest
        // as soon as the prompt has read the Escape, well within its 100 ms
        // sequence timeout.
        master.write_all(b"\x1b").unwrap();
        wait_until_prompt_reads(terminal);
        remaining = &input[6..];
    }
    while !remaining.is_empty() {
        read_available(master, output);
        match master.write(&remaining[..remaining.len().min(4096)]) {
            Ok(written) => remaining = &remaining[written..],
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(error) => panic!("failed to send terminal input: {error}"),
        }
        assert!(Instant::now() < deadline, "sending input timed out");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Returns once the prompt has read everything written to its terminal.
/// Spinning instead of sleeping keeps timer slack on a loaded runner out of
/// the prompt's sequence timeout. Linux PTYs deliver writes asynchronously,
/// so an empty queue counts only after input arrived or a short grace period.
fn wait_until_prompt_reads(terminal: &File) {
    let grace = Instant::now() + Duration::from_millis(5);
    let deadline = Instant::now() + TIMEOUT;
    let mut arrived = false;
    loop {
        let mut pending: libc::c_int = 0;
        // SAFETY: `terminal` is a live PTY slave and FIONREAD writes one c_int.
        assert_eq!(
            unsafe { libc::ioctl(terminal.as_raw_fd(), libc::FIONREAD, &mut pending) },
            0,
            "reading pending PTY input failed: {}",
            std::io::Error::last_os_error()
        );
        arrived |= pending > 0;
        if pending == 0 && (arrived || Instant::now() >= grace) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "the prompt did not read its terminal input"
        );
        std::thread::yield_now();
    }
}
