//! A horizontally windowed Markdown table. The viewport uses display cells,
//! the cursor uses filtered positions, and the gutter always shows source rows.
use super::util::terminal_width;
use super::{Line, Modifier, Rect, Span, Target, Targets, Theme};
use crate::parser::output::Alignment as Markdown;
use crate::tui::app::{CommandPaletteState, Inspector};
use crate::tui::content_view::TableGrid;
const MIN_COL_WIDTH: usize = 3;
/// Fit columns into `budget` by capping the widest ones, not by scaling all.
///
/// Scaling every column by the same ratio takes the same *fraction* from each,
/// which in cell terms means a 4-wide column loses almost nothing in absolute
/// space while being crushed past readability, and a 75-wide column keeps most
/// of its surplus. A two-character `ID` header ends up stacked vertically next
/// to a `Description` column that is still 64 cells wide.
///
/// Instead, find the largest cap where trimming every column to it fits, which
/// takes space only from columns above the cap. Narrow columns are untouched
/// until every wider one has come down to their size.
///
/// Returns the cap the widest columns were cut to, or `None` when the table
/// fits as it is.
pub(super) fn fit_columns_to_budget(col_widths: &mut [usize], budget: usize) -> Option<usize> {
    if col_widths.is_empty() || col_widths.iter().sum::<usize>() <= budget {
        return None;
    }

    let capped_total = |cap: usize, w: &[usize]| -> usize {
        w.iter().map(|x| (*x).min(cap).max(MIN_COL_WIDTH)).sum()
    };

    // Largest cap that fits. If even an all-minimum table is too wide there is
    // nothing to find, and every column lands on the floor below.
    let mut lo = MIN_COL_WIDTH;
    let mut hi = col_widths.iter().copied().max().unwrap_or(MIN_COL_WIDTH);
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        if capped_total(mid, col_widths) <= budget {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }

    for width in col_widths.iter_mut() {
        *width = (*width).min(lo).max(MIN_COL_WIDTH);
    }

    // An integral cap usually leaves a few cells over. Hand them back one each
    // to the columns that were actually clipped, so the space goes where
    // content was lost rather than padding a column that already fits.
    let mut slack = budget.saturating_sub(col_widths.iter().sum::<usize>());
    let clipped: Vec<usize> = col_widths
        .iter()
        .enumerate()
        .filter(|(_, w)| **w == lo)
        .map(|(i, _)| i)
        .collect();
    for idx in clipped {
        if slack == 0 {
            break;
        }
        col_widths[idx] += 1;
        slack -= 1;
    }
    Some(lo)
}
use crate::tui::ui::util::{highlight_search_matches, truncate_with_ellipsis};
use ratatui::{buffer::Buffer, widgets::Widget};

pub(crate) struct TableExplorer<'a> {
    pub view: &'a Inspector,
    pub palette: &'a CommandPaletteState,
    pub theme: &'a Theme,
    pub targets: &'a mut Targets,
    pub first: usize,
    pub hover: Option<(usize, usize)>,
}

pub(crate) fn capacity(area: Rect) -> usize {
    // Drop the header rule before sacrificing the last data row.
    area.height
        .saturating_sub(if area.height >= 3 { 2 } else { 1 }) as usize
}

/// Reserve the first column whenever two readable columns fit. Only size
/// visible columns, even for very wide machine-generated tables.
fn columns(widths: &[usize], active: usize, budget: usize) -> Vec<(usize, usize)> {
    if budget == 0 || widths.is_empty() {
        return Vec::new();
    }
    const MIN: usize = 8;
    let count = ((budget + 1) / (MIN + 1)).clamp(1, widths.len());
    let active = active.min(widths.len() - 1);
    if count == 1 {
        return vec![(active, budget)];
    }
    let start = active
        .saturating_sub(count - 2)
        .clamp(1, widths.len() - count + 1);
    let indices = std::iter::once(0).chain(start..start + count - 1);
    let mut sizes: Vec<_> = indices.clone().map(|i| widths[i].max(MIN)).collect();
    let available = budget - (count - 1);
    fit_columns_to_budget(&mut sizes, available);
    let spare = available - sizes.iter().sum::<usize>();
    for (i, width) in sizes.iter_mut().enumerate() {
        *width += spare / count + usize::from(i < spare % count);
    }
    indices.zip(sizes).collect()
}

