//! Document tools share the palette's input, navigation and mouse bindings.
//! Only one worker runs at a time. Edits replace the scheduled request and
//! invalidate earlier results, including when a file reloads under a popup.
use super::*;
use crate::query;
use std::thread::{self, JoinHandle};

#[derive(Debug, Default, PartialEq, Eq, Clone, Copy)]
pub(crate) enum Tool {
    #[default]
    Commands,
    Inspect(Panel),
    Map,
    Query,
}

#[derive(Debug)]
pub(crate) struct Section {
    pub line: usize,
    pub length: usize,
    pub code: usize,
    pub tables: usize,
    pub images: usize,
    pub tasks: usize,
}

#[derive(Debug)]
pub(crate) enum Preview {
    Map {
        sections: Vec<Section>,
        longest: usize,
    },
    Query {
        count: usize,
        lines: Vec<String>,
        truncated: bool,
    },
    Error(String),
}

#[derive(Debug, Default)]
pub(crate) struct Tools {
    pub active: Tool,
    pub inspector: Inspector,
    pub history: Vec<usize>,
    pub(super) history_revision: u64,
    pub preview: Option<Preview>,
    pub message: Option<String>,
    snapshot: Option<std::sync::Arc<Document>>,
    pub(super) revision: u64,
    due: Option<Instant>,
    job: Option<JoinHandle<Preview>>,
}

fn document_map(doc: &Document) -> Preview {
    use pulldown_cmark::{Event, Options, Parser, Tag};
    let lines = doc.heading_lines();
    let end = doc.content.lines().count() + 1;
    let mut sections: Vec<_> = lines
        .iter()
        .enumerate()
        .map(|(i, &line)| Section {
            line,
            length: lines
                .get(i + 1)
                .copied()
                .unwrap_or(end)
                .saturating_sub(line),
            code: 0,
            tables: 0,
            images: 0,
            tasks: 0,
        })
        .collect();
    let options = Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS;
    let mut next = 0;
    for (event, span) in Parser::new_ext(&doc.content, options).into_offset_iter() {
        while next < doc.headings.len() && doc.headings[next].offset <= span.start {
            next += 1;
        }
        if next == 0 {
            continue;
        }
        let section = &mut sections[next - 1];
        match event {
            Event::Start(Tag::CodeBlock(_)) => section.code += 1,
            Event::Start(Tag::Table(_)) => section.tables += 1,
            Event::Start(Tag::Image { .. }) => section.images += 1,
            Event::TaskListMarker(_) => section.tasks += 1,
            _ => {}
        }
    }
    let longest = sections.iter().map(|s| s.length).max().unwrap_or(1).max(1);
    Preview::Map { sections, longest }
}

fn evaluate(doc: &Document, expression: &str, style: crate::parser::SlugStyle) -> Preview {
    let result = query::parse(expression)
        .and_then(|ast| query::engine(doc).with_slug_style(style).execute(&ast));
    let values = match result {
        Ok(values) => values,
        Err(error) => return Preview::Error(error.format()),
    };
    // Bound both the retained preview and the formatting work on long streams.
    let mut lines = Vec::new();
    let mut truncated = false;
    let mut remaining = 64 * 1024;
    'results: for value in &values {
        let text = query::format_output(std::slice::from_ref(value), query::OutputFormat::Plain);
        for line in text.split('\n') {
            if lines.len() == 500 || remaining == 0 {
                truncated = true;
                break 'results;
            }
            let mut end = remaining.min(line.len());
            while !line.is_char_boundary(end) {
                end -= 1;
            }
            let clean: String = line[..end]
                .chars()
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect();
            lines.push(clean);
            remaining -= end;
            truncated |= end < line.len();
        }
    }
    Preview::Query {
        count: values.len(),
        lines,
        truncated,
    }
}

fn shell_command(query: &str, source: &std::path::Path) -> Option<String> {
    let quote = |s: &str| format!("'{}'", s.replace('\'', "'\\''"));
    let file = source.to_str()?;
    let file = if file == crate::input::STDIN_PATH {
        "-"
    } else {
        file
    };
    if file.chars().any(char::is_control) || query.chars().any(char::is_control) {
        return None;
    }
    Some(format!(
        "treemd --query={} -- {}",
        quote(query),
        quote(file)
    ))
}

