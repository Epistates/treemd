//! The outline: building it from the heading tree, moving through it, collapsing, and bookmarks.

use super::*;

impl App {
    /// The source before the first heading, or the whole document when it
    /// has none.
    fn preamble_range(document: &Document) -> std::ops::Range<usize> {
        let end = document
            .headings
            .first()
            .map_or(document.content.len(), |heading| heading.offset);
        0..end
    }

    /// Check if the document has non-whitespace content before the first heading
    pub(super) fn has_preamble_content(document: &Document) -> bool {
        let preamble = &document.content[Self::preamble_range(document)];
        !preamble.trim().is_empty()
    }

    /// Byte offsets of the unchecked tasks in the document, in source order.
    fn open_task_offsets(&self) -> Vec<usize> {
        crate::tui::edits::all_task_states(&self.document.content)
            .into_iter()
            .filter(|(_, checked)| !checked)
            .map(|(offset, _)| offset)
            .collect()
    }

    /// Build a set of headings that have open todos directly or in a
    /// descendant.
    ///
    /// Each heading's own body ends at the next heading, whatever its level,
    /// so the direct-body ranges are disjoint and cover the document once.
    /// Scanning whole sections here made every ancestor re-scan its whole
    /// subtree, quadratic on a deeply nested document, and allocated a copy
    /// of the section per heading.
    pub(super) fn headings_with_open_todos_from(&self, open_tasks: &[usize]) -> HashSet<usize> {
        let headings = &self.document.headings;
        let mut direct = vec![false; headings.len()];
        for (index, has_open) in direct.iter_mut().enumerate() {
            let start = self.document.body_start(index);
            let end = headings
                .get(index + 1)
                .map_or(self.document.content.len(), |heading| heading.offset);
            let at = open_tasks.partition_point(|&offset| offset < start);
            *has_open = open_tasks.get(at).is_some_and(|&offset| offset < end);
        }

        fn collect(node: &HeadingNode, direct: &[bool], result: &mut HashSet<usize>) -> bool {
            let mut has_open = direct[node.index];
            for child in &node.children {
                has_open |= collect(child, direct, result);
            }
            if has_open {
                result.insert(node.index);
            }
            has_open
        }

        let mut result = HashSet::new();
        for node in &self.tree {
            collect(node, &direct, &mut result);
        }
        result
    }

    /// Rebuild outline items from the tree, optionally adding document overview
    pub(super) fn rebuild_outline_items(&mut self) {
        // A filter stays on through whatever rebuilds the outline. Only
        // typing in the search bar applied it, so folding a match, the todo
        // filter or a reload put the whole outline back under a search bar
        // that still said filtered, where `n` cycled through every heading
        // and `q` cleared the search instead of quitting.
        if self.outline_search.is_on() && !self.search_query.is_empty() {
            self.outline_items = self.headings_matching_search();
            return;
        }

        let open_tasks = self.filter_by_todos.then(|| self.open_task_offsets());

        let mut items =
            Self::flatten_tree(&self.tree, &self.collapsed_headings, &self.heading_keys);

        // Apply todo filter if enabled
        if let Some(open_tasks) = &open_tasks {
            let headings_with_todos = self.headings_with_open_todos_from(open_tasks);
            items.retain(|item| {
                item.heading_index
                    .is_some_and(|index| headings_with_todos.contains(&index))
            });
        }

        self.outline_items = items;

        // Add document overview entry if there's preamble content or no headings
        // When filtering by todos, only show overview if it has todos
        let has_preamble = Self::has_preamble_content(&self.document);
        let preamble_end = Self::preamble_range(&self.document).end;
        let preamble_has_todos = open_tasks
            .as_ref()
            .is_some_and(|tasks| tasks.first().is_some_and(|&offset| offset < preamble_end));

        let show_preamble = (!self.filter_by_todos
            && (has_preamble || self.document.headings.is_empty() || self.outline_popup))
            || (self.filter_by_todos && preamble_has_todos);

        if show_preamble {
            self.outline_items.insert(
                0,
                OutlineItem {
                    level: 0,
                    text: DOCUMENT_OVERVIEW.to_string(),
                    expanded: true,
                    has_children: !self.outline_items.is_empty(),
                    heading_index: None,
                },
            );
        }
    }

