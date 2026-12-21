//! Default keybindings for treemd
//!
//! This module defines the default keybindings that are used when no
//! user configuration is provided. Uses keybinds-rs key string syntax.

use super::{Action, KeybindingMode, Keybindings};

/// Create the default keybindings configuration
pub fn default_keybindings() -> Keybindings {
    let mut kb = Keybindings::new();

    // Normal mode
    add_normal_mode(&mut kb);

    // Help mode
    add_help_mode(&mut kb);

    // Theme picker mode
    add_theme_picker_mode(&mut kb);

    // Interactive mode
    add_interactive_mode(&mut kb);

    // Text selection
    add_text_selection_mode(&mut kb);

    // Interactive table mode
    add_interactive_table_mode(&mut kb);

    // Link follow mode
    add_link_follow_mode(&mut kb);

    // Link search mode
    add_link_search_mode(&mut kb);

    // File picker mode
    add_file_picker_mode(&mut kb);

    // File search mode
    add_file_search_mode(&mut kb);

    // Search mode
    add_search_mode(&mut kb);

    // Doc search mode
    add_doc_search_mode(&mut kb);

    // Command palette mode
    add_command_palette_mode(&mut kb);

    // Confirm dialog mode
    add_confirm_dialog_mode(&mut kb);

    // Cell edit mode
    add_cell_edit_mode(&mut kb);

    // Image viewer
    add_image_viewer_mode(&mut kb);

    kb
}

/// Bind a key, panicking on invalid key syntax (only used for built-in defaults)
fn bind(kb: &mut Keybindings, mode: KeybindingMode, key: &str, action: Action) {
    kb.bind(mode, key, action)
        .unwrap_or_else(|e| panic!("Invalid default keybinding '{}': {}", key, e));
}

fn add_normal_mode(kb: &mut Keybindings) {
    use Action::*;
    use KeybindingMode::Normal;

    // Navigation
    bind(kb, Normal, "j", Next);
    bind(kb, Normal, "Down", Next);
    bind(kb, Normal, "k", Previous);
    bind(kb, Normal, "Up", Previous);
    bind(kb, Normal, "g", First);
    bind(kb, Normal, "0", First);
    bind(kb, Normal, "G", Last);
    bind(kb, Normal, "d", PageDown);
    bind(kb, Normal, "PageDown", PageDown);
    bind(kb, Normal, "u", PageUp);
    bind(kb, Normal, "PageUp", PageUp);
    // As in vim and less
    bind(kb, Normal, "Ctrl+d", PageDown);
    bind(kb, Normal, "Ctrl+u", PageUp);
    bind(kb, Normal, "Ctrl+f", PageDown);
    bind(kb, Normal, "Ctrl+b", PageUp);
    bind(kb, Normal, "Home", First);
    bind(kb, Normal, "End", Last);
    bind(kb, Normal, "p", JumpToParent);
    // Scroll the content a line without moving the outline selection, as in
    // vim. These actions existed with no key to run them.
    bind(kb, Normal, "Ctrl+e", ScrollDown);
    bind(kb, Normal, "Ctrl+y", ScrollUp);

    // Outline
    bind(kb, Normal, "Enter", ToggleExpand);
    bind(kb, Normal, "Space", ToggleExpand);
    bind(kb, Normal, "Tab", FocusNextWidget);
    bind(kb, Normal, "Shift+Tab", FocusPreviousWidget);
    bind(kb, Normal, "F6", ToggleFocus);
    bind(kb, Normal, "Shift+F6", ToggleFocusBack);
    bind(kb, Normal, "h", Collapse);
    bind(kb, Normal, "Left", Collapse);
    bind(kb, Normal, "l", Expand);
    bind(kb, Normal, "Right", Expand);
    bind(kb, Normal, "w", ToggleOutline);
    bind(kb, Normal, "[", OutlineWidthDecrease);
    bind(kb, Normal, "]", OutlineWidthIncrease);
    bind(kb, Normal, "T", ToggleTodoFilter);
    bind(kb, Normal, "#", ToggleHeadingMarkers);

    // Bookmarks
    bind(kb, Normal, "m", SetBookmark);
    bind(kb, Normal, "'", JumpToBookmark);

    // Mode transitions
    bind(kb, Normal, "i", EnterInteractiveMode);
    bind(kb, Normal, "f", EnterLinkFollowMode);
    bind(kb, Normal, "s", EnterSearchMode);
    bind(kb, Normal, "/", EnterDocSearch);
    bind(kb, Normal, ":", OpenCommandPalette);
    bind(kb, Normal, "v", StartTextSelection);
    bind(kb, Normal, "V", StartLineSelection);

    // View
    bind(kb, Normal, "r", ToggleRawSource);
    bind(kb, Normal, "M", ToggleMouseCapture);
    bind(kb, Normal, "t", ToggleThemePicker);
    bind(kb, Normal, "?", ToggleHelp);

    // Clipboard
    bind(kb, Normal, "y", CopyContent);
    bind(kb, Normal, "Y", CopyAnchor);

    // File operations
    bind(kb, Normal, "b", GoBack);
    bind(kb, Normal, "Backspace", GoBack);
    bind(kb, Normal, "F", GoForward);
    bind(kb, Normal, "e", OpenInEditor);
    bind(kb, Normal, "Ctrl+o", OpenFilePicker);
    bind(kb, Normal, "o", OpenFilePicker);

    // Application
    bind(kb, Normal, "q", Quit);
    // Raw mode turns Ctrl+C into an ordinary key, so without this it did
    // nothing at all. Quit still asks first when there are unsaved edits.
    // Every mode binds it: where `q` quits it quits, and where text is
    // typed or a question asked it cancels, as Escape does.
    bind(kb, Normal, "Ctrl+c", Quit);
    // Esc backs out (clears search/filter, shows quit hint) instead of
    // terminating the session — q is the deliberate quit key.
    bind(kb, Normal, "Escape", ExitMode);
    bind(kb, Normal, "Ctrl+l", Redraw);
    // Raw mode turns Ctrl+Z into an ordinary key as well.
    bind(kb, Normal, "Ctrl+z", Suspend);

    // Note: digits 1-9 act as a vim-style count prefix in Normal mode (e.g.
    // `5j`) and are consumed before keybinding dispatch, so the
    // JumpToHeading1-9 actions ship unbound. They remain available for users
    // to bind to other keys in their config.

    // Search match navigation (when matches exist)
    bind(kb, Normal, "n", NextMatch);
    bind(kb, Normal, "N", PrevMatch);
}

