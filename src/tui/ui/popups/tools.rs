use super::*;
use crate::tui::app::{Tool, ToolPreview};
use crate::tui::ui::util::truncate_with_ellipsis;
use ratatui::widgets::Wrap;

pub(super) fn render(frame: &mut Frame, app: &App, targets: &mut Targets) {
    let theme = &app.theme;
    let mut area = popup_area(frame.area(), 86, 68, 48, 10);
    if app.tools.active == Tool::Map {
        let height =
            (app.document.headings.len() + 6).clamp(10, usize::from(area.height.max(10))) as u16;
        area.y += area.height.saturating_sub(height) / 2;
        area.height = area.height.min(height);
    }
    targets.popup(area);
    let map = app.tools.active == Tool::Map;
    let (title, prompt) = if map {
        ("Document minimap", "Find  ")
    } else {
        ("Query playground", "tql  ")
    };
    let palette = &app.command_palette;
    let detail = match &app.tools.preview {
        Some(ToolPreview::Map { sections, .. }) => {
            format!("{} / {} headings", palette.filtered.len(), sections.len())
        }
        Some(ToolPreview::Query {
            count, truncated, ..
        }) => format!(
            "{count} {}{}",
            if *count == 1 { "result" } else { "results" },
            if *truncated {
                " · limited preview"
            } else {
                ""
            }
        ),
        _ => "whole document".into(),
    };
    let inner = popup_frame(frame, theme, area, popup_title(theme, title, Some(detail)));
    let [input, body, info] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .areas(inner);
    popup_input(frame, theme, input, prompt, &palette.query, true);
    if body.is_empty() {
        return;
    }
    let muted = Style::default().fg(theme.modal_description());
    let accent = Style::default().fg(theme.modal_key_fg());
    let height = usize::from(body.height);
    let width = usize::from(body.width);
    match &app.tools.preview {
        None if !map && palette.query.trim().is_empty() => {
            let examples = [
                (".h2 | text", "Section titles"),
                (".code[rust]", "Rust examples"),
                (".link | url", "Link destinations"),
                (".h | count", "Heading count"),
            ];
            let lines: Vec<_> = examples
                .into_iter()
                .map(|(q, label)| {
                    Line::from(vec![
                        Span::styled(format!("{q:<16}"), accent),
                        Span::styled(label, muted),
                    ])
                })
                .collect();
            frame.render_widget(Paragraph::new(lines), body);
            frame.render_widget(
                popup_note(theme, "Type a query to preview the open document"),
                info,
            );
        }
        None => frame.render_widget(popup_note(theme, "Preparing preview…"), body),
        Some(ToolPreview::Error(error)) => {
            let text: String = error
                .chars()
                .filter(|&c| c == '\n' || !c.is_control())
                .collect();
            frame.render_widget(Paragraph::new(text).wrap(Wrap { trim: false }), body);
        }
        Some(ToolPreview::Query { lines, .. }) => {
            let first = palette
                .selected
                .saturating_sub(height / 2)
                .min(lines.len().saturating_sub(height));
            if lines.is_empty() {
                frame.render_widget(popup_note(theme, "No matches"), body);
            } else {
                let rows: Vec<_> = lines
                    .iter()
                    .skip(first)
                    .take(height)
                    .enumerate()
                    .map(|(row, text)| {
                        let marker = if first + row == palette.selected {
                            "▸ "
                        } else {
                            "  "
                        };
                        Line::from(vec![
                            Span::styled(marker, accent),
                            Span::raw(truncate_with_ellipsis(text, width.saturating_sub(2))),
                        ])
                    })
                    .collect();
                frame.render_widget(Paragraph::new(rows), body);
                popup_scrollbar(frame, theme, area, lines.len(), height, first);
            }
            let note = app.tools.message.clone().unwrap_or_else(|| {
                if app.has_unsaved_changes() {
                    "Preview includes edits · CLI reads the saved file".into()
                } else {
                    let command = app
                        .query_command()
                        .unwrap_or_else(|| "Command unavailable".into());
                    truncate_with_ellipsis(&command, width)
                }
            });
            frame.render_widget(popup_note(theme, note), info);
        }
        Some(ToolPreview::Map { sections, longest }) => {
            let total = palette.filtered.len();
            let Some(&selected) = palette.filtered.get(palette.selected) else {
                frame.render_widget(
                    popup_note(
                        theme,
                        if sections.is_empty() {
                            "No headings in this document"
                        } else {
                            "No matching headings"
                        },
                    ),
                    body,
                );
                return;
            };
            let first = palette
                .selected
                .saturating_sub(height / 2)
                .min(total.saturating_sub(height));
            let reading = app.reading_heading();
            let max = *longest;
            let digits = sections.last().map_or(1, |s| s.line.to_string().len());
            let bar = if width >= 48 { (width / 6).min(18) } else { 0 };
            let mut rows = Vec::new();
            for &i in palette.filtered.iter().skip(first).take(height) {
                let Some(heading) = app.document.headings.get(i) else {
                    return;
                };
                let s = &sections[i];
                let color = Style::default().fg(theme.heading_color(heading.level));
                let mut spans = vec![
                    Span::styled(if reading == Some(i) { "● " } else { "  " }, accent),
                    Span::styled(format!("{:>digits$}  ", s.line), muted),
                ];
                if bar > 0 {
                    let fill = (s.length * bar).div_ceil(max);
                    spans.push(Span::styled("━".repeat(fill), color));
                    spans.push(Span::styled(format!("{}  ", "·".repeat(bar - fill)), muted));
                    for (n, icon) in [
                        (s.code, "{}"),
                        (s.tables, "▦"),
                        (s.images, "▧"),
                        (s.tasks, "✓"),
                    ] {
                        spans.push(if n > 0 {
                            Span::styled(icon, accent)
                        } else {
                            Span::raw(" ".repeat(super::super::util::terminal_width(icon)))
                        });
                    }
                    spans.push(Span::raw("  "));
                }
                let indent = "  ".repeat(heading.level.saturating_sub(1));
                let room = width.saturating_sub(2 + spans.iter().map(Span::width).sum::<usize>());
                spans.push(Span::styled(
                    truncate_with_ellipsis(&format!("{indent}{}", heading.text), room),
                    color,
                ));
                rows.push(ListItem::new(Line::from(spans)));
            }
            let mut state = ListState::default().with_selected(Some(palette.selected - first));
            frame.render_stateful_widget(
                popup_list(theme, rows).scroll_padding(0),
                body,
                &mut state,
            );
            targets.rows(body, first, total);
            popup_scrollbar(frame, theme, area, total, height, first);
            let s = &sections[selected];
            let summary = format!(
                "{} lines   {{}} {} code   ▦ {} tables   ▧ {} images   ✓ {} tasks",
                s.length, s.code, s.tables, s.images, s.tasks
            );
            frame.render_widget(popup_note(theme, summary), info);
        }
    }
}
