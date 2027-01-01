//! The mouse: what a frame drew that a click, a drag or the wheel can act
//! on, and what each does.
//!
//! A frame publishes its targets as it draws them, front-most last, so a
//! click finds what is under it without knowing how the screen is laid out.
//!
//! One rule holds for everything that can be selected, in the outline, the
//! content and every list: a click selects it, and a click on what is
//! selected is Enter. So a second click folds a heading, follows a link,
//! opens an image, copies a code block, edits a table cell, runs a command.
//! Nothing a stray click lands on is opened or changed, which matters in a
//! terminal, where the click that focuses a tmux pane is passed on to it.
//! Ctrl or Alt with the click does both at once.
//!
//! Controls act on the first click: a key hint in the footer, an answer in
//! a dialog, a heading's fold arrow, a task's box, a `<details>` summary.

use super::*;
use crate::tui::content_view::{Hit, Press};
use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Position;

/// Something a frame drew that the mouse can act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    /// A pane: the wheel scrolls it, and a click gives it the keys.
    Pane(Focus),
    /// A row of the outline, by its index in the outline's items.
    Heading(usize),
    /// The arrow that folds and unfolds that row of the outline.
    Fold(usize),
    /// The content pane's text. What is under the pointer is looked up in
    /// the layout the frame was drawn from.
    Text,
    /// The column a pane's scrollbar is on.
    Scrollbar(Focus),
    /// The border between the outline and the content, dragged to resize.
    Divider,
    /// A row of the list in the popup in front, by its index in the list.
    Row(usize),
    CodeBody,
    TableFilter(crate::tui::interactive::ElementId),
    Filename,
    Crumb(usize),
    Cell(usize, usize),
    Sort(usize),
    /// A key hint: a click does what the key does.
    Hint(Action),
    /// An answer in a dialog, by the key that gives it.
    Key(KeyCode),
    /// A popup's own surface, which takes the clicks that land on nothing
    /// in it.
    Popup,
    /// What is behind a popup, where a click closes it.
    Backdrop,
}

/// The targets of one frame, in the order they were drawn.
#[derive(Debug, Default)]
pub(crate) struct Targets {
    drawn: Vec<(Rect, Target)>,
    /// What a popup covers: the screen but for the footer, whose hints are
    /// the popup's own keys.
    behind: Rect,
}

impl Targets {
    /// The targets of a frame whose popups cover `behind`.
    pub(crate) fn new(behind: Rect) -> Self {
        Self {
            drawn: Vec::new(),
            behind,
        }
    }

    pub(crate) fn add(&mut self, area: Rect, target: Target) {
        if !area.is_empty() {
            self.drawn.push((area, target));
        }
    }

    /// A popup drawn at `area`. A click beside it closes it.
    pub(crate) fn popup(&mut self, area: Rect) {
        self.add(self.behind, Target::Backdrop);
        self.add(area, Target::Popup);
    }

    /// A dialog drawn at `area`. It has to be answered, so a click beside
    /// it does nothing.
    pub(crate) fn dialog(&mut self, area: Rect) {
        self.add(self.behind, Target::Popup);
        self.add(area, Target::Popup);
    }

    /// The visible rows of a list of `len` items drawn in `area`, one row
    /// each, the first one shown being item `offset`.
    pub(crate) fn rows(&mut self, area: Rect, offset: usize, len: usize) {
        for (row, index) in (offset..len).take(usize::from(area.height)).enumerate() {
            self.add(
                Rect {
                    y: area.y + row as u16,
                    height: 1,
                    ..area
                },
                Target::Row(index),
            );
        }
    }

    /// The front-most target at a point, and where it was drawn.
    pub(crate) fn at(&self, at: Position) -> Option<(Rect, Target)> {
        self.drawn
            .iter()
            .rev()
            .find(|(area, _)| area.contains(at))
            .copied()
    }

    /// Where `target` was drawn.
    pub(crate) fn area(&self, target: Target) -> Option<Rect> {
        self.drawn
            .iter()
            .rev()
            .find(|(_, drawn)| *drawn == target)
            .map(|(area, _)| *area)
    }

    /// The pane at a point, whatever else is drawn over it there.
    fn pane_at(&self, at: Position) -> Option<Focus> {
        self.drawn
            .iter()
            .rev()
            .find_map(|(area, target)| match target {
                Target::Pane(pane) if area.contains(at) => Some(*pane),
                _ => None,
            })
    }
}

/// The click that selected an element in the text, and the view it was
/// made in.
///
/// Selecting an element draws a pointer beside it, which moves its text
/// along the row, so the same cell a moment later may hold the words before
/// it. A second click there still means that element.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Selecting {
    at: Position,
    area: Rect,
    scroll: usize,
    hit: Hit,
}

/// The left button held over the content's text. A plain click is resolved
/// on release, so the same press can become a selection drag.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TextPress {
    pub(crate) at: Position,
    pub(crate) area: Rect,
    pub(crate) origin: SelectionOrigin,
    pub(crate) can_select: bool,
}

/// Lines the wheel scrolls the text a notch, as most terminals do.
const WHEEL_LINES: usize = 3;

/// Handle a mouse event. Returns the action it amounts to, if any, for the
/// event loop to run as it runs a key's, and whether the screen changed.
pub(crate) fn handle_mouse(app: &mut App, mouse: MouseEvent) -> (Option<Action>, bool) {
    let at = Position::new(mouse.column, mouse.row);
    match mouse.kind {
        MouseEventKind::ScrollDown | MouseEventKind::ScrollUp => {
            wheel(app, at, mouse.kind == MouseEventKind::ScrollDown);
            // The text moved under the pointer.
            app.hover_at(at);
            (None, true)
        }
        MouseEventKind::Moved => (None, app.hover_at(at)),
        MouseEventKind::Down(MouseButton::Left) => {
            // A click can open and close a mode without a key ever being
            // dispatched there, so mode tracking alone would leave a custom
            // sequence pending across the round trip.
            app.keybindings.reset_sequences();
            app.dismiss_sticky_status_message();
            let eager = mouse
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
            (press(app, at, eager), true)
        }
        MouseEventKind::Drag(MouseButton::Left) => (None, drag(app, at)),
        MouseEventKind::Up(MouseButton::Left) => release(app),
        _ => (None, false),
    }
}

/// The wheel works on what is under it. Over the panes it scrolls the text
/// or moves through the outline, wherever the focus is. Anything else in
/// front, help, a picker or the palette, takes it as its arrow keys, so
/// keybindings stay authoritative and a popup scrolls itself.
fn wheel(app: &mut App, at: Position, down: bool) {
    if app.table_open() {
        app.tools.inspector.first_click = None;
        if down {
            app.command_palette_next()
        } else {
            app.command_palette_prev()
        }
        return;
    }
    let scroll = if down {
        Action::ScrollDown
    } else {
        Action::ScrollUp
    };
    let pane = app.targets.pane_at(at);
    match (app.current_keybinding_mode(), pane) {
        (
            KeybindingMode::Normal | KeybindingMode::Search | KeybindingMode::DocSearch,
            Some(Focus::Outline),
        ) => app.outline_step(down),
        // In interactive mode too: the keys move from element to element
        // there, and the wheel is how the text is read past them.
        (
            KeybindingMode::Normal
            | KeybindingMode::Search
            | KeybindingMode::DocSearch
            | KeybindingMode::Interactive
            | KeybindingMode::InteractiveTable
            | KeybindingMode::TextSelection,
            Some(Focus::Content),
        ) => {
            for _ in 0..WHEEL_LINES {
                let _ = app.execute_action(scroll);
            }
        }
        // In search, Up and Down step through the matches, which is not
        // what a wheel is for; it scrolls the text there.
        (KeybindingMode::DocSearch, _) => {
            let _ = app.execute_action(scroll);
        }
        // The section must not change under a selected element.
        (KeybindingMode::Interactive | KeybindingMode::InteractiveTable, _) => {}
        _ => {
            let key = if down { KeyCode::Down } else { KeyCode::Up };
            if let Some(action) = app.get_action_for_key(key, KeyModifiers::NONE) {
                // A wheel's arrow key scrolls or moves, and never quits,
                // opens an editor or asks for a redraw.
                let _ = app.execute_action(action);
            }
        }
    }
}