fn add_help_mode(kb: &mut Keybindings) {
    use Action::*;
    use KeybindingMode::Help;

    // Navigation
    bind(kb, Help, "j", HelpScrollDown);
    bind(kb, Help, "Down", HelpScrollDown);
    bind(kb, Help, "k", HelpScrollUp);
    bind(kb, Help, "Up", HelpScrollUp);
    bind(kb, Help, "d", PageDown);
    bind(kb, Help, "PageDown", PageDown);
    bind(kb, Help, "u", PageUp);
    bind(kb, Help, "PageUp", PageUp);
    bind(kb, Help, "Ctrl+d", PageDown);
    bind(kb, Help, "Ctrl+u", PageUp);
    bind(kb, Help, "g", First);
    bind(kb, Help, "G", Last);
    bind(kb, Help, "Home", First);
    bind(kb, Help, "End", Last);

    // Close help
    bind(kb, Help, "?", ToggleHelp);
    bind(kb, Help, "Escape", ToggleHelp);

    // Clipboard (available everywhere)
    bind(kb, Help, "y", CopyContent);
    bind(kb, Help, "Y", CopyAnchor);

    // q closes help, as it closes a pager; Ctrl+c does what q does
    bind(kb, Help, "q", ToggleHelp);
    bind(kb, Help, "Ctrl+c", ToggleHelp);
}

fn add_theme_picker_mode(kb: &mut Keybindings) {
    use Action::*;
    use KeybindingMode::ThemePicker;

    // Navigation
    bind(kb, ThemePicker, "j", ThemePickerNext);
    bind(kb, ThemePicker, "Down", ThemePickerNext);
    bind(kb, ThemePicker, "k", ThemePickerPrevious);
    bind(kb, ThemePicker, "Up", ThemePickerPrevious);

    // Actions
    bind(kb, ThemePicker, "Enter", ApplyTheme);
    bind(kb, ThemePicker, "Escape", ToggleThemePicker);

    // Clipboard (available everywhere)
    bind(kb, ThemePicker, "y", CopyContent);
    bind(kb, ThemePicker, "Y", CopyAnchor);

    // Quit
    // q cancels, putting the theme back, as Esc does
    bind(kb, ThemePicker, "q", ToggleThemePicker);
    bind(kb, ThemePicker, "Ctrl+c", ToggleThemePicker);
}

