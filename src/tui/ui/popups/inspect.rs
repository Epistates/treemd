use super::*;
use crate::tui::ui::util::truncate_with_ellipsis as clip;
use crate::tui::{app::Panel, interactive::ElementType, terminal_compat::ColorMode};
use ratatui::{buffer::Buffer, style::Color, widgets::Widget};

/// Two vertical samples per terminal cell, in a viewport centered on the image.
struct Picture<'a> {
    pixels: &'a image::RgbaImage,
    mode: ColorMode,
    background: Color,
}
impl Widget for Picture<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        if area.is_empty() {
            return;
        }
        let (w, h) = self.pixels.dimensions();
        let (cols, rows) = (area.width as f32, area.height as f32 * 2.);
        let scale = (cols / w as f32).min(rows / h as f32);
        let sample = |x: f32, y: f32| {
            let x = (x + 0.5 - cols / 2.) / scale + w as f32 / 2.;
            let y = (y + 0.5 - rows / 2.) / scale + h as f32 / 2.;
            if x < 0. || y < 0. || x >= w as f32 || y >= h as f32 {
                return self.background;
            }
            let [r, g, b, a] = self.pixels.get_pixel(x as u32, y as u32).0;
            if a < 128 {
                return self.background;
            }
            let c = Color::Rgb(r, g, b);
            if self.mode == ColorMode::Indexed256 {
                crate::tui::theme::rgb_to_256(c)
            } else {
                c
            }
        };
        for y in 0..area.height {
            for x in 0..area.width {
                let top = sample(x as f32, 2. * y as f32);
                let bottom = sample(x as f32, 2. * y as f32 + 1.);
                let cell = &mut buf[(area.x + x, area.y + y)];
                if self.mode == ColorMode::Mono {
                    let shade = match top {
                        Color::Rgb(r, g, b) => (r as usize + g as usize + b as usize) / 154,
                        _ => 0,
                    };
                    cell.set_char([' ', '░', '▒', '▓', '█'][shade]);
                } else {
                    cell.set_char('▀').set_fg(top).set_bg(bottom);
                }
            }
        }
    }
}

