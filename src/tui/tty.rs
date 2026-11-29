//! TTY handling for reading events when stdin is piped.
//!
//! When stdin is piped (e.g. `tree | treemd`), keyboard events still need to
//! come from a real terminal. We open `/dev/tty` once and redirect fd 0 to it
//! for the duration of the TUI session, then restore the original stdin on
//! shutdown. Crossterm's `read`/`poll` then work directly without per-call
//! file-descriptor swaps.

use crossterm::event::{Event, poll, read};
use std::io;
use std::time::Duration;

#[cfg(unix)]
use std::fs::File;
#[cfg(unix)]
use std::mem::MaybeUninit;
#[cfg(unix)]
use std::os::unix::io::{AsRawFd, IntoRawFd};
#[cfg(unix)]
use std::sync::{Mutex, OnceLock};

/// Check if stdin is a TTY
#[cfg(unix)]
fn stdin_is_tty() -> bool {
    let stdin_fd = io::stdin().as_raw_fd();
    unsafe { libc::isatty(stdin_fd) == 1 }
}

#[cfg(not(unix))]
fn stdin_is_tty() -> bool {
    use std::io::IsTerminal;
    io::stdin().is_terminal()
}

/// Saved original termios for full restoration when stdin is piped.
#[cfg(unix)]
static SAVED_TERMIOS: OnceLock<libc::termios> = OnceLock::new();

/// State of the one-shot stdin → /dev/tty redirect.
#[cfg(unix)]
struct StdinRedirect {
    /// Original stdin fd (the read end of the pipe), saved via `dup` so we can
    /// restore it on shutdown.
    saved_stdin: libc::c_int,
}

#[cfg(unix)]
static STDIN_REDIRECT: OnceLock<Mutex<Option<StdinRedirect>>> = OnceLock::new();

#[cfg(unix)]
fn redirect_state() -> &'static Mutex<Option<StdinRedirect>> {
    STDIN_REDIRECT.get_or_init(|| Mutex::new(None))
}

#[cfg(unix)]
fn stdin_redirect_active() -> bool {
    redirect_state()
        .lock()
        .map(|guard| guard.is_some())
        .unwrap_or(false)
}

/// Open `/dev/tty` and dup it onto fd 0, saving the original stdin so it can
/// be restored at shutdown. Idempotent — does nothing if already redirected.
#[cfg(unix)]
fn redirect_stdin_to_tty_once() -> io::Result<()> {
    let state = redirect_state();
    let mut guard = state.lock().expect("STDIN_REDIRECT mutex poisoned");
    if guard.is_some() {
        return Ok(());
    }

    let tty = File::options()
        .read(true)
        .write(true)
        .open("/dev/tty")
        .map_err(|e| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!(
                    "Cannot open /dev/tty: {}. Interactive mode requires a terminal.",
                    e
                ),
            )
        })?;

    let tty_fd = tty.into_raw_fd();
    if tty_fd < 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid file descriptor for /dev/tty",
        ));
    }

    // SAFETY: dup/dup2/close are standard FD operations with checked returns.
    unsafe {
        let saved_stdin = libc::dup(0);
        if saved_stdin < 0 {
            libc::close(tty_fd);
            return Err(io::Error::last_os_error());
        }

        if libc::dup2(tty_fd, 0) < 0 {
            let err = io::Error::last_os_error();
            libc::close(tty_fd);
            libc::close(saved_stdin);
            return Err(err);
        }

        libc::close(tty_fd);

        *guard = Some(StdinRedirect { saved_stdin });
    }

    Ok(())
}

/// Restore the original stdin if we redirected it. Best-effort.
#[cfg(unix)]
fn restore_stdin_redirect() {
    let state = redirect_state();
    let Ok(mut guard) = state.lock() else { return };
    if let Some(redirect) = guard.take() {
        // SAFETY: redirect.saved_stdin came from dup(0); restore it then close.
        unsafe {
            libc::dup2(redirect.saved_stdin, 0);
            libc::close(redirect.saved_stdin);
        }
    }
}

/// Enable raw mode on the appropriate terminal device.
///
/// If stdin is piped, opens `/dev/tty`, redirects fd 0 to it once, and enables
/// raw mode there. The original stdin is saved so it can be restored on
/// shutdown.
#[cfg(unix)]
pub fn enable_raw_mode() -> io::Result<()> {
    if stdin_is_tty() && !stdin_redirect_active() {
        return crossterm::terminal::enable_raw_mode();
    }

    if !stdin_redirect_active() {
        // Stdin is piped — point fd 0 at /dev/tty for the rest of the session.
        redirect_stdin_to_tty_once()?;
    }

    // Now read termios from fd 0 (which is /dev/tty) and put it in raw mode.
    let mut orig_termios = MaybeUninit::<libc::termios>::uninit();
    unsafe {
        if libc::tcgetattr(0, orig_termios.as_mut_ptr()) != 0 {
            return Err(io::Error::last_os_error());
        }

        let orig = orig_termios.assume_init();
        let _ = SAVED_TERMIOS.set(orig);

        let mut termios = orig;
        libc::cfmakeraw(&mut termios);

        if libc::tcsetattr(0, libc::TCSANOW, &termios) != 0 {
            return Err(io::Error::last_os_error());
        }
    }

    Ok(())
}