fn add_interactive_mode(kb: &mut Keybindings) {
    use Action::*;
    use KeybindingMode::Interactive;

    // Exit
    bind(kb, Interactive, "Escape", ExitInteractiveMode);
    bind(kb, Interactive, "i", ExitInteractiveMode);
    bind(kb, Interactive, "F6", ToggleFocus);
    bind(kb, Interactive, "Shift+F6", ToggleFocusBack);

    // Navigation
    bind(kb, Interactive, "j", InteractiveNext);
    bind(kb, Interactive, "Down", InteractiveNext);
    bind(kb, Interactive, "k", InteractivePrevious);
    bind(kb, Interactive, "Up", InteractivePrevious);

    // Keep the original action names for custom focus bindings.
    bind(kb, Interactive, "Tab", InteractiveNextLink);
    bind(kb, Interactive, "Shift+Tab", InteractivePreviousLink);

    // Activate element
    bind(kb, Interactive, "Enter", InteractiveActivate);
    bind(kb, Interactive, "Space", InteractiveActivate);

    // Page navigation
    bind(kb, Interactive, "d", PageDown);
    bind(kb, Interactive, "PageDown", PageDown);
    bind(kb, Interactive, "u", PageUp);
    bind(kb, Interactive, "PageUp", PageUp);
    bind(kb, Interactive, "Ctrl+d", PageDown);
    bind(kb, Interactive, "Ctrl+u", PageUp);
    bind(kb, Interactive, "g", First);
    bind(kb, Interactive, "0", First);
    bind(kb, Interactive, "G", Last);
    bind(kb, Interactive, "Home", First);
    bind(kb, Interactive, "End", Last);

    // Document search from interactive mode
    bind(kb, Interactive, "/", EnterDocSearch);
    bind(kb, Interactive, "v", StartTextSelection);
    bind(kb, Interactive, "V", StartLineSelection);

    // Search match navigation
    bind(kb, Interactive, "n", NextMatch);
    bind(kb, Interactive, "N", PrevMatch);

    // Clipboard
    bind(kb, Interactive, "y", CopyContent);

    // Undo last edit
    bind(kb, Interactive, "Ctrl+z", UndoEdit);

    // Open in editor
    bind(kb, Interactive, "e", OpenInEditor);

    // Quit
    bind(kb, Interactive, "q", Quit);
    bind(kb, Interactive, "Ctrl+c", Quit);
}

fn add_interactive_table_mode(kb: &mut Keybindings) {
    use Action::*;
    use KeybindingMode::InteractiveTable;

    bind(kb, InteractiveTable, "Escape", ExitMode);
    bind(kb, InteractiveTable, "i", ExitInteractiveMode);
    bind(kb, InteractiveTable, "Tab", FocusNextWidget);
    bind(kb, InteractiveTable, "Shift+Tab", FocusPreviousWidget);
    bind(kb, InteractiveTable, "F6", ToggleFocus);
    bind(kb, InteractiveTable, "Shift+F6", ToggleFocusBack);

    // Table navigation
    bind(kb, InteractiveTable, "h", InteractiveLeft);
    bind(kb, InteractiveTable, "Left", InteractiveLeft);
    bind(kb, InteractiveTable, "l", InteractiveRight);
    bind(kb, InteractiveTable, "Right", InteractiveRight);
    bind(kb, InteractiveTable, "j", InteractiveNext);
    bind(kb, InteractiveTable, "Down", InteractiveNext);
    bind(kb, InteractiveTable, "k", InteractivePrevious);
    bind(kb, InteractiveTable, "Up", InteractivePrevious);

    // Clipboard
    bind(kb, InteractiveTable, "H", EditTableHeader);
    bind(kb, InteractiveTable, "z", ExploreTable);
    bind(kb, InteractiveTable, "f", ExploreTable);
    bind(kb, InteractiveTable, "/", EnterSearchMode);
    bind(kb, InteractiveTable, "s", CommandPaletteAutocomplete);
    bind(kb, InteractiveTable, "y", CopyTableCell);
    bind(kb, InteractiveTable, "Y", CopyTableRow);
    bind(kb, InteractiveTable, "r", CopyTableMarkdown);

    // Activate (follow link or edit cell)
    bind(kb, InteractiveTable, "Enter", InteractiveActivate);

    // Select the table's text without leaving the keyboard
    bind(kb, InteractiveTable, "v", StartTextSelection);
    bind(kb, InteractiveTable, "V", StartLineSelection);

    // Undo last edit
    bind(kb, InteractiveTable, "Ctrl+z", UndoEdit);

    // Quit
    bind(kb, InteractiveTable, "q", Quit);
    bind(kb, InteractiveTable, "Ctrl+c", Quit);
}