impl App {
    pub(super) fn open_tool(&mut self, tool: Tool, input: String) {
        self.status_message = None;
        self.mode = AppMode::CommandPalette;
        self.command_palette.query = input;
        self.tools.active = tool;
        self.schedule_tool();
        if let Tool::Inspect(panel) = tool {
            self.prepare_inspector(panel, 0);
        }
    }

    pub(super) fn schedule_tool(&mut self) {
        self.command_palette.filtered.clear();
        self.command_palette.selected = 0;
        self.tools.preview = None;
        self.tools.message = None;
        if self.tools.revision != self.document_revision {
            self.tools.snapshot = None;
        }
        self.tools.revision = self.document_revision;
        self.tools.due = match self.tools.active {
            Tool::Map => Some(Instant::now()),
            Tool::Query if !self.command_palette.query.trim().is_empty() => {
                Some(Instant::now() + Duration::from_millis(150))
            }
            _ => None,
        };
    }

    pub(super) fn filter_map_headings(&mut self) {
        let needle = self.command_palette.query.to_lowercase();
        self.command_palette.filtered = self
            .document
            .headings
            .iter()
            .enumerate()
            .filter(|(_, h)| needle.is_empty() || h.text.to_lowercase().contains(&needle))
            .map(|(index, _)| index)
            .collect();
        self.command_palette.selected = 0;
    }

    pub(crate) fn poll_tools(&mut self) -> bool {
        if self.editing_explorer()
            || (self.mode == AppMode::ConfirmSaveBeforeQuit
                && self.mode_before_dialog == AppMode::CommandPalette)
        {
            return false;
        }
        if self.mode == AppMode::Normal && !self.is_outline_popup_open() {
            self.record_heading();
        }
        if let Tool::Inspect(panel) = self.tools.active
            && self.mode == AppMode::CommandPalette
        {
            if self.tools.revision != self.document_revision {
                self.open_tool(Tool::Inspect(panel), self.command_palette.query.clone());
                return true;
            }
            return false;
        }
        if self.mode != AppMode::CommandPalette || self.tools.active == Tool::Commands {
            self.tools.active = Tool::Commands;
            self.tools.inspector = Inspector::default();
            self.tools.preview = None;
            self.tools.due = None;
            self.tools.snapshot = None;
            if self.tools.job.as_ref().is_some_and(|job| job.is_finished()) {
                self.tools.job = None;
            }
            return false;
        }
        let changed = self.tools.revision != self.document_revision;
        if changed {
            self.schedule_tool();
        }
        if let Some(job) = &self.tools.job {
            if !job.is_finished() {
                return changed;
            }
            let result = self.tools.job.take().unwrap().join();
            if self.tools.due.is_none()
                && (self.tools.active == Tool::Map || !self.command_palette.query.trim().is_empty())
            {
                self.tools.preview =
                    Some(result.unwrap_or_else(|_| Preview::Error("Preview failed".into())));
                if self.tools.active == Tool::Map {
                    self.filter_map_headings();
                    if self.command_palette.query.is_empty() {
                        let current = self.reading_heading();
                        self.command_palette.selected = current.unwrap_or(0);
                    }
                }
                return true;
            }
        }
        if self.tools.due.is_some_and(|due| Instant::now() >= due) {
            self.tools.due = None;
            let doc = self
                .tools
                .snapshot
                .get_or_insert_with(|| std::sync::Arc::new(self.document.clone()))
                .clone();
            let tool = self.tools.active;
            let input = self.command_palette.query.clone();
            let style = self.config.content.slug_style;
            match thread::Builder::new()
                .name("document-preview".into())
                .stack_size(8 * 1024 * 1024)
                .spawn(move || {
                    if tool == Tool::Map {
                        document_map(&doc)
                    } else {
                        evaluate(&doc, &input, style)
                    }
                }) {
                Ok(job) => self.tools.job = Some(job),
                Err(error) => {
                    self.tools.preview = Some(Preview::Error(error.to_string()));
                    return true;
                }
            }
        }
        changed
    }