fn gallery(
    frame: &mut Frame,
    app: &App,
    targets: &mut Targets,
    area: Rect,
    first: usize,
    step: u16,
) -> Option<Rect> {
    let t = &app.theme;
    let p = &app.command_palette;
    let v = &app.tools.inspector;
    let [rail, preview] =
        Layout::horizontal([Constraint::Percentage(30), Constraint::Min(1)]).areas(area);
    let thumb = |i: usize| {
        let ElementType::Image { src, alt, .. } =
            &app.interactive_state.elements.get(i)?.element_type
        else {
            return None;
        };
        let image = app
            .images_enabled
            .then(|| app.resolve_image_path(src).ok())
            .flatten()
            .and_then(|path| app.thumbnails.get(&path));
        Some((src, alt, image))
    };
    let picture = |pixels| Picture {
        pixels,
        mode: app.color_mode,
        background: t.modal_bg(),
    };
    for (n, &idx) in p
        .filtered
        .iter()
        .enumerate()
        .skip(first)
        .take((rail.height / step) as usize)
    {
        let Some((src, alt, image)) = thumb(idx) else {
            continue;
        };
        let row = Rect::new(rail.x, rail.y + (n - first) as u16 * step, rail.width, step);
        let [tile, label] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(row);
        if let Some(image) = image {
            frame.render_widget(picture(&image.pixels), tile);
        }
        let name = if alt.is_empty() { src } else { alt };
        frame.render_widget(
            Paragraph::new(clip(&format!(" {}  {name}", n + 1), label.width as usize)).style(
                if n == p.selected {
                    t.chip_style(t.heading_2)
                } else {
                    t.modal_style()
                },
            ),
            label,
        );
        targets.add(row, Target::Row(n));
    }
    if let Some((src, alt, image)) = p.filtered.get(p.selected).and_then(|&i| thumb(i)) {
        let [canvas, description, path] = Layout::vertical([
            Constraint::Min(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(preview);
        let meta = if let Some(image) = image {
            targets.add(canvas, Target::Row(p.selected));
            if app.picker.is_none() {
                frame.render_widget(picture(&image.pixels), canvas);
            } else if app.gallery_preview.viewer.state.is_none() {
                frame.render_widget(popup_note(t, "Loading preview…"), canvas);
            }
            format!(
                "{} × {} px   {}×   {alt}",
                image.size.0,
                image.size.1,
                1 << v.zoom
            )
        } else {
            frame.render_widget(
                popup_note(
                    t,
                    if app.images_enabled {
                        "Preview unavailable or loading"
                    } else {
                        "Images disabled"
                    },
                ),
                canvas,
            );
            alt.clone()
        };
        frame.render_widget(Paragraph::new(meta).centered(), description);
        frame.render_widget(popup_note(t, clip(src, path.width as usize)), path);
        return image.map(|_| canvas);
    }
    None
}

/// Emphasize the differing portion without splitting a multibyte character.
fn change_line<'a>(t: &Theme, text: &'a str, other: &str, color: Color) -> Line<'a> {
    let shared = |a: char, b: char| (a == b).then_some(a.len_utf8());
    let prefix: usize = text
        .chars()
        .zip(other.chars())
        .map_while(|(a, b)| shared(a, b))
        .sum();
    let suffix: usize = text[prefix..]
        .chars()
        .rev()
        .zip(other[prefix..].chars().rev())
        .map_while(|(a, b)| shared(a, b))
        .sum();
    let end = text.len() - suffix;
    Line::from(vec![
        Span::raw(&text[..prefix]),
        Span::styled(&text[prefix..end], t.chip_style(color)),
        Span::raw(&text[end..]),
    ])
}

fn destination(app: &App, link: &crate::parser::Link) -> String {
    use crate::parser::LinkTarget::*;
    match &link.target {
        Anchor(name) => app
            .anchor_index(name)
            .map(|i| {
                let h = &app.document.headings[i];
                let excerpt = app.document.content[h.offset..]
                    .lines()
                    .skip(1)
                    .take(6)
                    .find(|l| !l.trim().is_empty())
                    .unwrap_or("");
                format!("§ {}  ·  {excerpt}", h.text)
            })
            .unwrap_or_else(|| "Unknown heading".into()),
        External(url) if crate::tui::app::is_openable_url(url) => {
            "External URL · opens in your browser".into()
        }
        External(_) => "Unsupported URL scheme".into(),
        WikiLink { .. } => "Wiki link · resolve on open".into(),
        RelativeFile { .. } => "Relative file · resolve on open".into(),
    }
}

pub(super) fn render(frame: &mut Frame, app: &mut App, targets: &mut Targets, panel: Panel) {
    use Panel::*;
    let t = &app.theme;
    let p = &app.command_palette;
    let v = &app.tools.inspector;
    let total = p.filtered.len();
    let inline = app.inline_table_rows().and_then(|(start, end)| {
        let mut pane = targets.area(Target::Text)?;
        // Expanded details indent their children by two columns.
        if v.elements
            .get(v.block)
            .and_then(|&i| app.interactive_state.elements.get(i))
            .is_some_and(|e| e.id.sub_idx.is_some())
        {
            pane.x = pane.x.saturating_add(2);
            pane.width = pane.width.saturating_sub(2);
        }
        let offset = start
            .saturating_sub(app.content_scroll)
            .min(pane.height as usize) as u16;
        let height = (end - start).min((pane.height - offset) as usize) as u16;
        (height >= 4 && pane.width >= 12)
            .then(|| Rect::new(pane.x + 1, pane.y + offset, pane.width - 2, height))
    });
    let mut area = inline.unwrap_or_else(|| popup_area(frame.area(), 90, 76, 48, 12));
    if panel == Table && inline.is_none() {
        area = frame.area().inner(ratatui::layout::Margin::new(0, 1));
    }
    if inline.is_none() && !matches!(panel, Gallery | Table) {
        let rows = match panel {
            Diff => v.changes.len() * 2,
            Code => v.code.len(),
            History => app.tools.history.len(),
            _ => v.elements.len(),
        };
        let height = (rows + 6).max(9).min(area.height as usize) as u16;
        area.y += (area.height - height) / 2;
        area.height = height;
    }
    targets.popup(area);
    let detail = match panel {
        Code | Table if !v.elements.is_empty() => format!(
            "{} / {}   ·   {total} {}",
            v.block + 1,
            v.elements.len(),
            if panel == Code { "lines" } else { "rows" }
        ),
        Diff => format!(
            "{} pending  ·  {total} changed {}",
            app.pending_edits.len(),
            if total == 1 { "line" } else { "lines" }
        ),
        History => format!("{total} recent headings"),
        _ => format!("{total} in view"),
    };
    let [input, summary, body, info] = if inline.is_some() {
        // Clear the original borders as well as the grid. The empty
        // margins remain outside the widget for click-to-dismiss.
        let full = Rect::new(area.x - 1, area.y, area.width + 2, area.height);
        frame.render_widget(Clear, full);
        frame.render_widget(Block::new().style(t.content_style()), full);
        frame.render_widget(Block::new().style(t.modal_style()), area);
        let [bar, body, info] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(2),
            Constraint::Length(1),
        ])
        .areas(area);
        let details = format!(
            " {}/{} rows · col {}/{} ",
            total,
            v.rows.len(),
            v.column + 1,
            v.headers.len()
        );
        let width = if bar.width as usize >= details.len() + 14 {
            details.chars().count() as u16
        } else {
            0
        };
        let [input, stats] =
            Layout::horizontal([Constraint::Min(1), Constraint::Length(width)]).areas(bar);
        frame.render_widget(Span::styled(details, t.chip_style(t.heading_1)), stats);
        [input, Rect::default(), body, info]
    } else {
        let inner = popup_frame(frame, t, area, popup_title(t, panel.title(), Some(detail)));
        Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(1),
        ])
        .areas(inner)
    };
    if panel == Table && !app.editing_explorer() {
        targets.add(
            input,
            Target::Hint(crate::keybindings::Action::EnterSearchMode),
        );
    }
    let typing = panel != Table || v.filtering;
    popup_input(
        frame,
        t,
        input,
        if typing { "Find  " } else { "/ Filter  " },
        &p.query,
        typing,
    );
    if body.is_empty() {
        return;
    }
    let accent = Style::default().fg(t.modal_key_fg());
    let muted = Style::default().fg(t.modal_description());
    let current = p.filtered.get(p.selected).copied();
    let subtitle = match panel {
        Tasks => {
            let done = v
                .elements
                .iter()
                .filter(|&&i| {
                    matches!(
                        app.interactive_state
                            .elements
                            .get(i)
                            .map(|e| &e.element_type),
                        Some(ElementType::Checkbox { checked: true, .. })
                    )
                })
                .count();
            let len = v.elements.len();
            let fill = done * 18 / len.max(1);
            format!(
                "{}{}  {done}/{len} done  ·  {} open",
                "━".repeat(fill),
                "·".repeat(18 - fill),
                len - done
            )
        }
        Code => {
            "  Drag text or line numbers   Shift+arrows select   ← → pan   PgUp/PgDn blocks".into()
        }
        Table if v.headers.is_empty() => String::new(),
        Table => format!(
            "Column {} / {}   ·   y cell   Y row   r Markdown   PgUp/PgDn tables",
            v.column + 1,
            v.headers.len()
        ),
        Gallery => "← → zoom   ·   ↑ ↓ browse".into(),
        Links => current
            .and_then(|i| app.interactive_state.elements.get(i))
            .and_then(|e| {
                if let ElementType::Link { link, .. } = &e.element_type {
                    Some(destination(app, link))
                } else {
                    None
                }
            })
            .unwrap_or_default(),
        Diff => "− saved   + pending    ·    ← → pan    Ctrl+S save all".into(),
        History => "Most recent first   ·   current document".into(),
    };
    let mut line = Line::default();
    if panel == Code {
        let lang = if v.language.is_empty() {
            "text"
        } else {
            &v.language
        };
        line.push_span(Span::styled(format!(" {lang} "), t.chip_style(t.heading_2)));
    }
    line.push_span(Span::styled(
        clip(&subtitle, summary.width as usize),
        accent,
    ));
    frame.render_widget(line, summary);
    let mut canvas = None;
    let mut note = String::new();
    let step = match panel {
        Gallery => body.height.min(4),
        Diff => body.height.min(2),
        _ => 1,
    };
    let count = if panel == Table {
        table_explorer::capacity(body)
    } else {
        (body.height / step) as usize
    };
    let first = p
        .selected
        .saturating_sub(count / 2)
        .min(total.saturating_sub(count));
    let first = if panel == Code {
        targets.add(body, Target::CodeBody);
        v.code_top(p.selected, count, total, first)
    } else {
        first
    };
    if panel == Table && !v.headers.is_empty() {
        frame.render_widget(
            table_explorer::TableExplorer {
                view: v,
                hover: app.hover_cell,
                palette: p,
                theme: t,
                targets,
                first,
            },
            body,
        );
        if let Some(cursor) = current {
            let value = if app.editing_explorer() && app.cell_edit_row > 0 {
                &app.cell_edit_value
            } else {
                v.rows[cursor].get(v.column).map_or("", String::as_str)
            };
            note = format!(
                "Row {}   ·   {}   ·   {value}",
                cursor + 1,
                v.headers[v.column]
            );
            if inline.is_none() {
                popup_scrollbar(frame, t, area, total, count, first);
            }
        } else {
            note = if p.query.is_empty() {
                "No data rows"
            } else {
                "No matches"
            }
            .into();
        }
    } else if let Some(cursor) = current {
        match panel {
            Gallery => canvas = gallery(frame, app, targets, body, first, step),
            _ => {
                for (n, &i) in p.filtered.iter().enumerate().skip(first).take(count) {
                    let selected = n == p.selected;
                    let row =
                        Rect::new(body.x, body.y + (n - first) as u16 * step, body.width, step);
                    targets.add(row, Target::Row(n));
                    let mark = if selected { "▶ " } else { "  " };
                    let item = app
                        .interactive_state
                        .elements
                        .get(i)
                        .map(|e| &e.element_type);
                    let line = match panel {
                        Code => {
                            let range = v.range(cursor);
                            let style = if range.contains(&i) {
                                t.chip_style(t.heading_2)
                            } else {
                                muted
                            };
                            let [num, text] =
                                Layout::horizontal([Constraint::Length(7), Constraint::Min(0)])
                                    .areas(row);
                            frame.render_widget(
                                Paragraph::new(format!("{mark}{:>4} ", i + 1)).style(style),
                                num,
                            );
                            if let Some(code) = v.colored.get(i) {
                                frame.render_widget(
                                    Paragraph::new(code.clone()).scroll((0, v.offset)),
                                    text,
                                );
                            }
                            if v.mark.is_some() && range.contains(&i) {
                                let cols = v.code_columns(i);
                                let visible = |x: usize| {
                                    x.saturating_sub(v.offset as usize).min(text.width as usize)
                                        as u16
                                };
                                let x = visible(cols.start);
                                let width = visible(cols.end).saturating_sub(x);
                                if width > 0 {
                                    frame.buffer_mut().set_style(
                                        Rect::new(text.x + x, text.y, width, 1),
                                        // The normal selection background can match the
                                        // inspector surface. Use the gutter contrast here.
                                        t.chip_style(t.heading_2).remove_modifier(Modifier::BOLD),
                                    );
                                }
                            }
                            note = format!(
                                "Lines {}–{}   ·   {} selected",
                                range.start() + 1,
                                range.end() + 1,
                                range.end() - range.start() + 1
                            );
                            continue;
                        }
                        Diff => {
                            let Some((line, a, b)) = v.changes.get(i) else {
                                continue;
                            };
                            for (j, (sign, text, color)) in
                                [("−", a, t.heading_5), ("+", b, t.heading_3)]
                                    .into_iter()
                                    .take(step as usize)
                                    .enumerate()
                            {
                                let [num, source] = Layout::horizontal([
                                    Constraint::Length(10),
                                    Constraint::Min(0),
                                ])
                                .areas(Rect::new(row.x, row.y + j as u16, row.width, 1));
                                frame.render_widget(
                                    Paragraph::new(format!("{mark}{line:>5} {sign} ")).style(
                                        if selected {
                                            t.chip_style(t.heading_2)
                                        } else {
                                            muted
                                        },
                                    ),
                                    num,
                                );
                                frame.render_widget(
                                    Paragraph::new(change_line(
                                        t,
                                        text,
                                        if j == 0 { b } else { a },
                                        color,
                                    ))
                                    .scroll((0, v.offset)),
                                    source,
                                );
                            }
                            note = "Esc returns to the document with edits still pending".into();
                            continue;
                        }
                        Tasks => {
                            if let Some(ElementType::Checkbox {
                                content, checked, ..
                            }) = item
                            {
                                note = "Toggling writes this task immediately".into();
                                format!("{}   {content}", if *checked { "✓" } else { "○" })
                            } else {
                                continue;
                            }
                        }
                        Links => {
                            if let Some(ElementType::Link { link, .. }) = item {
                                let target = link.target.as_str();
                                if selected {
                                    note = target.clone();
                                }
                                format!(
                                    "{}   →   {target}",
                                    clip(&link.text, body.width as usize / 3)
                                )
                            } else {
                                continue;
                            }
                        }
                        History => {
                            if let Some(h) = app.document.headings.get(i) {
                                format!("H{}   {}", h.level, h.text)
                            } else {
                                continue;
                            }
                        }
                        _ => continue,
                    };
                    let style = if selected {
                        t.chip_style(t.heading_2)
                    } else if matches!(item, Some(ElementType::Checkbox { checked: true, .. }))
                        && panel == Tasks
                    {
                        muted
                    } else {
                        t.modal_style()
                    };
                    let [marker, content] =
                        Layout::horizontal([Constraint::Length(2), Constraint::Min(0)]).areas(row);
                    frame.render_widget(Paragraph::new(mark).style(style), marker);
                    frame.render_widget(
                        Paragraph::new(line).style(style).scroll((0, v.offset)),
                        content,
                    );
                }
            }
        }
        popup_scrollbar(frame, t, area, total, count, first);
    } else {
        frame.render_widget(
            popup_note(
                t,
                if !p.query.is_empty() {
                    "No matches"
                } else if panel == Diff {
                    "No pending line changes"
                } else {
                    "No items in this view"
                },
            ),
            body,
        );
    }
    let message = app.tools.message.as_ref().unwrap_or(&note);
    frame.render_widget(popup_note(t, clip(message, info.width as usize)), info);
    if let Some(area) = canvas
        && let Some(state) = &mut app.gallery_preview.viewer.state
    {
        use ratatui_image::{FilterType, Resize, StatefulImage};
        let resize = Resize::Scale(Some(FilterType::Triangle));
        let size = state.size_for(resize.clone(), area.as_size());
        let centered = Rect::new(
            area.x + (area.width - size.width) / 2,
            area.y + (area.height - size.height) / 2,
            size.width,
            size.height,
        );
        frame.render_stateful_widget(StatefulImage::new().resize(resize), centered, state);
    }
}
