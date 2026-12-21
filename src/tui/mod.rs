mod app;
mod content_view;
mod downloads;
mod edits;
mod help_text;
mod image_cache;
mod interactive;
mod iterm_animation;
#[cfg(all(feature = "mermaid", unix))]
mod mermaid;
mod preview;
pub mod signals;
mod syntax;
pub mod terminal_compat;
pub mod theme;
pub mod tty; // Public module for TTY handling
mod ui;
mod watcher;

pub use app::{ActionResult, App};
pub use interactive::InteractiveState;
pub use terminal_compat::{ColorMode, TerminalCapabilities};
pub use theme::ThemeName;
/// Draw one frame in an embedded terminal or test backend.
pub use ui::render;

use crate::keybindings::{Action, KeybindingMode};
use crate::tui::image_cache::IMAGE_WORK_POLL_INTERVAL;
use color_eyre::Result;
use crossterm::ExecutableCommand;
use crossterm::event::KeyCode;
use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen};
use opensesame::{Editor, EditorConfig};
use ratatui::DefaultTerminal;
use std::io::stdout;
use std::path::Path;
use std::time::Duration;

/// Hand the terminal back: leave the alternate screen, drop raw mode, and
/// release the mouse, so whatever runs next (an editor, the shell) gets a
/// normal terminal. A program inheriting mouse-reporting mode misbehaves.
/// The cursor is shown too: frames hide it, and the shell and editors that
/// do not show it themselves were left without one.
fn release_terminal(mouse_captured: bool) -> Result<()> {
    use crossterm::event::{DisableBracketedPaste, DisableMouseCapture};

    let _ = stdout().execute(DisableBracketedPaste);
    stdout().execute(LeaveAlternateScreen)?;
    let _ = stdout().execute(crossterm::cursor::Show);
    if mouse_captured {
        let _ = stdout().execute(DisableMouseCapture);
        // What the mouse reported meanwhile is not the editor's to read.
        tty::discard_pending_input();
    }
    tty::suspend_raw_mode()?;
    Ok(())
}

/// Take the terminal back after [`release_terminal`] and repaint everything.
fn reclaim_terminal(terminal: &mut DefaultTerminal, mouse_captured: bool) -> Result<()> {
    use crossterm::event::{EnableBracketedPaste, EnableMouseCapture};

    stdout().execute(EnterAlternateScreen)?;
    let _ = stdout().execute(EnableBracketedPaste);
    if mouse_captured {
        let _ = stdout().execute(EnableMouseCapture);
    }
    tty::resume_raw_mode()?;
    repaint(terminal)
}

/// Clear the screen and redraw all of it on the next frame.
///
/// `Terminal::clear` asks the terminal where its cursor is first and fails
/// when no answer comes, which ended the session on Ctrl+L, on resuming
/// after Ctrl+Z, and after the editor, in a terminal that does not answer.
/// Resizing to the current size clears the same way without asking.
fn repaint(terminal: &mut DefaultTerminal) -> Result<()> {
    let area = terminal.size()?.into();
    terminal.resize(area)?;
    Ok(())
}

/// Suspend the TUI, run an external editor, then restore the TUI.
///
/// If line is provided and the editor supports it, the file will be opened at that line.
/// Uses the provided EditorConfig for editor selection and arguments.
fn run_editor(
    terminal: &mut DefaultTerminal,
    file: &Path,
    line: Option<u32>,
    editor_config: &EditorConfig,
    mouse_captured: bool,
) -> Result<()> {
    release_terminal(mouse_captured)?;

    // Build editor command with config
    let mut builder = Editor::builder()
        .file(file)
        .with_config(editor_config.clone());

    if let Some(l) = line {
        builder = builder.line(l);
    }

    let result = builder.open();
    signals::forget_interrupt();

    reclaim_terminal(terminal, mouse_captured)?;
    result.map_err(|e| color_eyre::eyre::eyre!("{}", e))
}