/// The left button going down at `at`.
fn press(app: &mut App, at: Position, eager: bool) -> Option<Action> {
    // A button released outside the window is never reported as released.
    app.drag = None;
    app.text_press = None;
    app.text_dragging = false;
    // The image viewer covers everything, and a click anywhere closes it.
    if app.is_image_modal_open() {
        return app.get_action_for_key(KeyCode::Esc, KeyModifiers::NONE);
    }
    let hit = app.targets.at(at);
    // Footer actions such as Copy need the selection they act on. Elsewhere
    // dismiss it before dispatch so a new drag starts at this press.
    if app.text_selection.is_some() && !matches!(hit, Some((_, Target::Hint(_)))) {
        app.cancel_text_selection();
    }
    if app.current_keybinding_mode() == KeybindingMode::CellEdit {
        // Keep the editor stable on clicks inside its table. A click outside
        // cancels the draft and is consumed before it can act on the document.
        match hit {
            Some((_, Target::Hint(action))) => return Some(action),
            Some((_, Target::Popup | Target::Cell(..) | Target::Sort(_))) => return None,
            Some((pane, Target::Text)) => {
                let row = app.content_scroll + usize::from(at.y - pane.y);
                let col = usize::from(at.x - pane.x);
                if let Some(cell) = app.content_view.hit(row, col)
                    && app
                        .interactive_state
                        .current_element()
                        .is_some_and(|e| e.id == cell.id)
                {
                    return None;
                }
            }
            _ => {}
        }
        app.finish_cell_edit(false);
        if app.mode == AppMode::CommandPalette {
            app.close_command_palette();
        }
        app.release_widget_focus();
        return None;
    }
    let Some((area, target)) = hit else {
        app.release_widget_focus();
        return None;
    };
    // Opening the explorer can move the cell under the pointer. A quick
    // second click at the original position still edits that source cell.
    if app.table_open() {
        if let Some((point, when)) = app.tools.inspector.first_click.take()
            && point == at
            && when.elapsed() <= std::time::Duration::from_millis(500)
        {
            return Some(Action::ConfirmAction);
        }
        if target == Target::Backdrop {
            app.close_command_palette();
            return None;
        }
        if matches!(target, Target::Cell(..) | Target::Sort(_)) {
            app.tools.inspector.filtering = false;
        }
    }
    if matches!(target, Target::Pane(Focus::Content) | Target::Crumb(_)) {
        app.release_widget_focus();
    }
    match target {
        Target::Hint(action) => return Some(action),
        Target::Key(key) => return app.get_action_for_key(key, KeyModifiers::NONE),
        Target::Backdrop => return app.get_action_for_key(KeyCode::Esc, KeyModifiers::NONE),
        Target::Popup => return None,
        Target::Crumb(i) => {
            if app.mode == AppMode::Normal {
                app.visit_heading(i);
            }
            return None;
        }
        Target::Sort(col) => {
            if app.tools.active == Tool::Inspect(Panel::Table) {
                app.tools.inspector.column = col;
                app.inspector_tab(Panel::Table);
            }
            return None;
        }
        Target::Cell(row, col) => {
            if app.tools.active != Tool::Inspect(Panel::Table) {
                return None;
            }
            app.tools.message = None;
            let same = app.tools.inspector.column == col && app.command_palette.selected == row;
            app.tools.inspector.column = col;
            app.command_palette.selected = row;
            return (same || eager).then_some(Action::ConfirmAction);
        }
        Target::TableFilter(id) => {
            app.open_inline_table(id);
            if app.table_open() {
                app.tools.inspector.filtering = true;
            }
            return None;
        }
        Target::CodeBody => return None,
        Target::Row(index)
            if app.tools.active == Tool::Inspect(Panel::Code)
                && app.mode == AppMode::CommandPalette =>
        {
            if let Some(body) = app.targets.area(Target::CodeBody) {
                app.code_press(index, body, at, eager);
            }
            return None;
        }
        Target::Row(index) => return app.click_row(index, eager),
        // The border only moves; it changes nothing the keys are acting on.
        Target::Divider => {
            app.drag = Some((target, area));
            return None;
        }
        Target::Filename
        | Target::Heading(_)
        | Target::Fold(_)
        | Target::Text
        | Target::Pane(_)
        | Target::Scrollbar(_) => {}
    }

    // The panes take clicks while the keys go to them, or to an element in
    // the text.
    match app.current_keybinding_mode() {
        KeybindingMode::Normal | KeybindingMode::Search | KeybindingMode::DocSearch => {}
        KeybindingMode::Interactive | KeybindingMode::InteractiveTable => {
            // A new section has different elements. Drop the restored
            // widget focus before a heading click changes the section.
            let in_text = matches!(
                target,
                Target::Text | Target::Pane(Focus::Content) | Target::Scrollbar(Focus::Content)
            );
            if !in_text && app.mode == AppMode::Focused {
                app.exit_interactive_mode();
            }
        }
        _ => return None,
    }
    match target {
        Target::Filename => Some(Action::OpenFilePicker),
        Target::Heading(index) => app.click_heading(index, eager),
        Target::Fold(index) => {
            app.click_fold(index);
            None
        }
        Target::Text => {
            if !eager {
                let mode = app.current_keybinding_mode();
                let can_select = matches!(
                    mode,
                    KeybindingMode::Normal
                        | KeybindingMode::Interactive
                        | KeybindingMode::InteractiveTable
                );
                let origin = app.selection_origin_now();
                app.text_press = Some(TextPress {
                    at,
                    area,
                    origin,
                    can_select,
                });
                return None;
            }
            app.click_text(area, at, true)
        }
        Target::Scrollbar(pane) => {
            app.drag = Some((target, area));
            app.drag_scrollbar(pane, area, at.y);
            None
        }
        Target::Pane(pane) => {
            if app.mode != AppMode::Focused {
                app.focus = pane;
            }
            None
        }
        _ => None,
    }
}

/// The pointer moving with the left button held. Returns whether anything
/// was being dragged.
fn drag(app: &mut App, at: Position) -> bool {
    if app.code_drag(at) {
        return true;
    }
    if let Some(press) = app.text_press
        && press.can_select
    {
        if !app.text_dragging {
            if press.at == at {
                return false;
            }
            app.begin_mouse_text_selection(press.origin, press.area, press.at);
        }
        let changed = app.drag_mouse_text_selection(press.area, at);
        if let Some(stored) = &mut app.text_press {
            stored.at = at;
        }
        return changed;
    }
    match app.drag {
        Some((Target::Scrollbar(pane), area)) => app.drag_scrollbar(pane, area, at.y),
        Some((Target::Divider, _)) => app.drag_divider(at.x),
        _ => return false,
    }
    true
}

/// The left button coming up. Returns the click it resolved to, if any, and
/// whether the screen changed.
fn release(app: &mut App) -> (Option<Action>, bool) {
    if let Some(copy) = app.code_release() {
        return (copy.then_some(Action::ConfirmAction), true);
    }
    if app.text_dragging {
        app.copy_text_selection();
        app.finish_text_selection();
        return (None, true);
    }
    if let Some(press) = app.text_press.take() {
        let action = app.click_text(press.area, press.at, false);
        return (action, true);
    }
    match app.drag.take() {
        Some((Target::Divider, _)) => {
            app.set_status_message(&format!("Width: {}% | :sw to save", app.outline_width));
            (None, true)
        }
        Some(_) => (None, true),
        None => (None, false),
    }
}

impl App {
    /// Note the element the pointer is over, which the status bar names
    /// while it is there: a link shows where it goes before it is clicked.
    /// Returns whether it changed.
    fn hover_at(&mut self, at: Position) -> bool {
        let reading = matches!(
            self.current_keybinding_mode(),
            KeybindingMode::Normal | KeybindingMode::Interactive | KeybindingMode::InteractiveTable
        );
        let mut cell = None;
        let over = match self.targets.at(at) {
            Some((_, Target::Cell(row, col))) if self.table_open() => {
                cell = Some((row, col));
                None
            }
            Some((_, Target::Sort(col))) if self.table_open() => {
                cell = Some((usize::MAX, col));
                None
            }
            Some((area, Target::Text)) if reading => {
                let row = self.content_scroll + usize::from(at.y.saturating_sub(area.y));
                let column = usize::from(at.x.saturating_sub(area.x));
                self.content_view.hit(row, column).map(|hit| {
                    cell = hit.cell;
                    hit.id
                })
            }
            _ => None,
        };
        let moved = std::mem::replace(&mut self.hover_cell, cell) != cell;
        std::mem::replace(&mut self.hover, over) != over || moved
    }

    /// The element the pointer is over, if any.
    pub(crate) fn hovered_element(&self) -> Option<&crate::tui::interactive::InteractiveElement> {
        let id = self.hover?;
        self.interactive_state
            .elements
            .iter()
            .find(|element| element.id == id)
    }

    /// The pointer is no longer known to be over anything: a key moved what
    /// is on screen.
    pub(crate) fn forget_hover(&mut self) {
        self.hover = None;
        self.hover_cell = None;
        self.tools.inspector.first_click = None;
    }

    /// A click on row `index` of the outline: select that heading, or do
    /// what Enter does when it is already selected.
    fn click_heading(&mut self, index: usize, eager: bool) -> Option<Action> {
        if index >= self.outline_items.len() {
            return None;
        }
        self.focus = Focus::Outline;
        let selected = self.outline_state.selected() == Some(index);
        self.select_outline_index(index);
        (selected || eager).then_some(Action::ToggleExpand)
    }

    /// A click on the fold arrow of row `index` of the outline.
    fn click_fold(&mut self, index: usize) {
        if index >= self.outline_items.len() {
            return;
        }
        self.focus = Focus::Outline;
        self.select_outline_index(index);
        self.toggle_expand();
    }

    /// A click on row `index` of the list in the popup in front: select
    /// it, or do what Enter does when it is already selected.
    fn click_row(&mut self, index: usize, eager: bool) -> Option<Action> {
        if self.overlay == Some(Overlay::ThemePicker) {
            let selected = self.theme_picker_selected == index;
            self.step_theme_picker(index as isize - self.theme_picker_selected as isize);
            return (selected || eager).then_some(Action::ApplyTheme);
        }
        let (selected, enter) = match self.mode {
            AppMode::LinkFollow => (&mut self.link_picker.selected, Action::FollowLink),
            AppMode::FilePicker => (&mut self.file_picker.selected, Action::FollowLink),
            AppMode::CommandPalette => {
                let was = self.command_palette.selected == index;
                self.command_palette.selected = index;
                return (was || eager).then_some(Action::ConfirmAction);
            }
            _ => return None,
        };
        let was = *selected == Some(index);
        *selected = Some(index);
        (was || eager).then_some(enter)
    }

    fn release_widget_focus(&mut self) {
        if matches!(
            self.current_keybinding_mode(),
            KeybindingMode::Interactive | KeybindingMode::InteractiveTable
        ) {
            self.exit_interactive_mode();
        }
    }