#[cfg(unix)]
fn restore_tty_mode() -> io::Result<()> {
    unsafe {
        if let Some(orig) = SAVED_TERMIOS.get() {
            if libc::tcsetattr(0, libc::TCSANOW, orig) != 0 {
                return Err(io::Error::last_os_error());
            }
        } else {
            // Fallback: best-effort restoration of canonical mode.
            let mut termios = MaybeUninit::<libc::termios>::uninit();
            if libc::tcgetattr(0, termios.as_mut_ptr()) == 0 {
                let mut termios = termios.assume_init();
                termios.c_lflag |= libc::ICANON | libc::ECHO | libc::ISIG | libc::IEXTEN;
                termios.c_iflag |= libc::ICRNL | libc::IXON;
                termios.c_oflag |= libc::OPOST;
                if libc::tcsetattr(0, libc::TCSANOW, &termios) != 0 {
                    return Err(io::Error::last_os_error());
                }
            }
        }
    }

    Ok(())
}

#[cfg(not(unix))]
pub fn enable_raw_mode() -> io::Result<()> {
    crossterm::terminal::enable_raw_mode()
}

/// Disable raw mode and restore the original stdin (if it was redirected).
#[cfg(unix)]
pub fn disable_raw_mode() -> io::Result<()> {
    if !stdin_redirect_active() {
        return crossterm::terminal::disable_raw_mode();
    }

    // Restore termios on fd 0 (currently /dev/tty), then swap fd 0 back to
    // the original stdin.
    restore_tty_mode()?;
    restore_stdin_redirect();
    Ok(())
}

#[cfg(not(unix))]
pub fn disable_raw_mode() -> io::Result<()> {
    crossterm::terminal::disable_raw_mode()
}

/// Temporarily leave raw mode without undoing the stdin-to-/dev/tty redirect.
///
/// This is used before launching an external editor. The child process should
/// inherit `/dev/tty` as stdin, but the terminal must be back in canonical mode.
#[cfg(unix)]
pub fn suspend_raw_mode() -> io::Result<()> {
    if stdin_redirect_active() {
        restore_tty_mode()
    } else {
        crossterm::terminal::disable_raw_mode()
    }
}

#[cfg(not(unix))]
pub fn suspend_raw_mode() -> io::Result<()> {
    crossterm::terminal::disable_raw_mode()
}

/// Re-enter raw mode after [`suspend_raw_mode`].
#[cfg(unix)]
pub fn resume_raw_mode() -> io::Result<()> {
    enable_raw_mode()
}

#[cfg(not(unix))]
pub fn resume_raw_mode() -> io::Result<()> {
    crossterm::terminal::enable_raw_mode()
}

/// The pane's `allow-passthrough` in tmux before the image probe, which
/// turns it on, so [`restore`] can put it back.
#[cfg(unix)]
static TMUX_PASSTHROUGH: OnceLock<String> = OnceLock::new();