/// Stop the process the way Ctrl+Z stops any other program, and pick up
/// where it left off when the shell resumes it. Raw mode turns Ctrl+Z into an
/// ordinary key, so the terminal never sends the signal itself.
#[cfg(unix)]
fn suspend_to_shell(terminal: &mut DefaultTerminal, mouse_captured: bool) -> Result<()> {
    release_terminal(mouse_captured)?;
    // SAFETY: raising a signal on our own process has no memory-safety
    // preconditions; SIGTSTP stops it here until SIGCONT.
    unsafe {
        libc::raise(libc::SIGTSTP);
    }
    reclaim_terminal(terminal, mouse_captured)
}

/// Run the TUI application.
///
/// This function handles the main event loop for the interactive terminal interface.
/// It processes keyboard events and renders the UI until the user quits.
///
/// # Arguments
///
/// * `terminal` - A mutable reference to a ratatui terminal
/// * `app` - The App instance to run
///
/// # Returns
///
/// Returns `Ok(())` on successful exit, or an error if something goes wrong.
pub fn run(terminal: &mut DefaultTerminal, app: App) -> Result<()> {
    let mut app = app;
    app.resume_position();
    let result = event_loop(terminal, &mut app);
    app.checkpoint();
    app.remember_position();
    result
}

fn event_loop(terminal: &mut DefaultTerminal, app: &mut App) -> Result<()> {
    // Handle startup file picker if needed (scans directory)
    if app.startup_needs_file_picker {
        app.enter_file_picker();
    }

    // Create file watcher for live reload
    let mut file_watcher = watcher::FileWatcher::new().ok();
    if let Some(ref mut watcher) = file_watcher {
        let _ = watcher.watch(&app.current_file_path);
    }

    let mut needs_redraw = true;
    // A change on disk that arrived while edits were pending.
    let mut reload_deferred = false;

    // A failed checkpoint must not retry a full document write on every
    // animation frame. Retry on the next edit, save, discard or exit.
    let mut last_checkpoint = None;
    loop {
        let state = (app.document_revision, app.has_unsaved_changes());
        if last_checkpoint != Some(state) {
            app.checkpoint();
            last_checkpoint = Some(state);
        }
        if signals::should_exit() {
            return Ok(());
        }
        if app.sync_native_animation_activation() {
            // Direct terminal images outlive Ratatui buffer cells. Clear once
            // when their target changes so a deselected or moved GIF cannot
            // remain painted at its old location.
            repaint(terminal)?;
            needs_redraw = true;
        }
        needs_redraw |= app.poll_tools();
        if app.process_image_results() {
            needs_redraw = true;
        }
        if app.advance_modal_animation() {
            needs_redraw = true;
        }

        if needs_redraw {
            app.prepare_iterm_animation_frame();
            // Each frame is one synchronized update. Besides not tearing, it
            // keeps images in tmux: tmux passes cells on one by one without
            // the marks that place a kitty image's rows, and only redraws the
            // pane in full, marks and all, when an update like this ends.
            crossterm::queue!(
                terminal.backend_mut(),
                crossterm::terminal::BeginSynchronizedUpdate
            )?;
            let draw_result = terminal.draw(|frame| ui::render(frame, app)).map(drop);
            crossterm::execute!(
                terminal.backend_mut(),
                crossterm::terminal::EndSynchronizedUpdate
            )?;
            draw_result?;

            let mut output = stdout();
            if let Err(error) = app.transmit_staged_iterm_animation(&mut output) {
                app.disable_iterm_animation(&error);
                repaint(terminal)?;
                needs_redraw = true;
                continue;
            }

            // If what is drawn as pictures changed during this frame (a
            // diagram's size arrived), draw again at once, so the rows it
            // is given are right without waiting for a key.
            if app.pictures_stale {
                needs_redraw = true;
                continue;
            }

            needs_redraw = false;
        }

        if app.file_picker.poll_preview() {
            needs_redraw = true;
            continue;
        }

        // Update file watcher if the current file changed (e.g., via navigation)
        if app.file_path_changed {
            app.file_path_changed = false;
            if let Some(ref mut watcher) = file_watcher {
                let _ = watcher.watch(&app.current_file_path);
            }
        }

        // Handle pending editor file open (from link following non-markdown files)
        if let Some(file_path) = app.pending_editor_file.take() {
            let filename = file_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file");
            let editor_config = app.editor_config();
            match run_editor(
                terminal,
                &file_path,
                None,
                &editor_config,
                app.mouse_capture,
            ) {
                Ok(_) => {
                    app.status_message = Some(format!("✓ Opened {} in editor", filename));
                }
                Err(e) => {
                    app.status_message = Some(format!("✗ Failed to open {}: {}", filename, e));
                }
            }
            needs_redraw = true;
            continue; // Redraw after returning from editor
        }

        // Poll for events with dynamic timeout:
        // - When GIF is animating: use time until next frame (for smooth playback)
        // - Otherwise: 100ms for responsive UI updates
        let mut poll_timeout = app
            .time_until_next_frame()
            .unwrap_or(Duration::from_millis(100));
        if app.has_pending_image_work() {
            poll_timeout = poll_timeout.min(IMAGE_WORK_POLL_INTERVAL);
        }
        // Wake when a timed status message is due to go, so it goes then
        // rather than at the next keypress.
        if let Some(remaining) = app.status_message_expires_in() {
            poll_timeout = poll_timeout.min(remaining.max(Duration::from_millis(1)));
        }
        if let Some(remaining) = app.section_highlight_expires_in() {
            poll_timeout = poll_timeout.min(remaining.max(Duration::from_millis(1)));
        }
        // Holding the pointer past the content's edge keeps scrolling even
        // when the terminal sends no further motion events.
        if app.text_dragging {
            poll_timeout = poll_timeout.min(Duration::from_millis(30));
        }
        let event_ready = tty::poll_event(poll_timeout)?;

        // Check the file watcher every iteration, regardless of whether there
        // was a keyboard event. Otherwise a debounced reload could stall
        // behind a stream of keypresses indefinitely.
        let changed_on_disk = file_watcher
            .as_mut()
            .is_some_and(|watcher| watcher.check_for_changes())
            && (!app.holds_unsaved_work() || !app.disk_matches_baseline());
        if changed_on_disk && app.holds_unsaved_work() {
            // Never clobber buffered edits with an external reload. It is
            // remembered and runs once they are saved or undone; dropped,
            // the change never appeared and every later save was refused
            // as a change made on disk.
            reload_deferred = true;
            app.status_message = Some(
                "⚠ File changed on disk — reload waits until the unsaved edits are saved or undone"
                    .to_string(),
            );
            needs_redraw = true;
        } else if changed_on_disk || (reload_deferred && !app.holds_unsaved_work()) {
            reload_deferred = false;
            {
                // A selection names text the reload replaces. Let it go
                // first, so a selection made in interactive mode returns
                // there and has its elements indexed again below.
                if app.mode == app::AppMode::TextSelection {
                    app.cancel_text_selection();
                }
                // Save state before reload
                let was_interactive = app.mode == app::AppMode::Focused;
                let saved_scroll = app.content_scroll;
                let saved_element_idx = app.interactive_state.current_index;

                // File changed externally - reload with state preservation
                match app.reload_current_file() {
                    Err(e) => {
                        app.status_message = Some(format!("✗ Reload failed: {}", e));
                        needs_redraw = true;
                    }
                    // Disk content matches what we have (e.g. the echo of our
                    // own save arriving after the suppression window) — ignore.
                    Ok(false) => {}
                    Ok(true) => {
                        // Lay the reloaded section out as any section is,
                        // which indexes its elements: skipping this left the
                        // whole document's elements, which inline images
                        // were placed by. The scroll is put back after.
                        app.update_content_metrics();
                        // Re-index interactive elements if in interactive mode
                        if was_interactive {
                            app.reindex_interactive_elements();
                            // Restore element selection if still valid
                            if let Some(idx) = saved_element_idx
                                && idx < app.interactive_state.elements.len()
                            {
                                app.interactive_state.current_index = Some(idx);
                            } else {
                                app.exit_interactive_mode();
                            }
                        }
                        // Restore scroll position
                        app.restore_scroll(saved_scroll);

                        app.status_message = Some("↻ File reloaded (external change)".to_string());
                        needs_redraw = true;
                    }
                }
            }
        }

        if !event_ready {
            if app.auto_scroll_text_selection() {
                needs_redraw = true;
            }
            // A message or a highlight that has run out goes with the next
            // frame. Checked after the image work below, it never went
            // while an image was decoding, and the loop, woken for it,
            // polled every millisecond until the image was done.
            if app.status_message_expires_in() == Some(Duration::ZERO)
                || app.section_highlight_expires_in() == Some(Duration::ZERO)
            {
                needs_redraw = true;
            }
            if app.has_pending_image_work() {
                // The next loop drains completed work. If the worker is still
                // busy, the short dynamic timeout remains in effect.
                continue;
            }
            // GIF animation needs redraw on timeout
            if app.is_image_modal_open() && app.image_modal_frame_count() > 1 {
                needs_redraw = true;
            }
            continue;
        }

        let event = tty::read_event()?;

        // The mouse: a click, a drag or the wheel. Some amount to an action,
        // which runs as a key's does. The pointer only moving is no reason
        // to draw the screen again, which it used to do for every cell it
        // crossed.
        if let Some(mouse) = event.as_mouse_event() {
            let prev_status = app.status_message.clone();
            let prev_status_time = app.status_message_time;
            let (action, changed) = app::handle_mouse(app, mouse);
            needs_redraw |= changed || action.is_some();
            if let Some(action) = action
                && run_action(terminal, app, action)?
            {
                return Ok(());
            }
            if app.status_message != prev_status && app.status_message_time == prev_status_time {
                app.status_message_time = None;
            }
            continue;
        }

        // Any other input event requires a redraw
        needs_redraw = true;

        // Bracketed paste arrives as one event, preventing pasted text from
        // being interpreted as navigation commands.
        if let Some(pasted) = event.as_paste_event() {
            app.apply_text_input_paste(pasted);
            continue;
        }

        if let Some(key) = event.as_key_press_event() {
            // A key may move what is on screen out from under the pointer.
            app.forget_hover();
            // A sticky message (error set without a timestamp) stays visible
            // until the user presses a key; dismiss it now. Track the message
            // state so anything set directly during this keypress is marked
            // sticky for the next one.
            app.dismiss_sticky_status_message();
            let prev_status = app.status_message.clone();
            let prev_status_time = app.status_message_time;

            // Handle text input modes separately - these need raw character input
            let handled = handle_text_input(app, key.code, key.modifiers);

            if !handled {
                // Handle vim-style count prefix (digits before motion commands)
                // Only in modes where count makes sense (Normal, Interactive)
                // Skip in LinkFollow mode where 1-9 jump to links
                let digit_handled = if let KeyCode::Char(c) = key.code {
                    if c.is_ascii_digit()
                        && key.modifiers.is_empty()
                        && matches!(
                            app.current_keybinding_mode(),
                            KeybindingMode::Normal | KeybindingMode::Interactive
                        )
                    {
                        // Special case: '0' without existing count goes to start (like vim)
                        if c == '0' && !app.has_count() {
                            false // Let '0' be handled as a motion (go to first)
                        } else {
                            app.accumulate_count_digit(c)
                        }
                    } else {
                        false
                    }
                } else {
                    false
                };

                if !digit_handled {
                    // Try to get an action from the keybinding system
                    if let Some(action) = app.get_action_for_key(key.code, key.modifiers) {
                        if run_action(terminal, app, action)? {
                            return Ok(());
                        }
                    } else {
                        // No action found - clear count prefix (invalid key cancels count)
                        app.clear_count();
                    }
                }
            }

            // Anything assigned directly to status_message during this
            // keypress (without refreshing the timestamp) is treated as
            // sticky: it stays visible until the next keypress.
            if app.status_message != prev_status && app.status_message_time == prev_status_time {
                app.status_message_time = None;
            }
        }
    }
}