    pub(crate) fn reading_heading(&self) -> Option<usize> {
        if self.outline_popup && !self.show_outline {
            self.heading_at_row(self.content_scroll)
        } else {
            self.selected_heading_index()
        }
    }
    pub(super) fn record_heading(&mut self) {
        if self.tools.history_revision != self.document_revision {
            self.tools.history.clear();
            self.tools.history_revision = self.document_revision;
        }
        if let Some(i) = self.reading_heading()
            && self.tools.history.first() != Some(&i)
        {
            self.tools.history.retain(|&j| j != i);
            self.tools.history.insert(0, i);
            self.tools.history.truncate(64);
        }
    }
    pub(super) fn jump_from_map(&mut self) {
        if self.tools.revision != self.document_revision {
            return;
        }
        let Some(&index) = self
            .command_palette
            .filtered
            .get(self.command_palette.selected)
        else {
            return;
        };
        self.close_command_palette();
        self.visit_heading(index);
    }
    pub(crate) fn visit_heading(&mut self, index: usize) {
        if index >= self.document.headings.len() {
            return;
        }
        self.clear_outline_search();
        if self.filter_by_todos {
            self.toggle_todo_filter();
        }
        self.go_to_heading(index);
        if self.is_outline_popup_open() {
            self.close_outline_popup(true);
        }
        self.content_scroll = 0;
    }

    pub(crate) fn query_command(&self) -> Option<String> {
        shell_command(&self.command_palette.query, &self.current_file_path)
    }

    pub(super) fn copy_query(&mut self, output: bool) {
        let Some(Preview::Query {
            lines, truncated, ..
        }) = &self.tools.preview
        else {
            return;
        };
        if self.tools.revision != self.document_revision {
            return;
        }
        let text = if output {
            if *truncated || lines.is_empty() {
                self.tools.message = Some("Narrow the query to copy complete results".into());
                return;
            }
            lines.join("\n")
        } else {
            let Some(cmd) = self.query_command() else {
                self.tools.message =
                    Some("Cannot represent this path or query in a shell command".into());
                return;
            };
            cmd
        };
        self.tools.message = Some(match self.copy_to_clipboard(&text) {
            Ok(()) if output => "Copied preview text".into(),
            Ok(()) => "Copied shell command".into(),
            Err(error) => error,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_markdown;

    #[test]
    fn map_counts_direct_blocks_without_reading_image_targets() {
        let doc = parse_markdown(
            "# A\n- [x] test\n\n~~~\n# ignored\n~~~\n## A\n![x](missing.png)\n\n| x |\n|---|\n| y |\n",
        );
        let Preview::Map { sections, .. } = document_map(&doc) else {
            unreachable!()
        };
        assert_eq!(sections.len(), 2);
        assert_eq!(
            (sections[0].length, sections[0].tasks, sections[0].code),
            (6, 1, 1)
        );
        assert_eq!(
            (sections[1].line, sections[1].images, sections[1].tables),
            (7, 1, 1)
        );
    }

    #[test]
    fn cli_quotes_both_operands_and_does_not_include_controls() {
        assert_eq!(
            shell_command(".h | contains(\"it's\")", std::path::Path::new("a'b.md")).unwrap(),
            r#"treemd --query='.h | contains("it'\''s")' -- 'a'\''b.md'"#
        );
        assert!(shell_command(".h", std::path::Path::new("a\nb")).is_none());
        assert!(
            shell_command(".h", std::path::Path::new("<stdin>"))
                .unwrap()
                .ends_with("-- '-'")
        );
    }

    #[test]
    fn preview_stops_after_five_hundred_lines() {
        let doc = parse_markdown(&"# Test\n".repeat(502));
        let Preview::Query {
            count,
            lines,
            truncated,
        } = evaluate(&doc, ".h", Default::default())
        else {
            unreachable!()
        };
        assert_eq!((count, lines.len(), truncated), (502, 500, true));
    }
}