    pub(super) fn flatten_tree(
        tree: &[HeadingNode],
        collapsed_headings: &HashSet<HeadingKey>,
        keys: &[HeadingKey],
    ) -> Vec<OutlineItem> {
        let mut items = Vec::new();

        fn flatten_recursive(
            node: &HeadingNode,
            items: &mut Vec<OutlineItem>,
            collapsed_headings: &HashSet<HeadingKey>,
            keys: &[HeadingKey],
        ) {
            let is_collapsed = keys
                .get(node.index)
                .is_some_and(|key| collapsed_headings.contains(key));
            let expanded = !is_collapsed;
            let has_children = !node.children.is_empty();

            items.push(OutlineItem {
                level: node.heading.level,
                text: node.heading.text.clone(),
                expanded,
                has_children,
                heading_index: Some(node.index),
            });

            // Only show children if this node is expanded
            if expanded {
                for child in &node.children {
                    flatten_recursive(child, items, collapsed_headings, keys);
                }
            }
        }

        for node in tree {
            flatten_recursive(node, &mut items, collapsed_headings, keys);
        }

        items
    }

    /// Select an outline item by index.
    pub(super) fn select_outline_index(&mut self, idx: usize) {
        self.outline_state.select(Some(idx));
    }

    /// Select a heading by its text. Returns true if found and selected.
    pub(super) fn select_by_text(&mut self, text: &str) -> bool {
        for (idx, item) in self.outline_items.iter().enumerate() {
            if item.text == text {
                self.select_outline_index(idx);
                return true;
            }
        }
        false
    }

    pub(super) fn select_by_heading_index(&mut self, heading_index: usize) -> bool {
        for (idx, item) in self.outline_items.iter().enumerate() {
            if item.heading_index == Some(heading_index) {
                self.select_outline_index(idx);
                return true;
            }
        }
        false
    }

    /// Select a heading, or the overview when `heading_index` is `None`.
    /// Returns false when the row is filtered or collapsed out of view.
    pub(super) fn select_section(&mut self, heading_index: Option<usize>) -> bool {
        match heading_index {
            Some(index) => self.select_by_heading_index(index),
            None => {
                let Some(row) = self
                    .outline_items
                    .iter()
                    .position(|item| item.heading_index.is_none())
                else {
                    return false;
                };
                self.select_outline_index(row);
                true
            }
        }
    }

    pub fn next(&mut self) {
        if self.focus == Focus::Outline {
            self.outline_step(true);
        } else {
            // Scroll content - stop when last line is at viewport bottom
            self.scroll_content_down();
        }
    }

    pub fn previous(&mut self) {
        if self.focus == Focus::Outline {
            self.outline_step(false);
        } else {
            // Scroll content
            self.scroll_content_up();
        }
    }

    /// Select the next outline row, or the previous, whichever pane has
    /// the focus.
    pub(crate) fn outline_step(&mut self, forward: bool) {
        let last = self.outline_items.len().saturating_sub(1);
        let i = match self.outline_state.selected() {
            Some(i) if forward => (i + 1).min(last),
            Some(i) => i.saturating_sub(1),
            None => 0,
        };
        self.select_outline_index(i);
    }

    pub fn first(&mut self) {
        if self.mode == AppMode::FilePicker {
            let total = self.file_picker_item_count();
            if total > 0 {
                self.file_picker.selected = Some(0);
            }
        } else if self.focus == Focus::Outline && !self.outline_items.is_empty() {
            self.select_outline_index(0);
        } else {
            self.content_scroll = 0;
        }
    }

    pub fn last(&mut self) {
        if self.mode == AppMode::FilePicker {
            let total = self.file_picker_item_count();
            if total > 0 {
                self.file_picker.selected = Some(total - 1);
            }
        } else if self.focus == Focus::Outline && !self.outline_items.is_empty() {
            let last = self.outline_items.len() - 1;
            self.select_outline_index(last);
        } else {
            // Scroll to show the last line at the bottom of the viewport
            let max_scroll = self.max_content_scroll();
            self.content_scroll = max_scroll;
        }
    }

    pub fn jump_to_parent(&mut self) {
        // Works in both Outline and Content focus
        if let Some(current_idx) = self.outline_state.selected()
            && current_idx < self.outline_items.len()
        {
            let current_level = self.outline_items[current_idx].level;

            // Search backwards for a heading with lower level (parent)
            for i in (0..current_idx).rev() {
                if self.outline_items[i].level < current_level {
                    self.select_outline_index(i);
                    return;
                }
            }

            // If no parent found, stay at current position
            // (we're already at a top-level heading or first item)
        }
    }