/// The same row layout is used in the cached document and the live widget.
/// Only the live widget has a cursor, filtered row indices and a sort order.
struct Grid<'a> {
    theme: &'a Theme,
    headers: &'a [String],
    alignment: &'a [Markdown],
    columns: Vec<(usize, usize)>,
    gutter: usize,
    active: Option<usize>,
    sort: Option<(usize, bool)>,
    hover: Option<(usize, usize)>,
    query: &'a str,
}

pub(crate) fn measure(headers: &[String], rows: &[Vec<String>]) -> Vec<usize> {
    let mut widths: Vec<_> = headers.iter().map(|h| terminal_width(h) + 3).collect();
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(terminal_width(cell) + 2);
        }
    }
    widths
}

impl<'a> Grid<'a> {
    fn new(
        theme: &'a Theme,
        headers: &'a [String],
        alignment: &'a [Markdown],
        widths: &[usize],
        len: usize,
        width: usize,
        active: Option<usize>,
    ) -> Self {
        let gutter = len.to_string().len() + 3;
        let gutter = if width >= gutter + 8 { gutter } else { 0 };
        Self {
            theme,
            headers,
            alignment,
            columns: columns(widths, active.unwrap_or(0), width - gutter),
            gutter,
            active,
            sort: None,
            hover: None,
            query: "",
        }
    }

    fn cells(&self) -> impl Iterator<Item = (usize, std::ops::Range<usize>)> + '_ {
        self.columns.iter().scan(self.gutter, |x, &(col, w)| {
            let r = *x..*x + w;
            *x = r.end + 1;
            Some((col, r))
        })
    }

    fn line(&self, kind: Row<'_>) -> Line<'static> {
        let t = self.theme;
        let base = t.modal_style();
        let muted = base.fg(t.modal_description());
        let header = base.fg(t.heading_2).add_modifier(Modifier::BOLD);
        let mut line = Line::default();
        if self.gutter > 0 {
            let width = self.gutter - 1;
            let (label, style) = match kind {
                Row::Header => (format!("{:<width$}", " #"), muted),
                Row::Rule => ("─".repeat(width), muted),
                Row::Data {
                    source, selected, ..
                } => {
                    let mark = if selected { "›" } else { " " };
                    (
                        format!("{mark}{:>w$}", source + 1, w = width - 1),
                        if selected { header } else { muted },
                    )
                }
            };
            line.push_span(Span::styled(label, style));
        }
        for (slot, &(col, width)) in self.columns.iter().enumerate() {
            if slot > 0 || self.gutter > 0 {
                let divider = match (kind, slot) {
                    (Row::Rule, 1) => "╫",
                    (Row::Rule, _) => "┼",
                    (Row::Header, 1) if col > 1 => "‹",
                    (_, 1) => "║",
                    _ => "│",
                };
                line.push_span(Span::styled(divider, muted));
            }
            let focused = self.active == Some(col);
            match kind {
                Row::Rule => line.push_span(Span::styled("─".repeat(width), muted)),
                Row::Header => {
                    let style = if focused {
                        t.chip_style(t.heading_1)
                    } else if self.hover.is_some_and(|(_, c)| c == col) {
                        header.add_modifier(Modifier::UNDERLINED)
                    } else {
                        header
                    };
                    let arrow = match self.sort {
                        Some((c, true)) if c == col => "▼ ",
                        Some((c, false)) if c == col => "▲ ",
                        _ => " ",
                    };
                    let more = slot + 1 == self.columns.len() && col + 1 < self.headers.len();
                    let text = if width < 3 {
                        truncate_with_ellipsis(&self.headers[col], width)
                    } else {
                        format!(
                            "{arrow}{}",
                            truncate_with_ellipsis(
                                &self.headers[col],
                                width - 1 - arrow.chars().count()
                            )
                        )
                    };
                    let spare = width.saturating_sub(terminal_width(&text));
                    let end = if more && spare > 0 { "›" } else { "" };
                    line.push_span(Span::styled(
                        format!("{text}{}{end}", " ".repeat(spare - terminal_width(end))),
                        style,
                    ))
                }
                Row::Data {
                    cells,
                    index,
                    selected,
                    ..
                } => {
                    let style = match (selected, focused) {
                        (true, true) => t.chip_style(t.heading_2),
                        (true, _) => base.fg(t.heading_1).add_modifier(Modifier::BOLD),
                        _ if self.hover.is_some_and(|(r, c)| r == index || c == col) => {
                            base.bg(t.inline_code_bg).fg(t.heading_2)
                        }
                        _ => base,
                    };
                    let padding = usize::from(width >= 3);
                    let value = cells.get(col).map_or("", String::as_str);
                    let text = truncate_with_ellipsis(value, width - 2 * padding);
                    let value = if padding > 0 {
                        super::util::align_text(
                            &text,
                            width,
                            self.alignment.get(col).unwrap_or(&Markdown::None),
                        )
                    } else {
                        format!("{text}{}", " ".repeat(width - terminal_width(&text)))
                    };
                    line.spans.extend(highlight_search_matches(
                        &value,
                        self.query,
                        style,
                        style.add_modifier(Modifier::UNDERLINED),
                    ));
                }
            }
        }
        line
    }
}

