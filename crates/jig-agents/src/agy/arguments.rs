use std::ffi::OsString;

use anyhow::{Result, bail};

/// Keep the profile selected by Jig authoritative over agy's global routing flags.
pub(super) fn validate(args: &[OsString]) -> Result<()> {
    let mut args = args.iter();
    let mut known_global_options = true;
    while let Some(arg) = args.next() {
        let bytes = arg.as_encoded_bytes();
        if known_global_options && bytes == b"--" {
            break;
        }
        let Some(option) = bytes
            .strip_prefix(b"--")
            .or_else(|| bytes.strip_prefix(b"-"))
        else {
            known_global_options = false;
            continue;
        };
        let mut parts = option.splitn(2, |&b| b == b'=');
        let name = parts.next().unwrap_or_default();
        if matches!(name, b"gemini_dir" | b"app_data_dir") {
            bail!(
                "Antigravity home-routing flags are reserved by Jig; select the profile with HOME"
            );
        }
        if !known_global_options || parts.next().is_some() {
            continue;
        }
        // A prompt or another native option value may literally start with a
        // routing flag. Only consume values whose position is unambiguous.
        match name {
            b"p"
            | b"print"
            | b"prompt"
            | b"i"
            | b"prompt-interactive"
            | b"r"
            | b"conversation"
            | b"resume"
            | b"model"
            | b"agent"
            | b"add-dir"
            | b"effort"
            | b"input-format"
            | b"json-schema"
            | b"log-file"
            | b"mode"
            | b"output-format"
            | b"print-timeout"
            | b"project"
            | b"settings" => {
                args.next();
            }
            b"c"
            | b"continue"
            | b"dangerously-skip-permissions"
            | b"disable-slash-commands"
            | b"new-project"
            | b"remote-agent"
            | b"remote-control"
            | b"sandbox" => {}
            // Subcommands and newer flags have their own argument grammar.
            // Still protect the exact routing tokens without consuming values.
            _ => known_global_options = false,
        }
    }
    Ok(())
}
