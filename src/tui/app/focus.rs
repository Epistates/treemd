//! Document focus. Keyboard traversal and mouse clicks share one owner,
//! while temporary overlays keep their own input and navigation bindings.
use super::*;

impl App {
    /// The public entry point and the legacy `i` action focus the nearest widget.
    pub fn enter_interactive_mode(&mut self) {
        self.begin_widget_focus(true);
    }

    fn begin_widget_focus(&mut self, forward: bool) {
        if self.is_outline_popup_open() {
            self.close_outline_popup(true);
        }
        self.show_raw_source = false;
        self.reindex_interactive_elements();
        let top = self.content_scroll;
        let bottom = top + usize::from(self.content_viewport_height.max(1));
        let elements = &self.interactive_state.elements;
        if elements.is_empty() {
            self.exit_interactive_mode();
            self.set_status_message("No widgets in this section");
            return;
        }
        // Include a partially visible block at either edge of the viewport.
        let bounds = |e: &crate::tui::interactive::InteractiveElement| {
            self.element_rows(e).unwrap_or(e.line_range)
        };
        let index = if forward {
            elements
                .iter()
                .position(|e| bounds(e).1 > top)
                .unwrap_or(elements.len() - 1)
        } else {
            elements
                .iter()
                .rposition(|e| bounds(e).0 < bottom)
                .unwrap_or(0)
        };
        self.focus_widget(index, true);
    }

    pub(super) fn focus_widget(&mut self, index: usize, reveal: bool) {
        self.interactive_state.current_index = Some(index);
        self.mode = AppMode::Focused;
        self.selecting = None;
        self.pending_element_scroll = reveal;
        self.status_message = None;
        self.forget_hover();
    }

    pub(super) fn step_widget(&mut self, forward: bool) {
        let count = self.take_count();
        let entering = self.mode == AppMode::Normal;
        if entering {
            if self.cycle_search_results(forward) {
                return;
            }
            if self.is_outline_popup_open() {
                self.close_outline_popup(false);
                return;
            }
            self.begin_widget_focus(forward);
            if count <= 1 {
                return;
            }
        }
        if self.mode != AppMode::Focused {
            return;
        }
        let len = self.interactive_state.elements.len();
        if len == 0 {
            self.exit_interactive_mode();
            return;
        }
        let steps = count.saturating_sub(usize::from(entering)) % len;
        let current = self.interactive_state.current_index.unwrap_or(0);
        let next = (current + if forward { steps } else { len - steps }) % len;
        self.focus_widget(next, true);
    }

    pub fn exit_interactive_mode(&mut self) {
        self.interactive_state.exit();
        self.selecting = None;
        self.pending_element_scroll = false;
        self.mode = AppMode::Normal;
        self.status_message = None;
        self.forget_hover();
    }

    /// Open the exact instance under the cursor, even with duplicate names
    /// or multiple blocks of the same language in one section.
    pub(super) fn inspect_focused_widget(&mut self, panel: Panel) -> Result<(), String> {
        let id = self
            .interactive_state
            .current_element()
            .ok_or("No widget selected")?
            .id;
        let position = self
            .interactive_state
            .elements
            .iter()
            .filter(|item| panel.includes(item))
            .position(|item| item.id == id)
            .ok_or("Widget unavailable")?;
        self.exit_interactive_mode();
        self.mode = AppMode::CommandPalette;
        self.tools.active = Tool::Inspect(panel);
        self.command_palette.query.clear();
        self.schedule_tool();
        self.prepare_inspector(panel, position);
        if panel == Panel::Gallery {
            self.command_palette.selected = position;
        }
        Ok(())
    }
}