fn add_text_selection_mode(kb: &mut Keybindings) {
    use Action::*;
    use KeybindingMode::TextSelection;

    // Motions
    bind(kb, TextSelection, "h", TextSelectionLeft);
    bind(kb, TextSelection, "Left", TextSelectionLeft);
    bind(kb, TextSelection, "l", TextSelectionRight);
    bind(kb, TextSelection, "Right", TextSelectionRight);
    bind(kb, TextSelection, "j", TextSelectionDown);
    bind(kb, TextSelection, "Down", TextSelectionDown);
    bind(kb, TextSelection, "k", TextSelectionUp);
    bind(kb, TextSelection, "Up", TextSelectionUp);
    bind(kb, TextSelection, "0", TextSelectionLineStart);
    bind(kb, TextSelection, "Home", TextSelectionLineStart);
    bind(kb, TextSelection, "$", TextSelectionLineEnd);
    bind(kb, TextSelection, "End", TextSelectionLineEnd);
    bind(kb, TextSelection, "g", TextSelectionFirst);
    bind(kb, TextSelection, "G", TextSelectionLast);
    bind(kb, TextSelection, "Ctrl+d", TextSelectionPageDown);
    bind(kb, TextSelection, "PageDown", TextSelectionPageDown);
    bind(kb, TextSelection, "Ctrl+u", TextSelectionPageUp);
    bind(kb, TextSelection, "PageUp", TextSelectionPageUp);

    // Switch between character and line selection, and work on the ends.
    bind(kb, TextSelection, "v", StartTextSelection);
    bind(kb, TextSelection, "V", StartLineSelection);
    bind(kb, TextSelection, "o", SwapTextSelectionEnds);

    // Copy and leave, or clear the selection.
    bind(kb, TextSelection, "y", CopyTextSelection);
    bind(kb, TextSelection, "Enter", CopyTextSelection);
    bind(kb, TextSelection, "Escape", CancelTextSelection);
    bind(kb, TextSelection, "Ctrl+c", CancelTextSelection);
}

fn add_link_follow_mode(kb: &mut Keybindings) {
    use Action::*;
    use KeybindingMode::LinkFollow;

    // Exit
    bind(kb, LinkFollow, "Escape", ExitMode);

    // Navigation
    bind(kb, LinkFollow, "j", NextLink);
    bind(kb, LinkFollow, "Down", NextLink);
    bind(kb, LinkFollow, "Tab", NextLink);
    bind(kb, LinkFollow, "k", PreviousLink);
    bind(kb, LinkFollow, "Up", PreviousLink);
    bind(kb, LinkFollow, "Shift+Tab", PreviousLink);

    // Actions
    bind(kb, LinkFollow, "Enter", FollowLink);
    bind(kb, LinkFollow, "/", LinkSearch);
    bind(kb, LinkFollow, "p", JumpToParent);

    // Jump to link by number
    bind(kb, LinkFollow, "1", JumpToLink1);
    bind(kb, LinkFollow, "2", JumpToLink2);
    bind(kb, LinkFollow, "3", JumpToLink3);
    bind(kb, LinkFollow, "4", JumpToLink4);
    bind(kb, LinkFollow, "5", JumpToLink5);
    bind(kb, LinkFollow, "6", JumpToLink6);
    bind(kb, LinkFollow, "7", JumpToLink7);
    bind(kb, LinkFollow, "8", JumpToLink8);
    bind(kb, LinkFollow, "9", JumpToLink9);

    // Clipboard
    bind(kb, LinkFollow, "y", CopyContent);
    bind(kb, LinkFollow, "Y", CopyAnchor);

    // Quit
    bind(kb, LinkFollow, "q", Quit);
    bind(kb, LinkFollow, "Ctrl+c", Quit);
}