/// Run `action` and do what it asks of the terminal: an editor, a redraw,
/// a suspend. Returns whether it was to quit.
fn run_action(terminal: &mut DefaultTerminal, app: &mut App, action: Action) -> Result<bool> {
    // CommandPalette confirm routes through the palette executor; everything
    // else through the action dispatch. Both produce an ActionResult.
    let result = if action == Action::ConfirmAction && app.mode == app::AppMode::CommandPalette {
        app.execute_selected_command()
    } else {
        app.execute_action(action)
    };
    // A count applies to the action right after it. Left over, `3`, Enter,
    // `j` moved three rows.
    app.clear_count();
    match result {
        ActionResult::Quit => return Ok(true),
        ActionResult::RunEditor(path, line) => {
            let editor_config = app.editor_config();
            match run_editor(terminal, &path, line, &editor_config, app.mouse_capture) {
                Ok(_) => {
                    // The user deliberately edited the file externally, so
                    // the on-disk version wins over any buffered edits.
                    let had_pending = app.has_unsaved_changes();
                    match app.reload_current_file() {
                        Err(e) => {
                            app.status_message = Some(format!("✗ Failed to reload: {}", e));
                        }
                        Ok(reloaded) => {
                            if reloaded && had_pending {
                                // They were made in the document the file
                                // has just replaced.
                                app.forget_pending_edits();
                                app.status_message = Some(
                                    "✓ File reloaded after editing (buffered edits discarded)"
                                        .to_string(),
                                );
                            } else if reloaded {
                                app.status_message =
                                    Some("✓ File reloaded after editing".to_string());
                            }
                        }
                    }
                    app.update_content_metrics();
                }
                Err(e) => {
                    app.status_message = Some(format!("✗ Editor failed: {}", e));
                }
            }
        }
        ActionResult::Redraw => {
            repaint(terminal)?;
        }
        ActionResult::Suspend => {
            #[cfg(unix)]
            suspend_to_shell(terminal, app.mouse_capture)?;
            #[cfg(not(unix))]
            {
                app.status_message =
                    Some("Suspending is not supported on this platform".to_string());
            }
        }
        ActionResult::Continue => {}
    }
    Ok(false)
}

/// Handle text input for search/edit modes.
/// Returns true if the key was handled by an active input field.
///
/// All six input fields share the same editing behavior: plain characters
/// insert (Shift allowed for capitals), Ctrl+U clears, Ctrl+W deletes the
/// trailing word, and any other modifier chord falls through to the
/// keybinding system instead of inserting a literal character.
fn handle_text_input(
    app: &mut App,
    code: KeyCode,
    modifiers: crossterm::event::KeyModifiers,
) -> bool {
    use crate::tui::app::TextInputEdit;
    use crossterm::event::KeyModifiers;

    if app.cell_cursor_key(code, modifiers) || app.inspector_key(code, modifiers) {
        return true;
    }
    let chorded =
        modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER);

    let edit = match code {
        KeyCode::Char('u') if modifiers == KeyModifiers::CONTROL => TextInputEdit::Clear,
        KeyCode::Char('w') if modifiers == KeyModifiers::CONTROL => TextInputEdit::DeleteWord,
        KeyCode::Char(c) if !chorded => TextInputEdit::Insert(c),
        _ => return false,
    };

    app.apply_text_input_edit(edit)
}