    /// Move the outline selection by `rows`, clamped to the outline. With the
    /// outline focused, PageUp and PageDown did nothing at all.
    pub(super) fn page_outline(&mut self, rows: isize) {
        let Some(last) = self.outline_items.len().checked_sub(1) else {
            return;
        };
        let current = self.outline_state.selected().unwrap_or(0);
        self.select_outline_index(current.saturating_add_signed(rows).min(last));
    }

    pub fn toggle_expand(&mut self) {
        if self.focus == Focus::Outline
            && let Some(i) = self.outline_state.selected()
            && i < self.outline_items.len()
            && self.outline_items[i].has_children
        {
            let heading_text = self.outline_items[i].text.clone();
            let heading_idx = self.outline_items[i].heading_index;
            let Some(key) = heading_idx.and_then(|index| self.heading_key(index)) else {
                return;
            };

            // Toggle the collapsed state
            if !self.collapsed_headings.remove(&key) {
                self.collapsed_headings.insert(key);
            }

            // Rebuild the flattened list with overview entry
            self.rebuild_outline_items();

            let restored = heading_idx.is_some_and(|i| self.select_by_heading_index(i))
                || self.select_by_text(&heading_text);
            if !restored {
                let safe_idx = i.min(self.outline_items.len().saturating_sub(1));
                self.outline_state.select(Some(safe_idx));
            }
        }
    }

    pub fn expand(&mut self) {
        if self.focus == Focus::Outline
            && let Some(i) = self.outline_state.selected()
            && i < self.outline_items.len()
            && self.outline_items[i].has_children
        {
            let heading_text = self.outline_items[i].text.clone();
            let heading_idx = self.outline_items[i].heading_index;

            // Remove from collapsed set to expand
            if let Some(key) = heading_idx.and_then(|index| self.heading_key(index)) {
                self.collapsed_headings.remove(&key);
            }

            // Rebuild the flattened list with overview entry
            self.rebuild_outline_items();

            let restored = heading_idx.is_some_and(|i| self.select_by_heading_index(i))
                || self.select_by_text(&heading_text);
            if !restored {
                // If heading not found (shouldn't happen), clamp to valid index
                let safe_idx = i.min(self.outline_items.len().saturating_sub(1));
                self.outline_state.select(Some(safe_idx));
            }
        }
    }

    pub fn collapse(&mut self) {
        if self.focus == Focus::Outline
            && let Some(i) = self.outline_state.selected()
            && i < self.outline_items.len()
        {
            let current_level = self.outline_items[i].level;
            let current_text = self.outline_items[i].text.clone();
            let current_heading_idx = self.outline_items[i].heading_index;

            // If current heading has children, collapse it
            if self.outline_items[i].has_children {
                if let Some(key) = current_heading_idx.and_then(|index| self.heading_key(index)) {
                    self.collapsed_headings.insert(key);
                }

                // Rebuild the flattened list with overview entry
                self.rebuild_outline_items();

                let restored = current_heading_idx.is_some_and(|i| self.select_by_heading_index(i))
                    || self.select_by_text(&current_text);
                if !restored {
                    let safe_idx = i.min(self.outline_items.len().saturating_sub(1));
                    self.outline_state.select(Some(safe_idx));
                }
            } else {
                // If no children, find parent and collapse it
                // Look backwards for first heading with lower level
                let mut parent_text: Option<String> = None;
                let mut parent_heading_idx: Option<usize> = None;
                for idx in (0..i).rev() {
                    if self.outline_items[idx].level < current_level {
                        // Found parent
                        parent_text = Some(self.outline_items[idx].text.clone());
                        parent_heading_idx = self.outline_items[idx].heading_index;
                        break;
                    }
                }

                if let Some(parent) = parent_text {
                    // Collapse the parent
                    if let Some(key) = parent_heading_idx.and_then(|index| self.heading_key(index))
                    {
                        self.collapsed_headings.insert(key);
                    }

                    // Rebuild and move selection to parent
                    self.rebuild_outline_items();

                    let restored = parent_heading_idx
                        .is_some_and(|i| self.select_by_heading_index(i))
                        || self.select_by_text(&parent);
                    if !restored && !self.outline_items.is_empty() {
                        self.outline_state.select(Some(0));
                    }
                }
                // No parent found, do nothing
            }
        }
    }