#[derive(Clone, Copy)]
enum Row<'a> {
    Header,
    Rule,
    Data {
        cells: &'a [String],
        source: usize,
        index: usize,
        selected: bool,
    },
}

pub(super) fn document_table(
    headers: &[String],
    alignment: &[Markdown],
    rows: &[Vec<String>],
    theme: &Theme,
    width: Option<u16>,
    focused: bool,
) -> (Vec<Line<'static>>, TableGrid) {
    let width = usize::from(width.unwrap_or(80)).saturating_sub(2);
    let grid = Grid::new(
        theme,
        headers,
        alignment,
        &measure(headers, rows),
        rows.len(),
        width,
        None,
    );
    let mut hit = TableGrid {
        cols: grid.cells().map(|(_, r)| r.start + 1..r.end + 1).collect(),
        rows: Vec::new(),
    };
    hit.rows.push(1..2);
    let mut lines = Vec::with_capacity(rows.len() + 4);
    let label = format!(" {} rows · {} columns ", rows.len(), headers.len());
    let stats = if width >= label.len() + 14 {
        label.as_str()
    } else {
        ""
    };
    let space = width - stats.len();
    let filter = truncate_with_ellipsis("/ Filter", space);
    let bar = if focused {
        theme.chip_style(theme.heading_1)
    } else {
        theme.modal_style().fg(theme.heading_2)
    };
    lines.push(Line::from(vec![
        Span::raw(" "),
        Span::styled(format!("{filter:<space$}"), bar),
        Span::styled(stats.to_owned(), theme.chip_style(theme.heading_1)),
    ]));
    let inset = |mut line: Line<'static>| {
        line.spans.insert(0, Span::raw(" "));
        line
    };
    lines.push(inset(grid.line(Row::Header)));
    lines.push(inset(grid.line(Row::Rule)));
    for (source, cells) in rows.iter().enumerate() {
        hit.rows.push(lines.len()..lines.len() + 1);
        lines.push(inset(grid.line(Row::Data {
            cells,
            source,
            index: source,
            selected: false,
        })));
    }
    lines.push(if focused {
        Line::styled(
            truncate_with_ellipsis("  Enter  navigate cells", width),
            theme.modal_style(),
        )
    } else {
        Line::default()
    });
    (lines, hit)
}