fn add_link_search_mode(kb: &mut Keybindings) {
    use Action::*;
    use KeybindingMode::LinkSearch;

    // Exit search (back to link follow)
    bind(kb, LinkSearch, "Escape", ExitMode);
    bind(kb, LinkSearch, "Ctrl+c", ExitMode);

    // Select filtered result
    bind(kb, LinkSearch, "Enter", FollowLink);

    // Navigation while searching
    bind(kb, LinkSearch, "Down", NextLink);
    bind(kb, LinkSearch, "Up", PreviousLink);

    // Delete character
    bind(kb, LinkSearch, "Backspace", SearchBackspace);
}

fn add_search_mode(kb: &mut Keybindings) {
    use Action::*;
    use KeybindingMode::Search;

    // Exit search
    bind(kb, Search, "Escape", ExitMode);
    bind(kb, Search, "Ctrl+c", ExitMode);

    // Confirm search (select result)
    bind(kb, Search, "Enter", ConfirmAction);

    // Delete character
    bind(kb, Search, "Backspace", SearchBackspace);

    // Toggle to doc search
    bind(kb, Search, "Tab", ToggleSearchMode);
}

fn add_doc_search_mode(kb: &mut Keybindings) {
    use Action::*;
    use KeybindingMode::DocSearch;

    // Exit search
    bind(kb, DocSearch, "Escape", ExitMode);
    bind(kb, DocSearch, "Ctrl+c", ExitMode);

    // Accept search and enter navigation mode
    bind(kb, DocSearch, "Enter", ConfirmAction);

    // Delete character
    bind(kb, DocSearch, "Backspace", SearchBackspace);

    // Navigate matches (after accepting with Enter)
    bind(kb, DocSearch, "n", NextMatch);
    bind(kb, DocSearch, "N", PrevMatch);
    bind(kb, DocSearch, "Down", NextMatch);
    bind(kb, DocSearch, "Up", PrevMatch);

    // Toggle to outline search (while typing), or cycle matches (after Enter)
    bind(kb, DocSearch, "Tab", ToggleSearchMode);
    bind(kb, DocSearch, "Shift+Tab", PrevMatch);

    // Re-enter search input with /
    bind(kb, DocSearch, "/", EnterDocSearch);

    // Reading with the matches highlighted, once Enter has accepted the
    // search: these keys did nothing there. While the query is typed they
    // are text, taken before any binding.
    bind(kb, DocSearch, "j", ScrollDown);
    bind(kb, DocSearch, "k", ScrollUp);
    bind(kb, DocSearch, "d", PageDown);
    bind(kb, DocSearch, "PageDown", PageDown);
    bind(kb, DocSearch, "u", PageUp);
    bind(kb, DocSearch, "PageUp", PageUp);
    bind(kb, DocSearch, "Ctrl+d", PageDown);
    bind(kb, DocSearch, "Ctrl+u", PageUp);
    bind(kb, DocSearch, "g", First);
    bind(kb, DocSearch, "G", Last);
    bind(kb, DocSearch, "q", Quit);
}

fn add_command_palette_mode(kb: &mut Keybindings) {
    use Action::*;
    use KeybindingMode::CommandPalette;

    // Exit
    bind(kb, CommandPalette, "Escape", ExitMode);
    bind(kb, CommandPalette, "Ctrl+c", ExitMode);

    // Execute selected command
    bind(kb, CommandPalette, "Enter", ConfirmAction);

    // Navigation. Letters are typed into the query before any binding is
    // looked up, so `j` and `k`, bound here until 0.12, never did anything.
    bind(kb, CommandPalette, "Down", CommandPaletteNext);
    bind(kb, CommandPalette, "Up", CommandPalettePrev);

    // Autocomplete selected command
    bind(kb, CommandPalette, "Tab", CommandPaletteAutocomplete);

    // Delete character
    bind(kb, CommandPalette, "Backspace", SearchBackspace);
}

