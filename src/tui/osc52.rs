//! Clipboard writes through the terminal (OSC 52).
//!
//! Over SSH the system clipboard that `arboard` reaches is the remote host's,
//! or a forwarded X display, not the clipboard of the terminal the user sees.
//! OSC 52 asks that terminal, and any multiplexer in between, to set it.

use std::ffi::OsStr;
use std::io::Write;

/// Whether to copy through the terminal rather than the system clipboard.
pub fn preferred() -> bool {
    preferred_for_env(
        std::env::var_os("SSH_CONNECTION").as_deref(),
        std::env::var_os("SSH_TTY").as_deref(),
    )
}

fn preferred_for_env(ssh_connection: Option<&OsStr>, ssh_tty: Option<&OsStr>) -> bool {
    ssh_connection.is_some_and(|value| !value.is_empty())
        || ssh_tty.is_some_and(|value| !value.is_empty())
}

/// The sequence that sets the clipboard to `text`. BEL ends it: some
/// terminals still ignore an OSC 52 ended by ST.
fn sequence(text: &str) -> String {
    use base64::Engine;
    let encoded = base64::engine::general_purpose::STANDARD.encode(text);
    format!("\x1b]52;c;{encoded}\x07")
}

/// Ask the terminal to set its clipboard to `text`.
pub fn copy(text: &str) -> Result<(), String> {
    // Tests must not write escape sequences to the terminal running them.
    #[cfg(not(test))]
    let mut out = std::io::stdout().lock();
    #[cfg(test)]
    let mut out = std::io::sink();
    out.write_all(sequence(text).as_bytes())
        .and_then(|()| out.flush())
        .map_err(|error| format!("Clipboard error: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sequence_carries_the_text_in_base64() {
        assert_eq!(sequence("héllo\n"), "\x1b]52;c;aMOpbGxvCg==\x07");
    }

    #[test]
    fn an_ssh_session_prefers_the_terminal() {
        let set = Some(OsStr::new("10.0.0.1 22 10.0.0.2 22"));
        let tty = Some(OsStr::new("/dev/pts/3"));
        assert!(preferred_for_env(set, None));
        assert!(preferred_for_env(None, tty));
        assert!(!preferred_for_env(None, None));
        assert!(!preferred_for_env(Some(OsStr::new("")), None));
    }
}