impl Widget for TableExplorer<'_> {
    fn render(self, area: Rect, buf: &mut Buffer) {
        let area = area.intersection(buf.area);
        if area.is_empty() {
            return;
        }
        let Self {
            view: v,
            palette: p,
            theme,
            targets,
            first,
            hover,
        } = self;
        let mut grid = Grid::new(
            theme,
            &v.headers,
            &v.alignments,
            &v.widths,
            v.rows.len(),
            area.width as usize,
            Some(v.column),
        );
        grid.sort = v.sort;
        grid.hover = hover;
        grid.query = &p.query;
        let count = capacity(area);
        let top = area.bottom() - count as u16;
        let row = |y| Rect::new(area.x, y, area.width, 1);
        grid.line(Row::Header).render(row(area.y), buf);
        if area.height >= 3 {
            grid.line(Row::Rule).render(row(area.y + 1), buf);
        }
        let cell =
            |y, r: std::ops::Range<usize>| Rect::new(area.x + r.start as u16, y, r.len() as u16, 1);
        for (col, r) in grid.cells() {
            targets.add(cell(area.y, r), Target::Sort(col));
        }
        for (index, &source) in p.filtered.iter().enumerate().skip(first).take(count) {
            let Some(cells) = v.rows.get(source) else {
                continue;
            };
            let y = top + (index - first) as u16;
            grid.line(Row::Data {
                cells,
                source,
                index,
                selected: index == p.selected,
            })
            .render(row(y), buf);
            if grid.gutter > 0 {
                targets.add(cell(y, 0..grid.gutter - 1), Target::Cell(index, v.column));
            }
            for (col, r) in grid.cells() {
                targets.add(cell(y, r), Target::Cell(index, col));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn viewport_keeps_the_cursor_and_fits_exactly() {
        let widths = [3, 1000, 12, 8, 15, 25, 8, 300];
        for width in 1..180 {
            for active in 0..widths.len() {
                let cols = columns(&widths, active, width);
                assert!(cols.iter().any(|&(i, _)| i == active));
                assert_eq!(
                    cols.iter().map(|&(_, w)| w).sum::<usize>() + cols.len() - 1,
                    width
                );
                if cols.len() > 1 {
                    assert_eq!(cols[0].0, 0);
                    assert!(cols.iter().all(|&(_, w)| w >= 8));
                }
            }
        }
    }

    #[test]
    fn reading_rows_and_live_targets_share_column_boundaries() {
        let theme = Theme::from_name(crate::tui::theme::ThemeName::OceanDark);
        let headers: Vec<_> = ["ID", "都市", "Amount", "Details", "Notes"]
            .map(String::from)
            .into();
        let rows = vec![vec![
            "abc".into(),
            "大阪".into(),
            "23".into(),
            "ｶﾞ".into(),
            "long ".repeat(30),
        ]];
        let alignments = vec![Markdown::Left, Markdown::Center, Markdown::Right];
        let mut view = Inspector {
            widths: measure(&headers, &rows),
            headers,
            rows,
            alignments,
            ..Default::default()
        };
        let p = CommandPaletteState {
            filtered: vec![0],
            ..Default::default()
        };
        for width in 12..120 {
            let (lines, hit) = document_table(
                &view.headers,
                &view.alignments,
                &view.rows,
                &theme,
                Some(width),
                false,
            );
            assert_eq!(lines.len(), 5);
            for line in &lines[1..4] {
                assert_eq!(terminal_width(&line.to_string()), width as usize - 1);
            }
            for (column, range) in hit.cols.iter().enumerate() {
                let mut buf = Buffer::empty(Rect::new(1, 1, width - 2, 3));
                let mut targets = Targets::default();
                let area = buf.area;
                view.column = column;
                TableExplorer {
                    view: &view,
                    palette: &p,
                    theme: &theme,
                    targets: &mut targets,
                    first: 0,
                    hover: None,
                }
                .render(area, &mut buf);
                let r = targets.area(Target::Cell(0, column)).unwrap();
                assert_eq!(r.x as usize..r.right() as usize, *range);
                assert_eq!(hit.cell_at(3, range.start), Some((1, column)));
            }
        }
    }

    #[test]
    fn narrow_widget_clips_graphemes_and_maps_hidden_columns() {
        let theme = Theme::from_name(crate::tui::theme::ThemeName::OceanDark);
        let view = Inspector {
            column: 2,
            headers: vec!["ID".into(), "Owner".into(), "Name".into()],
            widths: vec![5, 8, 20],
            rows: vec![vec![], vec!["1".into(), "x".into(), "東京東京".into()]],
            ..Default::default()
        };
        let palette = CommandPaletteState {
            filtered: vec![1],
            selected: 0,
            query: "東京".into(),
        };
        for w in 0..40 {
            for h in 0..6 {
                let mut targets = Targets::default();
                let mut buf = Buffer::empty(Rect::new(2, 2, w, h));
                let area = buf.area;
                TableExplorer {
                    view: &view,
                    palette: &palette,
                    theme: &theme,
                    targets: &mut targets,
                    first: 0,
                    hover: None,
                }
                .render(area, &mut buf);
                if w == 7 && h == 3 {
                    assert_eq!(buf[(3, 4)].symbol(), "東");
                    assert_eq!(buf[(7, 4)].symbol(), "…");
                    assert_eq!(targets.at((5, 4).into()).unwrap().1, Target::Cell(0, 2));
                    assert_eq!(targets.at((5, 2).into()).unwrap().1, Target::Sort(2));
                }
            }
        }
    }
}