/// Note tmux's `allow-passthrough` for this pane before probing for images.
///
/// ratatui-image turns it on inside tmux so the probe and the images reach
/// the outer terminal, and leaves it on. After treemd exits, anything else
/// run in that pane could then write escape sequences straight to the
/// outer terminal, which tmux's default exists to prevent.
#[cfg(unix)]
pub fn remember_tmux_passthrough() {
    use std::process::{Command, Stdio};

    if std::env::var_os("TMUX").is_none() {
        return;
    }
    let Ok(output) = Command::new("tmux")
        .args(["show-options", "-pqv", "allow-passthrough"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return;
    };
    if output.status.success() {
        let _ = TMUX_PASSTHROUGH.set(String::from_utf8_lossy(&output.stdout).trim().to_string());
    }
}

#[cfg(not(unix))]
pub fn remember_tmux_passthrough() {}

/// Put the pane's `allow-passthrough` back as [`remember_tmux_passthrough`]
/// found it: set to its old value, or unset when the pane had none of its
/// own.
#[cfg(unix)]
fn restore_tmux_passthrough() {
    use std::process::{Command, Stdio};

    let Some(before) = TMUX_PASSTHROUGH.get() else {
        return;
    };
    let mut command = Command::new("tmux");
    if before.is_empty() {
        command.args(["set-option", "-pu", "allow-passthrough"]);
    } else {
        command.args(["set-option", "-p", "allow-passthrough", before]);
    }
    let _ = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Throw away what the terminal has sent that nobody has read, once it has
/// been asked to stop reporting the mouse and before raw mode is given up.
///
/// A terminal that reports the mouse goes on reporting until it has read
/// the request to stop, so reports are on their way while treemd leaves,
/// of the pointer moving most of all. Left unread, they were the shell's to
/// read once raw mode was off, and it printed them: `35;104;23M` on the
/// line after `q`. The same went to an editor opened from treemd.
///
/// It reads until the terminal has been quiet for a moment, for no longer
/// than a tenth of a second in all.
pub fn discard_pending_input() {
    const QUIET: Duration = Duration::from_millis(20);
    const LONGEST: Duration = Duration::from_millis(100);

    let started = std::time::Instant::now();
    while started.elapsed() < LONGEST && matches!(poll(QUIET), Ok(true)) {
        if read().is_err() {
            break;
        }
    }
    // And whatever is in the terminal's queue that was no whole event.
    #[cfg(unix)]
    {
        use std::io::IsTerminal;
        if io::stdin().is_terminal() {
            // SAFETY: flushing the input queue of a terminal we hold open
            // has no memory-safety preconditions.
            unsafe {
                libc::tcflush(libc::STDIN_FILENO, libc::TCIFLUSH);
            }
        }
    }
}

/// Best-effort terminal restore: leave alternate screen and disable raw mode.
///
/// Safe to call from a panic hook or during shutdown.
pub fn restore() {
    use crossterm::ExecutableCommand;
    use crossterm::event::{DisableBracketedPaste, DisableMouseCapture};
    use crossterm::terminal::LeaveAlternateScreen;
    use std::io::stdout;

    // Each step is best-effort — some terminals reject mouse capture commands,
    // and we still want to leave the altscreen and drop raw mode.
    let _ = stdout().execute(DisableBracketedPaste);
    let _ = stdout().execute(DisableMouseCapture);
    discard_pending_input();
    let _ = stdout().execute(LeaveAlternateScreen);
    // The TUI hides the cursor while drawing. Ratatui shows it again when its
    // terminal is dropped, which a panic or a signal exit does not reach.
    let _ = stdout().execute(crossterm::cursor::Show);
    let _ = disable_raw_mode();
    #[cfg(unix)]
    restore_tmux_passthrough();
}

/// Install a panic hook that restores the terminal before propagating the panic.
///
/// Mirrors `ratatui::init`'s behavior but uses our piped-stdin-aware restore.
/// A panic inside [`catch_isolated`] is left alone: the hook runs before
/// `catch_unwind` regains control, so restoring there would drop the TUI out
/// of the alternate screen and raw mode for a panic that is about to be
/// handled, and print its message over the frame.
pub fn install_panic_hook() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if panic_is_isolated() {
            return;
        }
        restore();
        prev(info);
    }));
}

thread_local! {
    /// How many [`catch_isolated`] calls are live on this thread.
    static ISOLATED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn panic_is_isolated() -> bool {
    ISOLATED.with(|depth| depth.get() > 0)
}

/// Run `f`, turning a panic into `Err` without disturbing the terminal.
///
/// For third-party work that is allowed to fail (image encoding, mermaid
/// layout and rasterization), where a panic should become an error for that
/// one item rather than end the session. Plain `catch_unwind` is not enough
/// here, see [`install_panic_hook`].
pub fn catch_isolated<R>(f: impl FnOnce() -> R) -> std::thread::Result<R> {
    ISOLATED.with(|depth| depth.set(depth.get() + 1));
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    ISOLATED.with(|depth| depth.set(depth.get() - 1));
    result
}

/// Read a terminal event. fd 0 already points at /dev/tty when stdin was piped
/// (set up by `enable_raw_mode`), so this is just a thin pass-through.
pub fn read_event() -> io::Result<Event> {
    read()
}

/// Poll for a terminal event with timeout. Same one-shot redirect rationale as
/// `read_event`.
pub fn poll_event(timeout: Duration) -> io::Result<bool> {
    poll(timeout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catch_isolated_marks_its_own_extent_and_returns_the_panic() {
        assert!(!panic_is_isolated());

        let inside = catch_isolated(panic_is_isolated);
        assert_eq!(inside.ok(), Some(true));

        // Nested, and unwinding through both, still leaves nothing marked.
        let result = catch_isolated(|| {
            let inner: std::thread::Result<()> = catch_isolated(|| panic!("inner"));
            assert!(inner.is_err());
            assert!(panic_is_isolated());
            panic!("outer");
        });
        assert!(result.is_err());
        assert!(!panic_is_isolated());
    }
}