    /// Collapse all headings that have children
    pub fn collapse_all(&mut self) {
        // Collect all headings that have children
        let headings_to_collapse: Vec<usize> = self
            .tree
            .iter()
            .flat_map(Self::collect_collapsible_headings)
            .collect();

        for index in headings_to_collapse {
            if let Some(key) = self.heading_keys.get(index) {
                self.collapsed_headings.insert(key.clone());
            }
        }

        // Rebuild outline and preserve selection
        let selected_offset = self.selected_heading_index();
        let selected_text = self.selected_heading_text().map(|s| s.to_string());
        self.rebuild_outline_items();

        // Try to restore selection, or select first item
        let restored = selected_offset.is_some_and(|o| self.select_by_heading_index(o))
            || selected_text.is_some_and(|t| self.select_by_text(&t));
        if !restored && !self.outline_items.is_empty() {
            self.outline_state.select(Some(0));
        }

        let count = self.collapsed_headings.len();
        self.set_status_message(&format!("Collapsed {} headings", count));
    }

    /// Recursively collect all headings that have children
    pub(super) fn collect_collapsible_headings(node: &HeadingNode) -> Vec<usize> {
        let mut result = Vec::new();
        if !node.children.is_empty() {
            result.push(node.index);
            for child in &node.children {
                result.extend(Self::collect_collapsible_headings(child));
            }
        }
        result
    }

    /// Expand all headings
    pub fn expand_all(&mut self) {
        let count = self.collapsed_headings.len();
        self.collapsed_headings.clear();

        // Rebuild outline and preserve selection
        let selected_offset = self.selected_heading_index();
        let selected_text = self.selected_heading_text().map(|s| s.to_string());
        self.rebuild_outline_items();

        if !(selected_offset.is_some_and(|o| self.select_by_heading_index(o)))
            && let Some(text) = selected_text
        {
            self.select_by_text(&text);
        }

        self.set_status_message(&format!("Expanded {} headings", count));
    }

    /// Collapse all headings at a specific level (1-6)
    pub fn collapse_level(&mut self, level: usize) {
        // Collect all headings at the target level that have children
        let headings_to_collapse: Vec<usize> = self
            .tree
            .iter()
            .flat_map(|node| Self::collect_headings_at_level_with_children(node, level))
            .collect();

        let count = headings_to_collapse.len();
        for index in headings_to_collapse {
            if let Some(key) = self.heading_keys.get(index) {
                self.collapsed_headings.insert(key.clone());
            }
        }

        // Rebuild outline and preserve selection
        let selected_offset = self.selected_heading_index();
        let selected_text = self.selected_heading_text().map(|s| s.to_string());
        self.rebuild_outline_items();

        let restored = selected_offset.is_some_and(|o| self.select_by_heading_index(o))
            || selected_text.is_some_and(|t| self.select_by_text(&t));
        if !restored && !self.outline_items.is_empty() {
            self.outline_state.select(Some(0));
        }

        self.set_status_message(&format!("Collapsed {} h{} headings", count, level));
    }

    /// Recursively collect headings at a specific level that have children
    pub(super) fn collect_headings_at_level_with_children(
        node: &HeadingNode,
        target_level: usize,
    ) -> Vec<usize> {
        let mut result = Vec::new();

        if node.heading.level == target_level && !node.children.is_empty() {
            result.push(node.index);
        }

        // Always recurse to find nested headings at the target level
        for child in &node.children {
            result.extend(Self::collect_headings_at_level_with_children(
                child,
                target_level,
            ));
        }

        result
    }

    /// Expand all headings at a specific level (1-6)
    pub fn expand_level(&mut self, level: usize) {
        let mut count = 0;

        // Find all collapsed headings at the specified level and expand them
        let headings_at_level: Vec<usize> = self
            .tree
            .iter()
            .flat_map(|node| self.collect_headings_at_level(node, level))
            .collect();

        for index in headings_at_level {
            if self
                .heading_keys
                .get(index)
                .is_some_and(|key| self.collapsed_headings.remove(key))
            {
                count += 1;
            }
        }

        // Rebuild outline and preserve selection
        let selected_offset = self.selected_heading_index();
        let selected_text = self.selected_heading_text().map(|s| s.to_string());
        self.rebuild_outline_items();

        if !(selected_offset.is_some_and(|o| self.select_by_heading_index(o)))
            && let Some(text) = selected_text
        {
            self.select_by_text(&text);
        }

        self.set_status_message(&format!("Expanded {} h{} headings", count, level));
    }