    /// A click in the content pane's text, drawn in `area`.
    fn click_text(&mut self, area: Rect, at: Position, eager: bool) -> Option<Action> {
        let row = self.content_scroll + usize::from(at.y.saturating_sub(area.y));
        let column = usize::from(at.x.saturating_sub(area.x));
        let mode = self.current_keybinding_mode();
        let reading = mode == KeybindingMode::Normal;
        let interacting = matches!(
            mode,
            KeybindingMode::Interactive | KeybindingMode::InteractiveTable
        );
        if !interacting {
            self.focus = Focus::Content;
        }
        if !(reading || interacting) {
            return None;
        }

        // A click where the last one selected something is a click on that,
        // while it is still selected and the view has not moved.
        let again = self.selecting.filter(|last| {
            last.area == area
                && last.scroll == self.content_scroll
                && last.at.y == at.y
                && last.at.x.abs_diff(at.x) <= 1
                && interacting
                && self
                    .interactive_state
                    .current_element()
                    .is_some_and(|element| element.id == last.hit.id)
        });
        let hit = match again {
            Some(last) => last.hit,
            None => {
                let Some(hit) = self.content_view.hit(row, column) else {
                    self.release_widget_focus();
                    return None;
                };
                hit
            }
        };
        let position = |app: &Self| {
            app.interactive_state
                .elements
                .iter()
                .position(|element| element.id == hit.id)
        };

        if hit.press == Press::Activate {
            // A control acts whatever is selected, and outside interactive
            // mode leaves nothing selected behind it.
            if reading {
                // The elements were indexed when the section was first
                // shown, and this one is acted on by its place among them.
                self.reindex_interactive_elements();
            }
            let index = position(self)?;
            self.interactive_state.current_index = Some(index);
            if interacting {
                return Some(Action::InteractiveActivate);
            }
            if let Err(error) = self.activate_interactive_element() {
                self.status_message = Some(format!("✗ Error: {error}"));
            }
            if self.mode == AppMode::Normal {
                self.interactive_state.exit();
            }
            self.update_content_metrics();
            return None;
        }

        if let Some((row, col)) = hit.cell {
            self.open_inline_table(hit.id);
            if !self.table_open() {
                return None;
            }
            self.tools.inspector.column = col;
            if row == 0 {
                self.inspector_tab(Panel::Table);
            } else {
                self.command_palette.selected = row - 1;
                self.tools.inspector.first_click = Some((at, std::time::Instant::now()));
            }
            return None;
        }
        if interacting
            && self
                .interactive_state
                .current_element()
                .is_some_and(|element| element.id == hit.id)
        {
            return Some(Action::InteractiveActivate);
        }

        let index = position(self)?;
        self.focus_widget(index, false);
        // Dispatch on release so dragging through code still selects text.
        if matches!(
            self.interactive_state.elements[index].element_type,
            ElementType::CodeBlock { .. } | ElementType::Image { .. }
        ) {
            return Some(Action::InteractiveActivate);
        }
        self.selecting = Some(Selecting {
            at,
            area,
            scroll: self.content_scroll,
            hit,
        });
        // With a cell selected Enter would edit it, which is a second click.
        (eager && hit.cell.is_none()).then_some(Action::InteractiveActivate)
    }

    /// Scroll `pane` to where row `y` is on its scrollbar, drawn in `area`.
    fn drag_scrollbar(&mut self, pane: Focus, area: Rect, y: u16) {
        let last = usize::from(area.height.saturating_sub(1)).max(1);
        let offset = usize::from(y.saturating_sub(area.y)).min(last);
        // The nearest of `steps + 1` positions along the bar.
        let along = |steps: usize| (offset * steps + last / 2) / last;
        match pane {
            Focus::Content => {
                self.content_scroll = along(self.max_content_scroll());
            }
            Focus::Outline => {
                if let Some(end) = self.outline_items.len().checked_sub(1) {
                    self.select_outline_index(along(end));
                }
            }
        }
    }

    /// Move the border between the panes to column `x`.
    fn drag_divider(&mut self, x: u16) {
        use crate::tui::ui::{MIN_CONTENT_WIDTH, MIN_OUTLINE_WIDTH};

        let (Some(outline), Some(content)) = (
            self.targets.area(Target::Pane(Focus::Outline)),
            self.targets.area(Target::Pane(Focus::Content)),
        ) else {
            return;
        };
        let total = outline.width + content.width;
        let Some(widest) = total.checked_sub(MIN_CONTENT_WIDTH) else {
            return;
        };
        if widest < MIN_OUTLINE_WIDTH {
            return;
        }
        let columns = x.saturating_sub(outline.x).clamp(MIN_OUTLINE_WIDTH, widest);
        let percent = (u32::from(columns) * 100 + u32::from(total) / 2) / u32::from(total);
        self.outline_width = (percent as u16).clamp(1, 99);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::terminal_compat::ColorMode;
    use crate::tui::ui;

    fn event(kind: MouseEventKind, column: u16, row: u16) -> MouseEvent {
        MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        }
    }

    fn app_with(md: &str) -> App {
        App::new(
            crate::parser::parse_markdown(md),
            "t.md".into(),
            std::path::PathBuf::from("t.md"),
            crate::Config::default(),
            ColorMode::Rgb,
            false,
        )
    }