fn add_confirm_dialog_mode(kb: &mut Keybindings) {
    use Action::*;
    use KeybindingMode::ConfirmDialog;

    // Confirm
    bind(kb, ConfirmDialog, "y", ConfirmAction);
    bind(kb, ConfirmDialog, "Y", ConfirmAction);
    bind(kb, ConfirmDialog, "Enter", ConfirmAction);

    // Cancel
    bind(kb, ConfirmDialog, "n", CancelAction);
    bind(kb, ConfirmDialog, "N", CancelAction);
    bind(kb, ConfirmDialog, "Escape", CancelAction);
    bind(kb, ConfirmDialog, "Ctrl+c", CancelAction);

    // Discard and quit (for unsaved changes dialogs)
    bind(kb, ConfirmDialog, "q", DiscardAndQuit);

    // Discard and continue (for navigation with unsaved changes)
    bind(kb, ConfirmDialog, "d", DiscardAndContinue);
}

fn add_cell_edit_mode(kb: &mut Keybindings) {
    use Action::*;
    use KeybindingMode::CellEdit;

    // Cancel editing
    bind(kb, CellEdit, "Escape", CancelAction);
    bind(kb, CellEdit, "Ctrl+c", CancelAction);

    // Confirm edit
    bind(kb, CellEdit, "Enter", ConfirmAction);

    // Delete character
    bind(kb, CellEdit, "Backspace", SearchBackspace);
}

fn add_file_picker_mode(kb: &mut Keybindings) {
    use Action::*;
    use KeybindingMode::FilePicker;

    // Navigation
    bind(kb, FilePicker, "j", Next);
    bind(kb, FilePicker, "Down", Next);
    bind(kb, FilePicker, "k", Previous);
    bind(kb, FilePicker, "Up", Previous);
    bind(kb, FilePicker, "Tab", Next);
    bind(kb, FilePicker, "Shift+Tab", Previous);
    bind(kb, FilePicker, "g", First);
    bind(kb, FilePicker, "G", Last);
    bind(kb, FilePicker, "Home", First);
    bind(kb, FilePicker, "End", Last);

    // Selection
    bind(kb, FilePicker, "Enter", FollowLink);

    // Parent directory
    bind(kb, FilePicker, "Backspace", ParentDirectory);

    // Search
    bind(kb, FilePicker, "/", LinkSearch);

    // Toggle hidden files and directories
    bind(kb, FilePicker, "h", ToggleHidden);

    // Exit
    bind(kb, FilePicker, "Escape", ExitMode);
    bind(kb, FilePicker, "q", ExitMode);
    bind(kb, FilePicker, "Ctrl+c", ExitMode);
}

fn add_file_search_mode(kb: &mut Keybindings) {
    use Action::*;
    use KeybindingMode::FileSearch;

    // Navigation while searching
    bind(kb, FileSearch, "Tab", Next);
    bind(kb, FileSearch, "Down", Next);
    bind(kb, FileSearch, "Up", Previous);

    // Exit search
    bind(kb, FileSearch, "Escape", ExitMode);
    bind(kb, FileSearch, "Ctrl+c", ExitMode);
    bind(kb, FileSearch, "Enter", FollowLink);

    // Delete character
    bind(kb, FileSearch, "Backspace", SearchBackspace);
}