    /// Collect heading texts at a specific level
    pub(super) fn collect_headings_at_level(
        &self,
        node: &HeadingNode,
        target_level: usize,
    ) -> Vec<usize> {
        let mut result = Vec::new();

        if node.heading.level == target_level {
            result.push(node.index);
        }

        for child in &node.children {
            result.extend(self.collect_headings_at_level(child, target_level));
        }

        result
    }

    pub fn toggle_outline(&mut self) {
        if self.outline_popup {
            if self.show_outline {
                self.close_outline_popup(false);
            } else {
                self.open_outline_popup();
            }
            return;
        }
        self.show_outline = !self.show_outline;
        if !self.show_outline {
            // When hiding outline, switch focus to content
            self.focus = Focus::Content;
        } else {
            // When showing outline, switch focus back to outline
            self.focus = Focus::Outline;
        }
    }

    /// Toggle heading level markers (#, ##, ###) in the outline sidebar
    pub fn toggle_heading_markers(&mut self) {
        self.show_heading_markers = !self.show_heading_markers;
        let state = if self.show_heading_markers {
            "ON"
        } else {
            "OFF"
        };
        self.set_status_message(&format!("Heading markers: {}", state));
    }

    /// Toggle filtering outline by open todos
    pub fn toggle_todo_filter(&mut self) {
        self.filter_by_todos = !self.filter_by_todos;

        // Rebuild outline with/without filter
        let selected_offset = self.selected_heading_index();
        let selected_text = self.selected_heading_text().map(|s| s.to_string());
        self.rebuild_outline_items();

        // Try to restore selection
        let restored = selected_offset.is_some_and(|o| self.select_by_heading_index(o))
            || selected_text.is_some_and(|t| self.select_by_text(&t));
        if !restored && !self.outline_items.is_empty() {
            self.outline_state.select(Some(0));
        }

        // Set status message
        if self.filter_by_todos {
            let count = self.outline_items.len();
            if count == 0 {
                // Filtering to nothing left an empty outline at `1/0`.
                self.toggle_todo_filter();
                self.set_status_message("No headings have open todos");
                return;
            }
            self.set_status_message(&format!(
                "Showing {} heading{} with open todos",
                count,
                if count == 1 { "" } else { "s" }
            ));
        } else {
            self.set_status_message("Showing all headings");
        }
    }

    /// Cycle outline width between 20%, 30%, and 40%.
    ///
    /// Behavior depends on user's config:
    /// - **New users** (default or standard width in config): Changes are persisted
    ///   to config file for a seamless experience.
    /// - **Power users** (custom width like 25% in config): Changes are session-only
    ///   to protect their carefully crafted config from accidental overwrites.
    ///   They can explicitly save with `S` key.
    ///
    /// This respects the principle that user config should always take precedence.
    pub fn cycle_outline_width(&mut self, increase: bool) {
        if increase {
            self.outline_width = match self.outline_width {
                20 => 30,
                30 => 40,
                40 => 20, // Wrap around
                // For custom widths, snap to nearest standard value going up
                w if w < 25 => 30,
                w if w < 35 => 40,
                _ => 20,
            };
        } else {
            self.outline_width = match self.outline_width {
                40 => 30,
                30 => 20,
                20 => 40, // Wrap around
                // For custom widths, snap to nearest standard value going down
                w if w > 35 => 30,
                w if w > 25 => 20,
                _ => 40,
            };
        }

        // Decide whether to persist based on user's config type
        if self.config_has_custom_outline_width {
            // Power user: protect their custom config value, offer explicit save
            self.set_status_message(&format!("Width: {}% | :sw to save", self.outline_width));
        } else {
            // New user or standard config: safe to persist for better UX
            let _ = self.config.set_outline_width(self.outline_width);
            self.set_status_message(&format!("Width: {}%", self.outline_width));
        }
    }

