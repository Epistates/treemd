//! Read-only widgets shared by the reader and its overlays.
use super::util::truncate_with_ellipsis;
use crate::tui::{
    app::{App, DocSearchState, FilePickerState, PALETTE_COMMANDS},
    content_view::ContentView,
    theme::Theme,
};
use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Padding, Paragraph, Widget, Wrap},
};

pub(super) struct SearchMarks<'a> {
    pub view: &'a ContentView,
    pub search: &'a DocSearchState,
    pub theme: &'a Theme,
}

impl Widget for SearchMarks<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let origins = &self.view.row_origin;
        if area.is_empty() || origins.is_empty() || self.search.matches.is_empty() {
            return;
        }
        // Group matches by track cell, even for a single wrapped paragraph.
        // Probe the sorted matches once per cell instead of visiting every hit.
        let mut first = 0;
        for y in 0..area.height {
            let end = ((usize::from(y) + 1) * origins.len()).div_ceil(usize::from(area.height));
            let after = origins
                .get(end)
                .map_or(self.search.matches.len(), |&origin| {
                    self.search
                        .matches
                        .partition_point(|m| (m.line, m.col_start) < origin)
                });
            if after > first {
                let current = self
                    .search
                    .current_idx
                    .is_some_and(|i| (first..after).contains(&i));
                let (symbol, style) = if current {
                    ("◆", self.theme.search_current_style())
                } else {
                    ("•", self.theme.search_match_style())
                };
                buf[(area.x, area.y + y)]
                    .set_symbol(symbol)
                    .set_style(style);
            }
            first = after;
        }
    }
}

pub(super) struct FileOutline<'a> {
    pub picker: &'a FilePickerState,
    pub theme: &'a Theme,
}

impl Widget for FileOutline<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let dim = Style::default().fg(self.theme.modal_description());
        let accent = Style::default().fg(self.theme.modal_key_fg());
        let block = Block::default()
            .borders(Borders::LEFT)
            .border_style(dim)
            .padding(Padding::left(2));
        let inner = block.inner(area);
        block.render(area, buf);
        use crate::tui::preview::Contents;
        let contents = self
            .picker
            .selected_path()
            .and_then(|path| self.picker.preview.get(path));
        let outline = match contents {
            Some(Contents::Document(outline)) => outline,
            Some(Contents::Folder { names, partial }) => {
                let detail = if *partial {
                    "first 512 entries".to_owned()
                } else {
                    format!("{} items", names.len())
                };
                let mut rows = vec![
                    Line::from(vec![
                        Span::styled("Folder  ", accent.add_modifier(Modifier::BOLD)),
                        Span::styled(detail, dim),
                    ]),
                    Line::default(),
                ];
                let capacity = usize::from(inner.height).saturating_sub(2);
                let shown = capacity.saturating_sub(usize::from(names.len() > capacity));
                for name in names.iter().take(shown) {
                    let style = if name.ends_with('/') {
                        accent
                    } else {
                        self.theme.modal_style()
                    };
                    rows.push(Line::styled(
                        truncate_with_ellipsis(name, usize::from(inner.width)),
                        style,
                    ));
                }
                if names.len() > shown {
                    rows.push(Line::styled(format!("… {} more", names.len() - shown), dim));
                }
                Paragraph::new(rows).render(inner, buf);
                return;
            }
            result => {
                let note = if result.is_some() {
                    "Preview unavailable"
                } else {
                    "Reading preview…"
                };
                Paragraph::new(note).style(dim).render(inner, buf);
                return;
            }
        };
        let total = outline.headings.len();
        let detail = if outline.partial {
            "first 128 KiB".to_owned()
        } else {
            format!("{} lines", outline.lines)
        };
        let mut rows = vec![
            Line::from(vec![
                Span::styled("Outline  ", accent.add_modifier(Modifier::BOLD)),
                Span::styled(format!("{total} · {detail}"), dim),
            ]),
            Line::default(),
        ];
        let capacity = usize::from(inner.height).saturating_sub(2);
        let shown = capacity.saturating_sub(usize::from(total > capacity));
        let base = outline.headings.iter().map(|h| h.1).min().unwrap_or(1);
        let digits = outline.lines.to_string().len();
        for (line, level, text) in outline.headings.iter().take(shown) {
            let indent = "  ".repeat(level.saturating_sub(base));
            let prefix = format!("{line:>digits$}  {indent}");
            let room = usize::from(inner.width).saturating_sub(prefix.len());
            rows.push(Line::from(vec![
                Span::styled(prefix, dim),
                Span::styled(
                    truncate_with_ellipsis(text, room),
                    Style::default().fg(self.theme.heading_color(*level)),
                ),
            ]));
        }
        if total == 0 {
            rows.push(Line::styled("No headings", dim));
        } else if total > shown {
            rows.push(Line::styled(format!("… {} more", total - shown), dim));
        }
        Paragraph::new(rows).render(inner, buf);
    }
}

pub(super) struct CommandHint<'a>(pub &'a App);

impl Widget for CommandHint<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let app = self.0;
        let palette = &app.command_palette;
        let Some(&index) = palette.filtered.get(palette.selected) else {
            return;
        };
        let command = &PALETTE_COMMANDS[index];
        let accent = Style::default()
            .fg(app.theme.modal_key_fg())
            .add_modifier(Modifier::BOLD);
        let dim = Style::default().fg(app.theme.modal_description());
        let mut hints = vec![Span::styled(command.example(&palette.query), accent)];
        if let Some(key) = command.shortcut(&app.keybindings) {
            hints.push(Span::styled("   Normal  ", dim));
            hints.push(Span::styled(key, accent));
        }
        Paragraph::new(vec![
            Line::from(hints),
            Line::styled(command.description, dim),
        ])
        .wrap(Wrap { trim: true })
        .render(area, buf);
    }
}