fn add_image_viewer_mode(kb: &mut Keybindings) {
    use Action::*;
    use KeybindingMode::ImageViewer;

    // Step through an animation's frames
    bind(kb, ImageViewer, "h", PreviousFrame);
    bind(kb, ImageViewer, "Left", PreviousFrame);
    bind(kb, ImageViewer, "l", NextFrame);
    bind(kb, ImageViewer, "Right", NextFrame);
    bind(kb, ImageViewer, "Space", TogglePlayback);

    // Close the viewer
    bind(kb, ImageViewer, "Escape", ExitMode);
    bind(kb, ImageViewer, "q", ExitMode);
    bind(kb, ImageViewer, "Ctrl+c", ExitMode);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::{KeyCode, KeyEventKind, KeyEventState, KeyModifiers};

    fn make_key_event(code: KeyCode, modifiers: KeyModifiers) -> crossterm::event::KeyEvent {
        crossterm::event::KeyEvent {
            code,
            modifiers,
            kind: KeyEventKind::Press,
            state: KeyEventState::NONE,
        }
    }

    #[test]
    fn test_default_normal_mode() {
        let mut kb = default_keybindings();

        // Check some common bindings
        assert_eq!(
            kb.dispatch(
                KeybindingMode::Normal,
                make_key_event(KeyCode::Char('j'), KeyModifiers::NONE)
            ),
            Some(Action::Next)
        );
        assert_eq!(
            kb.dispatch(
                KeybindingMode::Normal,
                make_key_event(KeyCode::Char('k'), KeyModifiers::NONE)
            ),
            Some(Action::Previous)
        );
        assert_eq!(
            kb.dispatch(
                KeybindingMode::Normal,
                make_key_event(KeyCode::Char('q'), KeyModifiers::NONE)
            ),
            Some(Action::Quit)
        );
        assert_eq!(
            kb.dispatch(
                KeybindingMode::Normal,
                make_key_event(KeyCode::Char('?'), KeyModifiers::NONE)
            ),
            Some(Action::ToggleHelp)
        );
    }

    /// Raw mode makes Ctrl+C and Ctrl+Z ordinary keys, so they do only what
    /// the keymap says. In Normal mode that is quit and suspend; in the
    /// interactive modes Ctrl+Z is still undo.
    #[test]
    fn test_ctrl_c_quits_and_ctrl_z_suspends_only_in_normal_mode() {
        let mut kb = default_keybindings();
        let ctrl = |c| make_key_event(KeyCode::Char(c), KeyModifiers::CONTROL);

        assert_eq!(
            kb.dispatch(KeybindingMode::Normal, ctrl('c')),
            Some(Action::Quit)
        );
        assert_eq!(
            kb.dispatch(KeybindingMode::Normal, ctrl('z')),
            Some(Action::Suspend)
        );
        assert_eq!(
            kb.dispatch(KeybindingMode::Interactive, ctrl('z')),
            Some(Action::UndoEdit)
        );
        assert_eq!(
            kb.dispatch(KeybindingMode::InteractiveTable, ctrl('z')),
            Some(Action::UndoEdit)
        );
    }

    #[test]
    fn test_default_table_mode_copy_bindings() {
        // Regression: the action-dispatch refactor (2ca73a3) silently rebound
        // table-mode y/Y/r to generic CopyContent/CopyAnchor/ToggleRawSource,
        // breaking cell/row/markdown copy. These must map to the table actions.
        let mut kb = default_keybindings();

        assert_eq!(
            kb.dispatch(
                KeybindingMode::InteractiveTable,
                make_key_event(KeyCode::Char('y'), KeyModifiers::NONE)
            ),
            Some(Action::CopyTableCell)
        );
        assert_eq!(
            kb.dispatch(
                KeybindingMode::InteractiveTable,
                make_key_event(KeyCode::Char('Y'), KeyModifiers::SHIFT)
            ),
            Some(Action::CopyTableRow)
        );
        assert_eq!(
            kb.dispatch(
                KeybindingMode::InteractiveTable,
                make_key_event(KeyCode::Char('r'), KeyModifiers::NONE)
            ),
            Some(Action::CopyTableMarkdown)
        );
    }

    #[test]
    fn test_default_mouse_capture_toggle_binding() {
        let mut kb = default_keybindings();
        assert_eq!(
            kb.dispatch(
                KeybindingMode::Normal,
                make_key_event(KeyCode::Char('M'), KeyModifiers::SHIFT)
            ),
            Some(Action::ToggleMouseCapture)
        );
    }

    #[test]
    fn test_default_interactive_mode() {
        let mut kb = default_keybindings();

        assert_eq!(
            kb.dispatch(
                KeybindingMode::Interactive,
                make_key_event(KeyCode::Esc, KeyModifiers::NONE)
            ),
            Some(Action::ExitInteractiveMode)
        );
        assert_eq!(
            kb.dispatch(
                KeybindingMode::Interactive,
                make_key_event(KeyCode::Tab, KeyModifiers::NONE)
            ),
            Some(Action::InteractiveNextLink)
        );
    }

    #[test]
    fn test_all_modes_have_bindings() {
        let kb = default_keybindings();

        for mode in <KeybindingMode as strum::IntoEnumIterator>::iter() {
            assert!(
                kb.get_mode_keybinds(mode).is_some(),
                "Mode {:?} has no bindings",
                mode
            );
            assert!(
                !kb.get_mode_keybinds(mode).unwrap().as_slice().is_empty(),
                "Mode {:?} has empty bindings",
                mode
            );
        }
    }
}