    /// Confirm and save outline width to config file.
    pub fn confirm_save_outline_width(&mut self) {
        match self.config.set_outline_width(self.outline_width) {
            Ok(_) => {
                // Update the flag since user explicitly chose to save
                self.config_has_custom_outline_width = self.outline_width != 20
                    && self.outline_width != 30
                    && self.outline_width != 40;
                self.set_status_message(&format!(
                    "✓ Width {}% saved to config",
                    self.outline_width
                ));
            }
            Err(e) => {
                self.set_status_message(&format!("✗ Failed to save: {}", e));
            }
        }
        self.mode = AppMode::Normal;
    }

    /// Cancel the save width confirmation modal.
    pub fn cancel_save_width_confirmation(&mut self) {
        self.mode = AppMode::Normal;
        self.set_status_message("Save cancelled");
    }

    pub fn jump_to_heading(&mut self, index: usize) {
        if index < self.outline_items.len() {
            self.select_outline_index(index);
        }
    }

    pub fn set_bookmark(&mut self) {
        self.bookmark_position = match self.selected_heading_index() {
            Some(index) => self.heading_key(index),
            // The document overview, which no heading shares a key with.
            None => self
                .selected_heading_text()
                .map(|text| (text.to_string(), 0)),
        };
    }

    pub fn jump_to_bookmark(&mut self) {
        let Some(key) = self.bookmark_position.clone() else {
            self.set_status_message("No bookmark yet: m sets one");
            return;
        };
        // The bookmarked heading, or failing that the first of its name.
        let index = self
            .heading_keys
            .iter()
            .position(|k| *k == key)
            .or_else(|| {
                self.document
                    .headings
                    .iter()
                    .position(|heading| heading.text == key.0)
            });
        match index {
            Some(index) => self.go_to_heading(index),
            // The whole document, by its entry in the outline.
            None => {
                self.select_by_text(&key.0);
            }
        }
    }

    /// Whether `item` is the bookmarked heading.
    pub(crate) fn is_bookmarked(&self, item: &OutlineItem) -> bool {
        let Some(key) = &self.bookmark_position else {
            return false;
        };
        if key.0 != item.text {
            return false;
        }
        match item.heading_index {
            Some(index) => self.heading_keys.get(index) == Some(key),
            None => true,
        }
    }

    /// The [`HeadingKey`] of heading `index`.
    pub(super) fn heading_key(&self, index: usize) -> Option<HeadingKey> {
        self.heading_keys.get(index).cloned()
    }

    /// Expand every collapsed ancestor of heading `index`, so its outline row
    /// exists to be selected.
    pub(super) fn reveal_heading(&mut self, index: usize) {
        let Some(level) = self.document.headings.get(index).map(|h| h.level) else {
            return;
        };
        let mut deepest = level;
        let mut changed = false;
        for ancestor in (0..index).rev() {
            let ancestor_level = self.document.headings[ancestor].level;
            if ancestor_level < deepest {
                deepest = ancestor_level;
                changed |= self.collapsed_headings.remove(&self.heading_keys[ancestor]);
            }
        }
        if changed {
            self.rebuild_outline_items();
        }
    }

    pub fn selected_heading_text(&self) -> Option<&str> {
        self.outline_state
            .selected()
            .and_then(|i| self.outline_items.get(i))
            .map(|item| item.text.as_str())
    }

    pub fn selected_heading_index(&self) -> Option<usize> {
        self.outline_state
            .selected()
            .and_then(|i| self.outline_items.get(i))
            .and_then(|item| item.heading_index)
    }
}

#[cfg(test)]
mod outline_integration_tests {
    use super::*;
    use crate::Document;
    use crate::parser::parse_markdown;
    use std::collections::HashSet;

    fn make_doc(content: &str) -> Document {
        parse_markdown(content)
    }

    #[test]
    fn duplicate_headings_resolve_to_correct_content() {
        let content = "\
# Chapter 1
chapter 1 body

## Details
details for chapter 1

# Chapter 2
chapter 2 body

## Details
details for chapter 2
";
        let doc = make_doc(content);
        let tree = doc.build_tree();
        let items = App::flatten_tree(&tree, &HashSet::new(), &heading_keys(&doc));

        assert_eq!(items.len(), 4);
        assert_eq!(items[1].text, "Details");
        assert_eq!(items[3].text, "Details");
        assert_ne!(items[1].heading_index, items[3].heading_index);

        let first = doc
            .extract_section_at_index(items[1].heading_index.unwrap())
            .unwrap();
        assert!(first.contains("details for chapter 1"));
        assert!(!first.contains("details for chapter 2"));

        let second = doc
            .extract_section_at_index(items[3].heading_index.unwrap())
            .unwrap();
        assert!(second.contains("details for chapter 2"));
        assert!(!second.contains("details for chapter 1"));
    }