    /// Draw a frame and return its rows as text.
    fn draw(app: &mut App) -> Vec<String> {
        let mut terminal =
            ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();
        terminal.draw(|frame| ui::render(frame, app)).unwrap();
        let buffer = terminal.backend().buffer();
        (0..buffer.area.height)
            .map(|y| {
                (0..buffer.area.width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect()
            })
            .collect()
    }

    /// Where `text` is on screen, as the cell of its first character.
    fn find(screen: &[String], text: &str) -> (u16, u16) {
        use unicode_width::UnicodeWidthStr;
        for (y, row) in screen.iter().enumerate() {
            if let Some(at) = row.find(text) {
                return (row[..at].width() as u16, y as u16);
            }
        }
        panic!("{text:?} is not on screen:\n{}", screen.join("\n"));
    }

    /// Click on `text`, and run the action the click amounts to.
    fn click(app: &mut App, text: &str) {
        click_past(app, text, 0);
    }

    /// Click `columns` to the right of where `text` starts.
    fn click_past(app: &mut App, text: &str, columns: u16) {
        let screen = draw(app);
        let (x, y) = find(&screen, text);
        click_at(app, x + columns, y);
    }

    /// Click a cell of the screen as it is now drawn.
    fn click_at(app: &mut App, x: u16, y: u16) {
        draw(app);
        let (action, _) = handle_mouse(app, event(MouseEventKind::Down(MouseButton::Left), x, y));
        if let Some(action) = action {
            let _ = app.execute_action(action);
        }
        let (action, _) = handle_mouse(app, event(MouseEventKind::Up(MouseButton::Left), x, y));
        if let Some(action) = action {
            let _ = app.execute_action(action);
        }
    }

    /// Press on one cell, drag to another, and release.
    fn drag_at(app: &mut App, from: (u16, u16), to: (u16, u16)) {
        draw(app);
        let (action, _) = handle_mouse(
            app,
            event(MouseEventKind::Down(MouseButton::Left), from.0, from.1),
        );
        if let Some(action) = action {
            let _ = app.execute_action(action);
        }
        handle_mouse(
            app,
            event(MouseEventKind::Drag(MouseButton::Left), to.0, to.1),
        );
        let (action, _) = handle_mouse(
            app,
            event(MouseEventKind::Up(MouseButton::Left), to.0, to.1),
        );
        if let Some(action) = action {
            let _ = app.execute_action(action);
        }
    }

    /// The wheel was mapped to Normal mode's Next whatever was open, so it
    /// moved the content behind the help screen instead of scrolling help.
    #[test]
    fn the_wheel_scrolls_whatever_is_in_front() {
        let md: String = (0..40).map(|i| format!("# H{i}\n\nbody\n\n")).collect();
        let mut app = app_with(&md);

        let selected = app.outline_state.selected();
        app.toggle_help();
        handle_mouse(&mut app, event(MouseEventKind::ScrollDown, 0, 0));
        assert_eq!(app.help_scroll, 1, "help scrolls");
        assert_eq!(
            app.outline_state.selected(),
            selected,
            "the outline stays put"
        );

        app.toggle_help();
        handle_mouse(&mut app, event(MouseEventKind::ScrollDown, 0, 0));
        assert_ne!(
            app.outline_state.selected(),
            selected,
            "without help it moves"
        );
    }

    /// The wheel went to the focused pane wherever the pointer was, so over
    /// the text it stepped through headings, and clicks did nothing. It now
    /// works on the pane under the pointer, and a click selects or focuses.
    #[test]
    fn the_mouse_works_on_the_pane_under_it() {
        let body: String = (0..80).map(|i| format!("line {i}\n\n")).collect();
        let md = format!("# A\n\n{body}# B\n\n# C\n");
        let mut app = app_with(&md);
        draw(&mut app);
        let content = app.targets.area(Target::Pane(Focus::Content)).unwrap();
        let selected = app.outline_state.selected();

        // The wheel over the text scrolls it, and leaves the outline alone.
        handle_mouse(
            &mut app,
            event(MouseEventKind::ScrollDown, content.x + 5, content.y + 5),
        );
        assert_eq!(app.content_scroll, 3);
        assert_eq!(app.outline_state.selected(), selected);

        // A click on a heading selects it.
        click(&mut app, "C");
        assert_eq!(app.selected_heading_text(), Some("C"));

        // A click on the text focuses it.
        click_at(&mut app, content.x + 5, content.y + 5);
        assert_eq!(app.focus, Focus::Content);
    }

    /// A click selects a heading and a second one is Enter, which folds it.
    #[test]
    fn clicking_a_unicode_breadcrumb_reveals_its_ancestor() {
        let mut app = app_with("# Root 中\n\n## Branch\n\n### Leaf\n");
        app.visit_heading(2);
        click(&mut app, "Branch › Leaf");
        assert_eq!(app.reading_heading(), Some(1));
    }

    /// The arrow is a control, and folds at the first click.
    #[test]
    fn a_second_click_on_a_heading_folds_it_and_the_arrow_folds_at_once() {
        let mut app = app_with("# A\n\n## A1\n\n# B\n\n## B1\n");
        let rows = |app: &mut App| -> Vec<String> {
            let screen = draw(app);
            screen
                .iter()
                .filter_map(|row| {
                    let row = row.split('│').nth(1)?.trim().to_string();
                    (!row.is_empty()).then_some(row)
                })
                .collect()
        };
        assert!(rows(&mut app).iter().any(|row| row.contains("B1")));

        click_past(&mut app, "▼ # B", 4);
        assert_eq!(app.selected_heading_text(), Some("B"));
        assert!(rows(&mut app).iter().any(|row| row.contains("B1")));
        click_past(&mut app, "▼ # B", 4);
        assert!(
            !rows(&mut app).iter().any(|row| row.contains("B1")),
            "the second click folds B"
        );

        // A is not selected, and its arrow folds it all the same.
        click(&mut app, "▼ # A");
        assert_eq!(app.selected_heading_text(), Some("A"));
        assert!(!rows(&mut app).iter().any(|row| row.contains("A1")));
    }

    /// A click on a link selects it, as `i` and the arrow keys would, and
    /// shows where it goes. Only a second click follows it.
    #[test]
    fn a_click_selects_a_link_and_a_second_one_follows_it() {
        let mut app = app_with(
            "# A\n\nSee the target and then [the target](#b) or [other](#c).\n\n# B\n\n# C\n",
        );
        // The plain words before the link are not the link.
        click(&mut app, "See the target");
        assert_eq!(app.mode, AppMode::Normal);

        click(&mut app, "the target or");
        assert_eq!(app.mode, AppMode::Focused);
        assert_eq!(app.selected_heading_text(), Some("A"));
        assert!(
            app.interactive_state
                .get_status_hint()
                .contains("the target")
        );

        click(&mut app, "other");
        assert!(app.interactive_state.get_status_hint().contains("other"));
        assert_eq!(
            app.selected_heading_text(),
            Some("A"),
            "selected, not followed"
        );

        click(&mut app, "other");
        assert_eq!(app.selected_heading_text(), Some("C"));
        assert_eq!(app.mode, AppMode::Normal);
    }

    /// Selecting a link draws a pointer before it, which moves its text
    /// along the row. A second click on the same cell still follows it.
    #[test]
    fn a_second_click_on_the_same_cell_follows_though_the_text_moved() {
        let mut app = app_with("# A\n\nGo to [b](#b) now.\n\n# B\n");
        let screen = draw(&mut app);
        let (x, y) = find(&screen, "b now");
        click_at(&mut app, x, y);
        assert_eq!(app.mode, AppMode::Focused);
        let screen = draw(&mut app);
        assert_ne!(find(&screen, "b now"), (x, y), "the link has moved");
        click_at(&mut app, x, y);
        assert_eq!(app.selected_heading_text(), Some("B"));
    }

    /// A drag selects the text under it. It is not a click, so it neither
    /// enters interactive mode nor copies an element on the way.
    #[test]
    fn dragging_text_selects_it_without_a_click_action() {
        let mut app = app_with("# A\n\nalpha beta gamma\n");
        let screen = draw(&mut app);
        let start = find(&screen, "alpha");
        let end = find(&screen, "gamma");
        drag_at(&mut app, start, (end.0 + 4, end.1));

        assert_eq!(app.mode, AppMode::Normal);
        assert_eq!(app.selected_text().as_deref(), Some("alpha beta gamma"));
        assert!(app.interactive_state.current_element().is_none());
    }

    #[test]
    fn a_click_clears_dragged_and_keyboard_selections() {
        let mut app = app_with("# A\n\nalpha beta gamma\n");
        let start = find(&draw(&mut app), "alpha");
        drag_at(&mut app, start, (start.0 + 4, start.1));
        assert_eq!(app.selected_text().as_deref(), Some("alpha"));
        click_at(&mut app, start.0, start.1);
        assert!(app.text_selection.is_none());

        app.execute_action(Action::StartTextSelection);
        assert_eq!(app.mode, AppMode::TextSelection);
        click(&mut app, "gamma");
        assert!(app.text_selection.is_none());
        assert_eq!(app.mode, AppMode::Normal);

        drag_at(&mut app, start, (start.0 + 4, start.1));
        drag_at(&mut app, (start.0 + 6, start.1), (start.0 + 9, start.1));
        assert_eq!(app.selected_text().as_deref(), Some("beta"));
    }

    /// The pointer is clamped to the content's text area: the outline is not
    /// part of the selection, and going below the pane scrolls it.
    #[test]
    fn dragging_past_the_content_edges_clamps_and_scrolls() {
        let body: String = (0..100).map(|i| format!("line {i}\n\n")).collect();
        let mut app = app_with(&format!("# A\n\n{body}"));
        let screen = draw(&mut app);
        let start = find(&screen, "line 0");
        let text = app.targets.area(Target::Text).unwrap();

        handle_mouse(
            &mut app,
            event(MouseEventKind::Down(MouseButton::Left), start.0, start.1),
        );
        // Left into the outline: the selection stops at the text's first cell.
        handle_mouse(
            &mut app,
            event(MouseEventKind::Drag(MouseButton::Left), 0, start.1),
        );
        assert_eq!(
            app.text_selection.map(|selection| selection.cursor.column),
            Some(0)
        );

        // Below the text: the document scrolls under the held pointer.
        for _ in 0..5 {
            handle_mouse(
                &mut app,
                event(
                    MouseEventKind::Drag(MouseButton::Left),
                    0,
                    text.bottom() + 4,
                ),
            );
        }
        assert!(app.content_scroll > 0, "the content auto-scrolled");
        let (action, _) = handle_mouse(
            &mut app,
            event(MouseEventKind::Up(MouseButton::Left), 0, text.bottom() + 4),
        );
        if let Some(action) = action {
            let _ = app.execute_action(action);
        }
        assert!(app.text_selection.is_some());
        assert_eq!(app.mode, AppMode::Normal);
    }

    /// A drag selects only the chosen text. A click opens the inspector.
    #[test]
    fn dragging_code_selects_text_and_a_click_opens_the_inspector() {
        let md = "# A\n\n```rust\nfn main() {\n    println!(\"hi\");\n}\n```\n";
        let mut app = app_with(md);
        let screen = draw(&mut app);
        let start = find(&screen, "fn main");
        let end = find(&screen, "println");

        handle_mouse(
            &mut app,
            event(MouseEventKind::Down(MouseButton::Left), start.0, start.1),
        );
        handle_mouse(
            &mut app,
            event(MouseEventKind::Drag(MouseButton::Left), end.0 + 14, end.1),
        );
        assert_eq!(app.mode, AppMode::TextSelection);
        assert!(
            !app.status_message
                .as_deref()
                .is_some_and(|message| message.contains("Code copied")),
            "the drag has not activated the block"
        );
        let (action, _) = handle_mouse(
            &mut app,
            event(MouseEventKind::Up(MouseButton::Left), end.0 + 14, end.1),
        );
        if let Some(action) = action {
            let _ = app.execute_action(action);
        }
        let selected = app.selected_text().unwrap_or_default();
        assert!(selected.contains("fn main()"));
        assert!(selected.contains("println!"));
        assert!(!selected.contains("```"));

        let mut app = app_with(md);
        let screen = draw(&mut app);
        let (x, y) = find(&screen, "fn main");
        click_at(&mut app, x, y);
        assert_eq!(app.tools.active, Tool::Inspect(Panel::Code));
        assert!(app.tools.inspector.code.concat().contains("fn main"));
    }

    #[test]
    fn inspector_drags_select_source_text_and_whole_lines() {
        use MouseEventKind::*;
        let mut app =
            app_with("# Examples\n\n```text\nalpha beta gamma\n\n\t中 e\u{301}\nlast line\n```");
        click(&mut app, "alpha");
        let selected = |app: &App| {
            app.tools
                .inspector
                .code_selection(app.command_palette.filtered[app.command_palette.selected])
                .unwrap()
        };
        let screen = draw(&mut app);
        let body = app.targets.area(Target::CodeBody).unwrap();
        let x = body.x + 7;
        let y = body.y;
        assert!(screen[y as usize].contains("alpha beta"));
        assert!(
            handle_mouse(&mut app, event(Down(MouseButton::Left), x + 6, y))
                .0
                .is_none()
        );
        handle_mouse(&mut app, event(Drag(MouseButton::Left), x + 9, y));
        assert_eq!(selected(&app), "beta");
        assert_eq!(
            handle_mouse(&mut app, event(Up(MouseButton::Left), x + 9, y)).0,
            Some(Action::ConfirmAction)
        );
        // Drag backwards across a combining mark, a double-width glyph,
        // a literal tab and a blank source line.
        handle_mouse(&mut app, event(Down(MouseButton::Left), x + 7, y + 2));
        handle_mouse(&mut app, event(Drag(MouseButton::Left), x + 11, y));
        assert_eq!(selected(&app), "gamma\n\n\t中 e\u{301}");
        handle_mouse(&mut app, event(Up(MouseButton::Left), x + 11, y));
        handle_mouse(&mut app, event(Down(MouseButton::Left), x + 5, y + 2));
        handle_mouse(&mut app, event(Drag(MouseButton::Left), x + 4, y + 2));
        assert_eq!(selected(&app), "中");
        handle_mouse(&mut app, event(Up(MouseButton::Left), x + 4, y + 2));
        handle_mouse(&mut app, event(Down(MouseButton::Left), body.x, y));
        handle_mouse(&mut app, event(Drag(MouseButton::Left), x + 2, y + 2));
        assert_eq!(selected(&app), "alpha beta gamma\n\n\t中 e\u{301}\n");
        handle_mouse(&mut app, event(Up(MouseButton::Left), x + 2, y + 2));
        // A click on the end of a line selection must not copy it again.
        assert!(app.tools.inspector.mark.is_some());
        handle_mouse(&mut app, event(Down(MouseButton::Left), x, y + 2));
        assert!(
            handle_mouse(&mut app, event(Up(MouseButton::Left), x, y + 2))
                .0
                .is_none()
        );
        assert!(app.tools.inspector.mark.is_none());
        app.apply_text_input_paste("last");
        assert_eq!(selected(&app), "last line");
    }

    #[test]
    fn inspector_shift_keys_and_panning_use_source_columns() {
        let mut app = app_with("# Examples\n\n```text\n0123456789abcdefghi\nsecond\nthird\n```");
        click(&mut app, "012345");
        app.inspector_key(KeyCode::Right, KeyModifiers::NONE);
        draw(&mut app);
        let body = app.targets.area(Target::CodeBody).unwrap();
        let x = body.x + 7;
        handle_mouse(
            &mut app,
            event(MouseEventKind::Down(MouseButton::Left), x, body.y),
        );
        handle_mouse(
            &mut app,
            event(MouseEventKind::Drag(MouseButton::Left), x + 2, body.y),
        );
        handle_mouse(
            &mut app,
            event(MouseEventKind::Up(MouseButton::Left), x + 2, body.y),
        );
        assert_eq!(app.tools.inspector.code_selection(0).unwrap(), "cde");
        app.inspector_key(KeyCode::Right, KeyModifiers::SHIFT);
        assert_eq!(app.tools.inspector.code_selection(0).unwrap(), "cdef");
        app.command_palette_autocomplete();
        app.inspector_key(KeyCode::Down, KeyModifiers::SHIFT);
        assert_eq!(
            app.tools.inspector.code_selection(1).unwrap(),
            "0123456789abcdefghi\nsecond\n"
        );
    }

    #[test]
    fn dragging_the_code_gutter_scrolls_without_recentering_the_anchor() {
        use MouseEventKind::*;
        let lines: String = (0..70).map(|n| format!("line-{n:02}\n")).collect();
        let mut app = app_with(&format!("# Example\n\n```txt\n{lines}```"));
        click(&mut app, "line-00");
        draw(&mut app);
        let body = app.targets.area(Target::CodeBody).unwrap();
        let start = body.y + body.height - 3;
        handle_mouse(&mut app, event(Down(MouseButton::Left), body.x, start));
        let anchored = app.command_palette.selected;
        assert_eq!(
            find(&draw(&mut app), &format!("line-{anchored:02}")).1,
            start
        );
        for _ in 0..4 {
            handle_mouse(
                &mut app,
                event(Drag(MouseButton::Left), body.x, body.bottom()),
            );
            draw(&mut app);
        }
        let end = app.command_palette.selected;
        assert_eq!(end, anchored + 6);
        let expected: String = (anchored..=end).map(|i| format!("line-{i:02}\n")).collect();
        assert_eq!(app.tools.inspector.code_selection(end).unwrap(), expected);
        assert_eq!(
            handle_mouse(
                &mut app,
                event(Up(MouseButton::Left), body.x, body.bottom())
            )
            .0,
            Some(Action::ConfirmAction)
        );
    }

    fn press_widget_key(app: &mut App, key: KeyCode) {
        let modifiers = if key == KeyCode::BackTab {
            KeyModifiers::SHIFT
        } else {
            KeyModifiers::NONE
        };
        let action = app.get_action_for_key(key, modifiers).unwrap();
        app.execute_action(action);
    }

    #[test]
    fn tab_traverses_widgets_and_leaves_the_cell_grid() {
        use KeyCode::*;
        let mut app = app_with(
            "# Guide\n\n[Intro](#guide)\n\n| Name |\n|---|\n| Alice |\n\n```rust\nlet a = 1;\n```\n",
        );
        let screen = draw(&mut app);
        let (x, y) = find(&screen, "Intro");
        handle_mouse(&mut app, event(MouseEventKind::Moved, x, y));
        assert!(draw(&mut app)[y as usize].contains('▏'));
        press_widget_key(&mut app, Tab);
        assert!(draw(&mut app)[y as usize].contains('┃'));
        assert_eq!(app.interactive_state.current_index, Some(0));
        press_widget_key(&mut app, Tab);
        press_widget_key(&mut app, Enter);
        assert!(app.table_open());
        press_widget_key(&mut app, Tab);
        assert!(!app.table_open());
        assert_eq!(app.interactive_state.current_index, Some(2));
        assert!(draw(&mut app).join("\n").contains(" CODE "));
        press_widget_key(&mut app, BackTab);
        assert_eq!(app.interactive_state.current_index, Some(1));
        press_widget_key(&mut app, Enter);
        press_widget_key(&mut app, Esc);
        assert_eq!(app.mode, AppMode::Normal);
        assert!(app.interactive_state.current_index.is_none());
        press_widget_key(&mut app, BackTab);
        assert_eq!(app.interactive_state.current_index, Some(2));
        press_widget_key(&mut app, Tab);
        assert_eq!(app.interactive_state.current_index, Some(0));
        press_widget_key(&mut app, F(6));
        assert_eq!(app.mode, AppMode::Normal);
        assert_eq!(app.focus, Focus::Outline);
        press_widget_key(&mut app, F(6));
        assert_eq!(app.focus, Focus::Content);
    }

    #[test]
    fn focus_on_plain_text_keeps_reading_keys_available() {
        let mut app = app_with("# Guide\n\nPlain text.");
        draw(&mut app);
        press_widget_key(&mut app, KeyCode::Tab);
        assert_eq!(app.mode, AppMode::Normal);
        assert!(app.interactive_state.current_index.is_none());
    }

    #[test]
    fn opening_a_widget_preserves_its_position_among_similar_blocks() {
        let mut app = app_with("# Guide\n\n```rust\nfirst()\n```\n\n```rust\nsecond()\n```\n");
        click(&mut app, "second()");
        assert_eq!(app.tools.inspector.block, 1);
        assert!(app.tools.inspector.code.concat().contains("second()"));

        let mut app = app_with("# Guide\n\n![One](one.png)\n\n![Two](two.png)\n");
        draw(&mut app);
        press_widget_key(&mut app, KeyCode::Char('i'));
        press_widget_key(&mut app, KeyCode::Tab);
        press_widget_key(&mut app, KeyCode::Enter);
        assert_eq!(app.tools.active, Tool::Inspect(Panel::Gallery));
        assert_eq!(app.command_palette.selected, 1);
    }

    /// Ctrl with the click does both at once.
    #[test]
    fn ctrl_click_follows_a_link_at_once() {
        let mut app = app_with("# A\n\nGo to [the end](#b).\n\n# B\n");
        let screen = draw(&mut app);
        let (x, y) = find(&screen, "the end");
        let mut down = event(MouseEventKind::Down(MouseButton::Left), x, y);
        down.modifiers = KeyModifiers::CONTROL;
        let (action, _) = handle_mouse(&mut app, down);
        let _ = app.execute_action(action.expect("an action to run"));
        assert_eq!(app.selected_heading_text(), Some("B"));
    }

    /// A `<details>` summary is a control: one click opens it, whatever
    /// mode the app is in, and reading mode stays reading mode.
    #[test]
    fn a_click_on_a_details_summary_opens_it() {
        let mut app =
            app_with("# A\n\n<details>\n<summary>More</summary>\n\nhidden words\n\n</details>\n");
        assert!(!draw(&mut app).join("\n").contains("hidden words"));
        click(&mut app, "More");
        assert_eq!(app.mode, AppMode::Normal);
        assert!(draw(&mut app).join("\n").contains("hidden words"));
        click(&mut app, "More");
        assert!(!draw(&mut app).join("\n").contains("hidden words"));
    }

    #[test]
    fn expanded_details_tables_use_their_own_source_rows() {
        let table = "| Name | Score |\n|---|---|\n| Ada | 12 |\n| Bea | 4 |\n";
        let md = format!(
            "# Guide\n\n<details><summary>Closed</summary>\n\n{table}\n</details>\n\n<details>\n<summary><strong>Results</strong></summary>\n\nIntro\n\n{table}\nSecond\n\n{table}\n</details>\n\n{table}"
        );
        let mut app = app_with(&md);
        click(&mut app, "Results");
        let rows = draw(&mut app);
        assert_eq!(app.content_view.tables.len(), 3, "{rows:#?}");
        click(&mut app, "Ada");
        assert!(app.tools.inspector.inline);
        assert_eq!(app.tools.inspector.elements.len(), 3);
        app.inspector_key(KeyCode::PageDown, KeyModifiers::NONE);
        draw(&mut app);
        let header = app.targets.area(Target::Sort(1)).unwrap();
        click_at(&mut app, header.x + 1, header.y);
        assert_eq!(app.command_palette.filtered, [1, 0]);
        press_widget_key(&mut app, KeyCode::Char('/'));
        app.apply_text_input_paste("Bea");
        press_widget_key(&mut app, KeyCode::Enter);
        app.execute_action(Action::ConfirmAction);
        assert_eq!(app.mode, AppMode::CellEdit, "{:?}", app.tools.message);
        assert_eq!(app.cell_edit_value, "4");
        app.apply_text_input_edit(TextInputEdit::Clear);
        app.apply_text_input_paste("9");
        app.execute_action(Action::ConfirmAction);
        let changed = md.replace(
            &format!("Second\n\n{table}"),
            &format!("Second\n\n{}", table.replace("4", "9")),
        );
        assert_eq!(app.document.content, changed);
        assert_eq!(app.tools.inspector.block, 1);
        assert_eq!(app.tools.inspector.rows[1][1], "9");
        // The next visible table is outside both sections. Its ordinal
        // in the document stays zero even with two nested grids on screen.
        app.execute_action(Action::EnterSearchMode);
        app.apply_text_input_edit(TextInputEdit::Clear);
        app.execute_action(Action::ConfirmAction);
        app.inspector_key(KeyCode::PageDown, KeyModifiers::NONE);
        app.execute_action(Action::ConfirmAction);
        assert_eq!(app.cell_edit_value, "Ada");
        app.apply_text_input_edit(TextInputEdit::Clear);
        app.apply_text_input_paste("Kay");
        app.execute_action(Action::ConfirmAction);
        assert_eq!(
            app.document.content,
            changed.replace(
                &format!("</details>\n\n{table}"),
                &format!("</details>\n\n{}", table.replace("Ada", "Kay"))
            )
        );
        app.close_command_palette();
        app.undo_last_edit().unwrap();
        click(&mut app, "Results");
        draw(&mut app);
        assert_eq!(app.content_view.tables.len(), 1);
        app.undo_last_edit().unwrap();
        assert_eq!(app.document.content, md);
    }

    #[test]
    fn details_cells_can_be_clicked_edited_and_copied() {
        let md = "# Help\n\n<details>\n<summary>Navigation</summary>\n\n| Key | Action |\n|---|---|\n| j | Move down |\n\n</details>\n";
        let mut app = app_with(md);
        click(&mut app, "Navigation");
        click(&mut app, "Move down");
        assert_eq!(app.tools.inspector.column, 1);
        assert!(
            app.table_copy_text(Action::CopyTableMarkdown)
                .unwrap()
                .contains("Move down")
        );
        click(&mut app, "Move down");
        assert_eq!(app.mode, AppMode::CellEdit);
        app.apply_text_input_edit(TextInputEdit::Clear);
        app.apply_text_input_paste("Next");
        find(&draw(&mut app), "Next");
        app.execute_action(Action::ConfirmAction);
        assert_eq!(app.document.content, md.replace("Move down", "Next"));
        app.close_command_palette();
        app.open_command_palette();
        app.apply_text_input_paste("table");
        app.execute_selected_command();
        assert_eq!(app.tools.inspector.rows[0][1], "Next");
    }

    #[test]
    fn only_the_visible_filename_opens_the_file_picker() {
        let mut app = app_with("# Intro\n");
        app.filename = "手帳.md".into();
        draw(&mut app);
        let area = app.targets.area(Target::Filename).unwrap();
        assert_eq!(area.width, 7);
        click_at(&mut app, area.x - 1, area.y);
        click_at(&mut app, area.right(), area.y);
        click(&mut app, "treemd");
        click(&mut app, "1 heading");
        assert_eq!(app.mode, AppMode::Normal);
        click_at(&mut app, area.right() - 1, area.y);
        assert_eq!(app.mode, AppMode::FilePicker);

        app.execute_action(Action::ExitMode);
        app.filename = "長".repeat(100);
        let rows = draw(&mut app);
        let area = app.targets.area(Target::Filename).unwrap();
        assert!(rows[0].contains('…'));
        assert!(area.right() < 90);
        click_at(&mut app, 94, 0);
        assert_eq!(app.mode, AppMode::Normal);
        click_at(&mut app, area.x, 0);
        assert_eq!(app.mode, AppMode::FilePicker);
    }

    #[test]
    fn reading_tables_have_an_active_filter_and_stable_source_rows() {
        let mut app =
            app_with("# Teams\n\n| Team | City |\n|---|---|\n| Blue | 東京 |\n| Red | Oslo |\n");
        let before = draw(&mut app);
        let at = find(&before, "東");
        find(&before, " #");
        click(&mut app, "/ Filter");
        assert!(app.tools.inspector.filtering);
        assert_eq!(find(&draw(&mut app), "東"), at);
        assert!(app.apply_text_input_paste("Oslo"));
        press_widget_key(&mut app, KeyCode::Enter);
        assert_eq!(app.table_copy_text(Action::CopyTableCell).unwrap(), "Red");
    }

    #[test]
    fn both_layouts_share_the_sorted_filtered_cursor_and_copy_source() {
        use KeyCode::*;
        let mut app = app_with(
            "# Team\n\n| Name | Score |\n|---|---:|\n| Amy | 12 |\n| Bea | 4 |\n| Ann | 3 |\n",
        );
        let screen = draw(&mut app);
        assert!(!screen.join("\n").contains("Explore"));
        let (x, y) = find(&screen, "Score");
        handle_mouse(&mut app, event(MouseEventKind::Moved, x, y));
        assert_eq!(app.hover_cell, Some((0, 1)));
        click_at(&mut app, x, y);
        assert_eq!(app.command_palette.filtered, [2, 1, 0]);
        press_widget_key(&mut app, Char('/'));
        assert!(app.apply_text_input_paste("A"));
        press_widget_key(&mut app, Enter);
        assert_eq!(app.command_palette.filtered, [2, 1, 0]);
        press_widget_key(&mut app, Char('/'));
        app.apply_text_input_edit(TextInputEdit::Clear);
        app.apply_text_input_paste("n");
        press_widget_key(&mut app, Enter);
        assert_eq!(app.command_palette.filtered, [2]);
        for inline in [false, true] {
            press_widget_key(&mut app, Char('z'));
            assert_eq!(app.tools.inspector.inline, inline);
            assert_eq!(
                draw(&mut app).join("\n").contains("Table explorer"),
                !inline
            );
            assert_eq!(app.tools.inspector.sort, Some((1, false)));
            assert_eq!(app.command_palette.query, "n");
            assert_eq!(app.table_copy_text(Action::CopyTableCell).unwrap(), "3");
            assert_eq!(app.table_copy_text(Action::CopyTableRow).unwrap(), "Ann\t3");
            assert!(
                app.table_copy_text(Action::CopyTableMarkdown)
                    .unwrap()
                    .contains("| Amy | 12 |")
            );
        }
        press_widget_key(&mut app, Char('s'));
        assert_eq!(app.tools.inspector.sort, Some((1, true)));
        press_widget_key(&mut app, Enter);
        assert_eq!(app.cell_edit_value, "3");
        app.apply_text_input_paste("0");
        press_widget_key(&mut app, Enter);
        assert!(app.document.content.contains("| Ann | 30 |"));
        app.execute_action(Action::UndoEdit);
        assert_eq!(app.table_copy_text(Action::CopyTableCell).unwrap(), "3");
        press_widget_key(&mut app, Esc);
        assert_eq!(app.mode, AppMode::Normal);
    }

    #[test]
    fn header_edits_keep_the_sort_column_and_body_selection() {
        let mut app =
            app_with("# Team\n\n| Name | Role |\n|---|---|\n| Amy | Lead |\n| Bo | Writer |\n");
        click(&mut app, "Role");
        app.execute_action(Action::InteractiveNext);
        let edit = app
            .get_action_for_key(KeyCode::Char('H'), KeyModifiers::SHIFT)
            .unwrap();
        app.execute_action(edit);
        assert_eq!(app.cell_edit_value, "Role");
        app.apply_text_input_edit(TextInputEdit::Clear);
        app.apply_text_input_paste("Position");
        let screen = draw(&mut app);
        let header = app.targets.area(Target::Sort(1)).unwrap();
        assert!(screen[header.y as usize].contains("Position"));
        app.execute_action(Action::ConfirmAction);
        assert!(app.document.content.contains("| Name | Position |"));
        assert_eq!(app.tools.inspector.sort, Some((1, false)));
        assert_eq!(
            app.table_copy_text(Action::CopyTableCell).unwrap(),
            "Writer"
        );
    }

    #[test]
    fn rapid_click_at_original_coordinates_edits_the_source_cell() {
        let mut app =
            app_with("# Team\n\n| Name | Role |\n|---|---|\n| Amy | Lead |\n| Bo | Writer |\n");
        let (x, y) = find(&draw(&mut app), "Writer");
        click_at(&mut app, x, y);
        let moved = find(&draw(&mut app), "Writer");
        assert_eq!(moved, (x, y));
        click_at(&mut app, x, y);
        assert_eq!(app.mode, AppMode::CellEdit);
        assert_eq!(app.cell_edit_value, "Writer");
    }

    #[test]
    fn inline_table_pages_between_blocks_and_restores_scroll() {
        let mut md = String::from("# A\n\n| ID | Note |\n|---|---|\n");
        for i in 0..75 {
            md.push_str(&format!("| {i} | item-{i} |\n"));
        }
        md.push_str("\n| Name | Count |\n|---|---|\n| Zoe | 9007199254740993 |\n| Lee | 9007199254740992 |\n");
        let mut app = app_with(&md);
        click(&mut app, "item-0");
        app.command_palette.selected = 74;
        let rows = draw(&mut app);
        find(&rows, "Note");
        find(&rows, "item-74");
        app.inspector_key(KeyCode::PageDown, KeyModifiers::NONE);
        app.inspector_key(KeyCode::End, KeyModifiers::NONE);
        app.command_palette_autocomplete();
        assert_eq!(app.command_palette.filtered, [1, 0]);
        assert!(app.tools.inspector.inline);
        find(&draw(&mut app), "Zoe");
        assert!(app.content_scroll > 0);
        app.execute_action(Action::ExitMode);
        assert_eq!(app.mode, AppMode::Normal);
        assert_eq!(app.content_scroll, 0);
    }

    #[test]
    fn inline_table_keeps_context_and_clicks_follow_sorted_rows() {
        let mut app = app_with(
            "# A\n\nBefore the grid\n\n| Person | Points |\n|---|---:|\n| Mia | 100 |\n| Sam | 3 |\n| Kai | |\n\nAfter the grid\n",
        );
        let before = draw(&mut app);
        click(&mut app, "Mia");
        assert!(app.tools.inspector.inline);
        let active = draw(&mut app);
        for text in ["Before the grid", "After the grid"] {
            assert_eq!(find(&active, text), find(&before, text));
        }
        click(&mut app, "Points");
        assert_eq!(app.command_palette.filtered, [1, 0, 2]);
        assert_eq!(app.command_palette.selected, 1);
        click(&mut app, "Sam");
        assert_eq!(app.command_palette.selected, 0);
        assert_eq!(app.tools.inspector.column, 0);
        app.execute_action(Action::ConfirmAction);
        assert!(app.editing_explorer());
        click(&mut app, "Points");
        click(&mut app, "Mia");
        assert!(app.editing_explorer());
        assert_eq!(app.cell_edit_value, "Sam");
        assert_eq!(app.command_palette.filtered, [1, 0, 2]);
        app.execute_action(Action::CancelAction);
        click(&mut app, "Points");
        assert_eq!(app.command_palette.filtered, [0, 1, 2]);
        assert_eq!(app.command_palette.selected, 1);
        app.execute_action(Action::EnterSearchMode);
        app.apply_text_input_paste("nothing");
        find(&draw(&mut app), "No matches");
        app.close_command_palette();
        assert_eq!(app.mode, AppMode::Normal);
        click(&mut app, "Sam");
        let action = app
            .get_action_for_key(KeyCode::Char('f'), KeyModifiers::NONE)
            .unwrap();
        app.execute_action(action);
        assert_eq!(app.command_palette.selected, 1);
        app.execute_action(Action::ExitMode);
        assert_eq!(app.mode, AppMode::Normal);
        assert!(!app.table_open());
    }

    #[test]
    fn clicking_off_an_edit_cancels_only_the_draft() {
        for view in ["inline", "expanded", "palette"] {
            let mut app =
                app_with("# Guide\n\nSome prose\n\n| Name | Role |\n|---|---|\n| Ada | Writer |\n");
            click(&mut app, "Ada");
            app.execute_action(Action::InteractiveActivate);
            app.apply_text_input_paste(" Lovelace");
            app.execute_action(Action::ConfirmAction);
            let applied = app.document.content.clone();
            assert_eq!(app.pending_edits.len(), 1);
            match view {
                "expanded" => {
                    app.execute_action(Action::ExploreTable);
                }
                "palette" => {
                    app.close_command_palette();
                    app.open_command_palette();
                    app.apply_text_input_paste("table");
                    app.execute_selected_command();
                }
                _ => {}
            }
            app.execute_action(Action::InteractiveActivate);
            assert_eq!(app.mode, AppMode::CellEdit);
            app.apply_text_input_paste(" draft");
            if app.editing_explorer() {
                // The same text can also appear behind the popup.
                draw(&mut app);
                let other = app.targets.area(Target::Cell(0, 1)).unwrap();
                click_at(&mut app, other.x, other.y);
            } else {
                click(&mut app, "Writer");
            }
            assert_eq!(app.mode, AppMode::CellEdit, "{view}");
            if view != "inline" {
                click(&mut app, "t.md");
            } else {
                click(&mut app, "Some prose");
            }
            assert_eq!(app.mode, AppMode::Normal, "{view}");
            assert!(app.interactive_state.current_element().is_none());
            assert_eq!(app.tools.active, Tool::Commands);
            assert_eq!(app.document.content, applied);
            assert_eq!(app.pending_edits.len(), 1);
            assert!(!draw(&mut app).join("\n").contains(" draft"));
        }
    }

    #[test]
    fn clicking_off_a_table_leaves_cell_and_element_selection() {
        let mut app =
            app_with("# Guide\n\nSome prose\n\n| Name | Role |\n|---|---|\n| Ada | Writer |\n");
        click(&mut app, "Ada");
        click(&mut app, "Some prose");
        assert_eq!(app.mode, AppMode::Normal);
        assert!(app.interactive_state.current_element().is_none());

        click(&mut app, "Writer");
        let (_, y) = find(&draw(&mut app), "Writer");
        let pane = app.targets.area(Target::Text).unwrap();
        click_at(&mut app, pane.right() - 1, y);
        assert_eq!(app.mode, AppMode::Normal);
        assert!(!app.table_open());

        click(&mut app, "Writer");
        assert!(app.tools.inspector.inline);
        click(&mut app, "Some prose");
        assert_eq!(app.mode, AppMode::Normal);
        assert!(app.interactive_state.current_element().is_none());

        app.enter_interactive_mode();
        assert!(app.interactive_state.current_element().is_some());
        click_at(&mut app, pane.x, pane.bottom() - 1);
        assert_eq!(app.mode, AppMode::Normal);
    }

    /// A click on a table cell selects that cell, where the keys would
    /// have to walk to it, and a second click edits it.
    #[test]
    fn a_click_selects_a_table_cell_and_a_second_one_edits_it() {
        let mut app =
            app_with("# A\n\n| Name | Role |\n|---|---|\n| Ada | Engineer |\n| Bo | Writer |\n");
        click(&mut app, "Writer");
        assert!(app.tools.inspector.inline);
        assert_eq!(
            (app.command_palette.selected, app.tools.inspector.column),
            (1, 1)
        );

        click(&mut app, "Ada");
        assert_eq!(
            (app.command_palette.selected, app.tools.inspector.column),
            (0, 0)
        );

        click(&mut app, "Ada");
        assert_eq!(app.mode, AppMode::CellEdit);
        assert_eq!(app.cell_edit_value, "Ada");
    }

    /// Reading and editing use the same window of a wide table.
    #[test]
    fn wide_table_cells_do_not_move_when_activated() {
        let headers: Vec<String> = (1..=20).map(|i| format!("C{i}")).collect();
        let values: Vec<String> = (1..=20).map(|i| format!("v{i}")).collect();
        let md = format!(
            "# A\n\n| {} |\n|{}\n| {} |\n",
            headers.join(" | "),
            "---|".repeat(20),
            values.join(" | ")
        );
        let mut app = app_with(&md);
        draw(&mut app);
        let before = find(&draw(&mut app), "v3");
        click(&mut app, "v3");
        assert_eq!(find(&draw(&mut app), "v3"), before);
        assert!(app.tools.inspector.inline);
        assert_eq!(
            (app.command_palette.selected, app.tools.inspector.column),
            (0, 2)
        );
        app.execute_action(Action::InteractiveActivate);
        app.apply_text_input_edit(TextInputEdit::Clear);
        app.apply_text_input_paste("new");
        find(&draw(&mut app), "new");
        app.execute_action(Action::CancelAction);
        find(&draw(&mut app), "v3");
    }

    /// A task's row selects it like any element. Its box is the control.
    #[test]
    fn a_click_on_a_task_selects_it() {
        let mut app = app_with("# A\n\n- [ ] first task\n- [ ] second task\n");
        click(&mut app, "second task");
        assert_eq!(app.mode, AppMode::Focused);
        assert!(app.interactive_state.get_status_hint().contains("second"));
    }

    /// The box is the control: a click on it ticks the task in the file,
    /// from reading mode and without leaving it.
    #[test]
    fn a_click_on_a_tasks_box_ticks_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.md");
        let md = "# A\n\n- [ ] first task\n- [ ] second task\n";
        std::fs::write(&path, md).unwrap();
        let mut app = App::new(
            crate::parser::parse_markdown(md),
            "t.md".into(),
            path.clone(),
            crate::Config::default(),
            ColorMode::Rgb,
            false,
        );
        click(&mut app, "☐ second");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "# A\n\n- [ ] first task\n- [x] second task\n"
        );
        assert_eq!(app.mode, AppMode::Normal);
        assert!(draw(&mut app).join("\n").contains("☑ second"));
    }

    /// A link in a nested list item is drawn by another path than its
    /// parent's, and is found all the same, on its own text only.
    #[test]
    fn a_click_finds_a_link_in_a_nested_list_item() {
        let mut app = app_with(
            "# Contents\n\n- [Features](#features)\n  - see TUI in [TUI](#tui)\n- [Install](#install)\n\n# Features\n\n# TUI\n\n# Install\n",
        );
        click(&mut app, "see TUI");
        assert_eq!(app.mode, AppMode::Normal, "plain words are not the link");
        click_past(&mut app, "in TUI", 3);
        assert_eq!(app.mode, AppMode::Focused);
        assert_eq!(app.interactive_state.get_status_hint(), "Link: TUI → #tui");
        click(&mut app, "Install");
        assert_eq!(
            app.interactive_state.get_status_hint(),
            "Link: Install → #install"
        );
    }

    /// A link that wraps is found on every row it reaches, and a tab before
    /// it, which is drawn as several cells, does not move it.
    #[test]
    fn a_click_finds_a_link_that_wraps_or_follows_a_tab() {
        let words = "word ".repeat(11);
        let mut app = app_with(&format!(
            "# A\n\n{words}[first half and the second half](#b) after.\n\ntab\there [tabbed](#b).\n\n# B\n"
        ));
        click(&mut app, "second half");
        assert!(
            app.interactive_state
                .get_status_hint()
                .starts_with("Link: first half"),
            "{}",
            app.interactive_state.get_status_hint()
        );
        app.exit_interactive_mode();
        click(&mut app, "tabbed");
        assert_eq!(app.interactive_state.get_status_hint(), "Link: tabbed → #b");
        app.exit_interactive_mode();
        click(&mut app, "here");
        assert_eq!(app.mode, AppMode::Normal);
    }

    /// A selection begun on an interactive element went back to that
    /// element's index when a heading click changed the section, so Enter
    /// acted on another section's element, or on none.
    #[test]
    fn a_heading_click_during_a_selection_lets_both_go() {
        let mut app =
            app_with("# Alpha\n\n[x](a.md) [y](b.md) [z](c.md)\n\n# Bravo\n\nplain text\n");
        app.select_outline_index(0);
        draw(&mut app);
        app.enter_interactive_mode();
        let _ = app.execute_action(Action::InteractiveNext);
        let _ = app.execute_action(Action::InteractiveNext);
        assert_eq!(app.interactive_state.current_index, Some(2));
        let _ = app.execute_action(Action::StartTextSelection);
        assert_eq!(app.mode, AppMode::TextSelection);

        click(&mut app, "Bravo");
        draw(&mut app);
        assert_eq!(app.selected_heading_text(), Some("Bravo"));
        assert_eq!(app.mode, AppMode::Normal);
        assert!(app.text_selection.is_none());
        assert_eq!(app.interactive_state.current_index, None);
    }

    /// In the outline popup a click previews a heading and a second one
    /// jumps to it, as Enter does there.
    #[test]
    fn a_click_in_the_outline_popup_previews_and_then_jumps() {
        let body: String = (0..60).map(|i| format!("line {i}\n\n")).collect();
        let mut config = crate::Config::default();
        config.ui.outline_popup = true;
        let mut app = App::new(
            crate::parser::parse_markdown(&format!("# A\n\n{body}# B\n\n{body}# C\n")),
            "t.md".into(),
            std::path::PathBuf::from("t.md"),
            config,
            ColorMode::Rgb,
            false,
        );
        draw(&mut app);
        let _ = app.execute_action(Action::ToggleFocus);
        assert!(app.is_outline_popup_open());
        click_past(&mut app, "# B", 2);
        assert!(app.is_outline_popup_open(), "still choosing");
        assert_eq!(app.selected_heading_text(), Some("B"));
        click_past(&mut app, "# B", 2);
        assert!(!app.is_outline_popup_open(), "jumped");
        draw(&mut app);
        assert!(app.content_scroll > 0);

        // And a click beside the popup closes it where the document was.
        let _ = app.execute_action(Action::ToggleFocus);
        draw(&mut app);
        click_at(&mut app, 1, 3);
        assert!(!app.is_outline_popup_open());
    }

    /// A dialog is answered by a click on an answer, and by nothing else.
    #[test]
    fn a_dialog_is_answered_by_a_click_on_an_answer() {
        let mut app = app_with("# A\n\ntext\n");
        app.mode = AppMode::ConfirmSaveWidth;
        click_at(&mut app, 0, 1);
        assert_eq!(
            app.mode,
            AppMode::ConfirmSaveWidth,
            "beside it: still asking"
        );
        click(&mut app, "Cancel");
        assert_eq!(app.mode, AppMode::Normal);
    }

    /// The command palette and the link picker are lists like any other.
    #[test]
    fn a_click_runs_a_command_and_follows_a_listed_link() {
        let mut app = app_with("# A\n\n[one](#b) and [two](#c).\n\n# B\n\n# C\n");
        let _ = app.execute_action(Action::OpenCommandPalette);
        click(&mut app, "Toggle help");
        assert_eq!(app.mode, AppMode::CommandPalette, "selected, not run");
        click(&mut app, "Toggle help");
        assert_eq!(app.overlay, Some(Overlay::Help));
        app.toggle_help();

        // The row in the picker, not the link behind it in the text.
        let _ = app.execute_action(Action::EnterLinkFollowMode);
        click(&mut app, "2 two");
        assert_eq!(app.mode, AppMode::LinkFollow);
        click(&mut app, "2 two");
        assert_eq!(app.selected_heading_text(), Some("C"));
    }

    /// The wheel reads past the elements in interactive mode, where the
    /// arrow keys move from one to the next.
    #[test]
    fn the_wheel_scrolls_the_text_in_interactive_mode() {
        let body: String = (0..80).map(|i| format!("[link {i}](#a)\n\n")).collect();
        let mut app = app_with(&format!("# A\n\n{body}"));
        draw(&mut app);
        app.enter_interactive_mode();
        draw(&mut app);
        let selected = app.interactive_state.current_index;
        let content = app.targets.area(Target::Pane(Focus::Content)).unwrap();
        handle_mouse(
            &mut app,
            event(MouseEventKind::ScrollDown, content.x + 5, content.y + 5),
        );
        assert_eq!(app.content_scroll, 3);
        assert_eq!(app.interactive_state.current_index, selected);
    }

    /// A click on a key hint in the footer does what the key does.
    #[test]
    fn a_click_on_a_footer_hint_presses_its_key() {
        let mut app = app_with("# A\n\ntext\n");
        click(&mut app, "help");
        assert_eq!(app.overlay, Some(Overlay::Help));
        // And a click beside the popup closes it.
        click_at(&mut app, 0, 1);
        assert_eq!(app.overlay, None);
    }

    /// A click on a row of a list selects it and a second one is Enter.
    #[test]
    fn a_click_picks_from_a_list_and_a_second_one_confirms() {
        let mut app = app_with("# A\n\ntext\n");
        let before = app.current_theme;
        app.toggle_theme_picker();
        click(&mut app, "Dracula");
        assert_eq!(app.overlay, Some(Overlay::ThemePicker), "still choosing");
        assert_eq!(app.current_theme.display_name(), "Dracula", "previewed");
        assert_ne!(app.current_theme, before);

        // Beside the popup: cancelled, and the theme goes back.
        click_at(&mut app, 0, 1);
        assert_eq!(app.overlay, None);
        assert_eq!(app.current_theme, before);
    }

    /// The scrollbar is dragged to scroll, and the border between the panes
    /// to resize them.
    #[test]
    fn the_scrollbar_and_the_border_are_dragged() {
        let body: String = (0..200).map(|i| format!("line {i}\n\n")).collect();
        let mut app = app_with(&format!("# A\n\n{body}"));
        draw(&mut app);
        let bar = app.targets.area(Target::Scrollbar(Focus::Content)).unwrap();
        let bottom = bar.bottom() - 1;
        handle_mouse(
            &mut app,
            event(MouseEventKind::Down(MouseButton::Left), bar.x, bar.y),
        );
        // The pointer wanders off the bar while it is held.
        handle_mouse(
            &mut app,
            event(MouseEventKind::Drag(MouseButton::Left), bar.x - 9, bottom),
        );
        assert_eq!(app.content_scroll, app.max_content_scroll());
        handle_mouse(
            &mut app,
            event(MouseEventKind::Up(MouseButton::Left), bar.x - 9, bottom),
        );

        draw(&mut app);
        let border = app.targets.area(Target::Divider).unwrap();
        assert_eq!(app.outline_width, 30);
        handle_mouse(
            &mut app,
            event(
                MouseEventKind::Down(MouseButton::Left),
                border.x,
                border.y + 2,
            ),
        );
        handle_mouse(
            &mut app,
            event(MouseEventKind::Drag(MouseButton::Left), 50, border.y + 2),
        );
        handle_mouse(
            &mut app,
            event(MouseEventKind::Up(MouseButton::Left), 50, border.y + 2),
        );
        assert_eq!(app.outline_width, 50);
        draw(&mut app);
        assert_eq!(app.targets.area(Target::Divider).unwrap().x, 50);
    }

    /// Moving the pointer is not something to redraw the screen for,
    /// unless it comes to be over something, which the status bar names.
    #[test]
    fn moving_the_pointer_only_redraws_for_what_it_is_over() {
        let mut app = app_with("# A\n\nplain words and [docs](https://example.com/docs).\n");
        let screen = draw(&mut app);
        let (x, y) = find(&screen, "plain");
        let (action, changed) = handle_mouse(&mut app, event(MouseEventKind::Moved, x, y));
        assert!(action.is_none() && !changed);

        let (x, y) = find(&screen, "docs");
        let (_, changed) = handle_mouse(&mut app, event(MouseEventKind::Moved, x, y));
        assert!(changed);
        let status = &draw(&mut app)[28];
        assert!(
            status.contains("docs → https://example.com/docs"),
            "{status}"
        );
        // Still over it: nothing new to draw.
        let (_, changed) = handle_mouse(&mut app, event(MouseEventKind::Moved, x + 1, y));
        assert!(!changed);

        let (_, changed) = handle_mouse(&mut app, event(MouseEventKind::Moved, 0, 0));
        assert!(changed);
        assert!(!draw(&mut app)[28].contains("example.com"));
    }
}