    #[test]
    fn collapsed_parent_hides_children_but_indices_stay_correct() {
        let content = "\
# A
body a

## Sub A
sub a content

# B
body b

## Sub B
sub b content
";
        let doc = make_doc(content);
        let tree = doc.build_tree();

        let mut collapsed = HashSet::new();
        collapsed.insert(("A".to_string(), 0));
        let items = App::flatten_tree(&tree, &collapsed, &heading_keys(&doc));

        // Sub A hidden, Sub B still accessible
        assert_eq!(items.len(), 3);
        assert_eq!(items[2].text, "Sub B");

        let sub_b = doc
            .extract_section_at_index(items[2].heading_index.unwrap())
            .unwrap();
        assert!(sub_b.contains("sub b content"));
        assert!(!sub_b.contains("sub a content"));
    }

    fn app_for(content: &str) -> App {
        App::new(
            make_doc(content),
            "note.md".into(),
            PathBuf::from("/tmp/treemd-outline-test.md"),
            Config::default(),
            ColorMode::Rgb,
            false,
        )
    }

    /// A headingless task list is all preamble. The old `split_once("\n#")`
    /// returned None for it, so the todo filter hid the only overview row.
    #[test]
    fn the_todo_filter_keeps_a_headingless_documents_overview() {
        let mut app = app_for("- [ ] write the audit\n");
        app.toggle_todo_filter();

        assert!(app.filter_by_todos);
        assert_eq!(app.outline_items.len(), 1);
        assert_eq!(app.outline_items[0].text, DOCUMENT_OVERVIEW);
        assert!(app.outline_items[0].heading_index.is_none());
    }

    /// A `#` inside a fence is not a heading. Preamble detection used to
    /// stop at the first `\n#` and missed the task below the fence.
    #[test]
    fn the_todo_filter_sees_tasks_before_the_first_real_heading() {
        let content =
            "```markdown\n# not a heading\n```\n\n- [ ] preamble task\n\n# Real\n\nbody\n";
        let mut app = app_for(content);
        assert_eq!(app.document.headings.len(), 1);

        app.toggle_todo_filter();

        assert!(app.filter_by_todos);
        assert_eq!(app.outline_items.len(), 1);
        assert_eq!(app.outline_items[0].text, DOCUMENT_OVERVIEW);
    }

    /// Direct body ranges are disjoint; ancestors are included by
    /// propagation, not by scanning their whole subtree again.
    #[test]
    fn the_todo_filter_includes_ancestors_of_a_task() {
        let mut app = app_for("# Empty\n\n# Parent\n\n## Child\n\n- [ ] task\n");
        app.toggle_todo_filter();

        let shown: Vec<&str> = app
            .outline_items
            .iter()
            .map(|item| item.text.as_str())
            .collect();
        assert_eq!(shown, ["Parent", "Child"]);
    }

    /// Task-looking lines in code are not tasks.
    #[test]
    fn the_todo_filter_ignores_tasks_in_code_fences() {
        let mut app = app_for("# A\n\n```\n- [ ] not a task\n```\n");
        app.toggle_todo_filter();

        assert!(!app.filter_by_todos);
        assert_eq!(app.outline_items.len(), 1);
        assert_eq!(app.outline_items[0].text, "A");
    }

    /// Bookmark markers and jumps use the cached identity of the heading,
    /// not just its text. Replacing the document refreshes that cache.
    #[test]
    fn heading_keys_stay_in_step_with_the_document() {
        let mut app = app_for("# Same\n\n# Same\n");
        assert_eq!(app.heading_key(1), Some(("Same".to_string(), 1)));
        app.select_outline_index(1);
        app.set_bookmark();

        assert!(!app.is_bookmarked(&app.outline_items[0]));
        assert!(app.is_bookmarked(&app.outline_items[1]));

        app.apply_edited_content("# Same\n\n# Other\n\n# Same\n".to_string());
        assert_eq!(app.heading_keys, heading_keys(&app.document));
        assert_eq!(app.heading_key(2), Some(("Same".to_string(), 1)));
    }
}
