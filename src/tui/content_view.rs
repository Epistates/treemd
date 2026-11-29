//! The content pane as screen rows.
//!
//! The renderer turns a section into styled lines; this wraps them to the
//! pane width once and keeps the result, so a frame only slices out the
//! visible rows. It also records where every line and block landed, which
//! is the one place anything that has to find a spot on screen (the
//! selected element, an image, a search match) looks it up.
//!
//! Before this, each frame re-rendered and re-wrapped the whole section,
//! about a second per keypress on a large document, and positions came from
//! a separate count of lines that knew nothing of wrapping, so a selection
//! below a wrapped paragraph scrolled to the wrong place and an image was
//! drawn over text.

use crate::tui::interactive::ElementId;
use ratatui::buffer::CellWidth;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

/// A section as the renderer emits it.
#[derive(Debug, Default, Clone)]
pub struct Rendered {
    pub lines: Vec<Line<'static>>,
    /// The line each top-level block starts on.
    pub block_lines: Vec<usize>,
    /// Where each interactive element was drawn, for the mouse to find it.
    pub regions: Vec<Region>,
    /// Each top-level heading drawn: its line, its level and its anchor.
    pub headings: Vec<(usize, usize, Option<String>)>,
}

/// Where the renderer drew an interactive element, in its own lines.
///
/// Elements are also counted by the interactive index, for the keyboard, but
/// a click has to land on what is on screen, so this comes from the renderer
/// itself: a table's rows once its cells have wrapped, a link's own text.
#[derive(Debug, Clone, PartialEq)]
pub struct Region {
    pub id: ElementId,
    /// The lines a click may land on.
    pub lines: Range<usize>,
    /// Which part of those lines.
    pub area: RegionArea,
    /// What a click there does.
    pub press: Press,
}

impl Region {
    /// An element that takes a click anywhere on `lines`.
    pub fn lines(id: ElementId, lines: Range<usize>) -> Self {
        Self {
            id,
            lines,
            area: RegionArea::Lines,
            press: Press::Select,
        }
    }

    /// An element drawn in `bytes` of `line`'s text.
    pub fn bytes(id: ElementId, line: usize, bytes: Range<usize>) -> Self {
        Self {
            id,
            lines: line..line + 1,
            area: RegionArea::Bytes(bytes),
            press: Press::Select,
        }
    }

    /// A table on `lines`, its cells where `grid` says.
    pub fn table(id: ElementId, lines: Range<usize>, grid: TableGrid) -> Self {
        Self {
            id,
            lines,
            area: RegionArea::Table(grid),
            press: Press::Select,
        }
    }

    /// The same region as a control, which a click activates.
    pub fn activating(mut self) -> Self {
        self.press = Press::Activate;
        self
    }
}

/// The part of a [`Region`]'s lines that takes the click.
#[derive(Debug, Clone, PartialEq)]
pub enum RegionArea {
    /// Anywhere on them.
    Lines,
    /// These bytes of its one line's text: a link, a task's box.
    Bytes(Range<usize>),
    /// A table's cells.
    Table(TableGrid),
}

/// What a click on a [`Region`] does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// Select the element. A click on what is selected is Enter, so a
    /// second click follows the link, opens the image, copies the code.
    Select,
    /// Act at once: a task's box, a `<details>` arrow. These are controls,
    /// and what they change shows where the click landed.
    Activate,
}

/// Where a drawn table's cells are, so a click finds the one under it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TableGrid {
    /// The lines of each row, from the table's first line: a row is as
    /// tall as its tallest wrapped cell. The header is row 0.
    pub rows: Vec<Range<usize>>,
    /// The columns of each cell, from the start of the line.
    pub cols: Vec<Range<usize>>,
}

/// What is under a point in the content pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    pub id: ElementId,
    /// The table cell, as (row, column), the header being row 0.
    pub cell: Option<(usize, usize)>,
    pub press: Press,
}

/// The content pane's work, kept between frames, each stage keyed on a hash
/// of everything it was built from.
#[derive(Debug, Default)]
pub struct ContentCache {
    /// The section as displayed, after frontmatter and LaTeX filtering.
    pub displayed: Option<(u64, std::sync::Arc<String>)>,
    /// The rendered lines, and where the blocks and elements in them are.
    pub rendered: Option<(u64, std::sync::Arc<Rendered>)>,
    /// The lines wrapped to the pane, with search highlighting.
    pub view: Option<(u64, std::sync::Arc<ContentView>)>,
}

/// A rendered section, wrapped to a width.
#[derive(Debug, Default)]
pub struct ContentView {
    /// One entry per screen row.
    pub rows: Vec<Line<'static>>,
    /// For each line the renderer emitted, the first row it is drawn on,
    /// plus a final entry holding the row count.
    pub line_rows: Vec<usize>,
    /// For each top-level block, the line the renderer started it on.
    pub block_lines: Vec<usize>,
    /// The plain text of each line, before wrapping, for searching.
    pub line_text: Vec<String>,
    /// For each row, the line it belongs to and the byte offset into that
    /// line's text where it starts.
    pub row_origin: Vec<(usize, usize)>,
    /// Each top-level heading drawn: its line, its level and its anchor.
    pub headings: Vec<(usize, usize, Option<String>)>,
    /// The elements that take a click anywhere on their lines, or by cell.
    blocks: Vec<Region>,
    /// The elements drawn inside a line, by the cells they ended up in once
    /// the line was wrapped: the row, its columns, and what a click does.
    spans: Vec<(usize, Range<usize>, ElementId, Press)>,
}

impl ContentView {
    /// Wrap `lines` to `width` columns, without anything to click.
    pub fn new(lines: Vec<Line<'static>>, width: u16) -> Self {
        Self::laid_out(
            Rendered {
                lines,
                ..Rendered::default()
            },
            width,
        )
    }

    /// Wrap a rendered section to `width` columns, keeping where its blocks
    /// and elements landed.
    pub fn laid_out(rendered: Rendered, width: u16) -> Self {
        let Rendered {
            lines,
            block_lines,
            regions,
            headings,
        } = rendered;
        let mut view = Self {
            block_lines,
            headings,
            ..Self::default()
        };

        // The regions inside a line are placed as the line is wrapped, which
        // is the only time its cells are known.
        let mut inline: Vec<(usize, Range<usize>, ElementId, Press)> = Vec::new();
        for region in regions {
            match region.area {
                RegionArea::Bytes(bytes) => {
                    inline.push((region.lines.start, bytes, region.id, region.press));
                }
                RegionArea::Lines | RegionArea::Table(_) => view.blocks.push(region),
            }
        }
        inline.sort_by_key(|(line, bytes, ..)| (*line, bytes.start));
        let mut inline = inline.into_iter().peekable();

        for (index, line) in lines.into_iter().enumerate() {
            view.line_rows.push(view.rows.len());
            view.line_text.push(
                line.spans
                    .iter()
                    .map(|span| span.content.as_ref())
                    .collect(),
            );
            let mut marks = Vec::new();
            while let Some(mark) = inline.next_if(|(at, ..)| *at <= index) {
                if mark.0 == index {
                    marks.push(mark);
                }
            }
            let ranges: Vec<Range<usize>> = marks.iter().map(|mark| mark.1.clone()).collect();
            let first_row = view.rows.len();
            let (rows, placed) = wrap_line(line, width, &ranges);
            for (row, offset) in rows {
                view.rows.push(row);
                view.row_origin.push((index, offset));
            }
            for (mark, row, cols) in placed {
                let (_, _, id, press) = marks[mark];
                view.spans.push((first_row + row, cols, id, press));
            }
        }
        view.line_rows.push(view.rows.len());
        view
    }

    /// The rows the renderer gave the element `id`, when it gave it whole
    /// lines: a picture's, a code block's, a table's.
    pub fn rows_of(&self, id: ElementId) -> Option<(usize, usize)> {
        let region = self.blocks.iter().find(|region| region.id == id)?;
        Some((
            self.row_of_line(region.lines.start),
            self.row_of_line(region.lines.end),
        ))
    }

    /// The rows that row `row` of the table `id` is drawn on, the header
    /// being row 0, as `(first, past the last)`.
    pub fn table_row(&self, id: ElementId, row: usize) -> Option<(usize, usize)> {
        let region = self.blocks.iter().find(|region| region.id == id)?;
        let RegionArea::Table(grid) = &region.area else {
            return None;
        };
        let lines = grid.rows.get(row)?;
        Some((
            self.row_of_line(region.lines.start + lines.start),
            self.row_of_line(region.lines.start + lines.end),
        ))
    }

    /// The element drawn at `column` of `row`, if a click there would do
    /// anything. Something inside a line (a link, a task's box) is found
    /// before the block it is in.
    pub fn hit(&self, row: usize, column: usize) -> Option<Hit> {
        if let Some((_, _, id, press)) = self
            .spans
            .iter()
            .find(|(at, cols, ..)| *at == row && cols.contains(&column))
        {
            return Some(Hit {
                id: *id,
                cell: None,
                press: *press,
            });
        }

        let (line, _) = *self.row_origin.get(row)?;
        // The innermost: a code block inside a `<details>` before the block.
        let region = self
            .blocks
            .iter()
            .filter(|region| region.lines.contains(&line))
            .min_by_key(|region| region.lines.len())?;
        let cell = match &region.area {
            // A table too wide for the pane is wrapped, and its columns are
            // then not where the grid says, so only the table is found.
            RegionArea::Table(grid) if self.row_of_line(line + 1) - self.row_of_line(line) == 1 => {
                let table_line = line - region.lines.start;
                let row = grid.rows.iter().position(|rows| rows.contains(&table_line));
                let col = grid.cols.iter().position(|cols| cols.contains(&column));
                row.zip(col)
            }
            _ => None,
        };
        Some(Hit {
            id: region.id,
            cell,
            press: region.press,
        })
    }

    /// The first row of `line`, clamped to the end.
    pub fn row_of_line(&self, line: usize) -> usize {
        let last = self.line_rows.len().saturating_sub(1);
        self.line_rows
            .get(line)
            .copied()
            .unwrap_or(self.line_rows[last])
    }

    /// The row holding byte `offset` of `line`'s text.
    pub fn row_of_offset(&self, line: usize, offset: usize) -> usize {
        let first = self.row_of_line(line);
        let end = self.row_of_line(line + 1);
        (first..end)
            .take_while(|&row| self.row_origin[row].1 <= offset)
            .last()
            .unwrap_or(first)
    }

    /// The rows an element covers, given the lines it was counted at.
    ///
    /// Elements are counted by the interactive index, which walks the same
    /// blocks without wrapping. Each element is placed relative to its own
    /// block's start as the renderer actually drew it, so a miscount in one
    /// block stays in that block instead of displacing everything below,
    /// and the result is then mapped through the wrapping.
    pub fn element_rows(
        &self,
        block_idx: usize,
        counted_block_line: usize,
        (start, end): (usize, usize),
    ) -> Option<(usize, usize)> {
        let block_line = *self.block_lines.get(block_idx)?;
        let next_block = self
            .block_lines
            .get(block_idx + 1)
            .copied()
            .unwrap_or(self.line_rows.len().saturating_sub(1));
        let first = block_line + start.saturating_sub(counted_block_line);
        let last = (block_line + end.saturating_sub(counted_block_line))
            .min(next_block)
            .max(first + 1);
        Some((self.row_of_line(first), self.row_of_line(last)))
    }
}

/// Columns between tab stops.
const TAB_WIDTH: usize = 4;

/// One grapheme of a line, with the style of the span it came from.
struct Cell<'a> {
    text: &'a str,
    width: usize,
    style: Style,
    /// Byte offset in the line's text.
    offset: usize,
}

/// A wrapped line: each row with the byte offset in the line's text where it
/// starts, and each marked byte range by the row and columns it landed on.
type Wrapped = (
    Vec<(Line<'static>, usize)>,
    Vec<(usize, usize, Range<usize>)>,
);

/// Word-wrap one styled line to `width` columns, returning each row with
/// the byte offset in the line's text where it starts.
///
/// Breaks after whitespace where it can and inside a word only when the word
/// alone is wider than the row. Leading whitespace is kept, so indentation
/// and code survive, and no row is ever wider than `width`, which is what
/// lets a frame draw rows without wrapping them again.
///
/// `marks` are byte ranges of the line's text. Each comes back as the row
/// and the columns its cells were drawn in, once per row it reaches, as
/// `(mark, row, columns)`.
fn wrap_line(line: Line<'static>, width: u16, marks: &[Range<usize>]) -> Wrapped {
    let width = usize::from(width);
    let Line {
        style: line_style,
        alignment,
        spans,
    } = line;

    let mut cells = Vec::new();
    let mut offset = 0;
    let mut column = 0;
    let mut has_tab = false;
    for span in &spans {
        for grapheme in span.content.graphemes(true) {
            // A tab is a control character, which the terminal buffer drops,
            // so outside code (which expands its own) tabs vanished from the
            // text. It becomes spaces to the next stop.
            if grapheme == "\t" {
                has_tab = true;
                let stop = TAB_WIDTH - column % TAB_WIDTH;
                for _ in 0..stop {
                    cells.push(Cell {
                        text: " ",
                        width: 1,
                        style: span.style,
                        offset,
                    });
                }
                column += stop;
                offset += grapheme.len();
                continue;
            }
            // As the buffer will count it when the row is drawn: nothing
            // for a control character, which it drops, and a cell for each
            // half-width katakana sound mark, which `unicode-width` counts
            // as none. Measured otherwise, rows of half-width katakana
            // were wrapped at twice the pane's width and lost their right
            // half.
            let width = if grapheme.contains(char::is_control) {
                0
            } else {
                usize::from(grapheme.cell_width())
            };
            cells.push(Cell {
                text: grapheme,
                width,
                style: span.style,
                offset,
            });
            column += width;
            offset += grapheme.len();
        }
    }

    let build = |cells: &[Cell]| -> Line<'static> {
        let mut out: Vec<Span<'static>> = Vec::new();
        for cell in cells {
            match out.last_mut() {
                Some(span) if span.style == cell.style => {
                    span.content.to_mut().push_str(cell.text);
                }
                _ => out.push(Span::styled(cell.text.to_string(), cell.style)),
            }
        }
        let mut line = Line::from(out).style(line_style);
        line.alignment = alignment;
        line
    };
    // Where each mark's cells are on the row made of `cells`.
    let place = |row: usize, cells: &[Cell], placed: &mut Vec<(usize, usize, Range<usize>)>| {
        for (mark, bytes) in marks.iter().enumerate() {
            let mut column = 0;
            let mut columns: Option<Range<usize>> = None;
            for cell in cells {
                if bytes.contains(&cell.offset) {
                    let end = column + cell.width;
                    columns = Some(columns.map_or(column..end, |found| found.start..end));
                }
                column += cell.width;
            }
            if let Some(columns) = columns {
                placed.push((mark, row, columns));
            }
        }
    };

    let mut placed = Vec::new();
    let total: usize = cells.iter().map(|cell| cell.width).sum();
    if width == 0 || total <= width {
        place(0, &cells, &mut placed);
        let whole = if has_tab {
            build(&cells)
        } else {
            let mut whole = Line::from(spans).style(line_style);
            whole.alignment = alignment;
            whole
        };
        return (vec![(whole, 0)], placed);
    }

    let mut rows = Vec::new();
    let mut start = 0;
    while start < cells.len() {
        let mut used = 0;
        let mut end = start;
        // The last place in this row a break may go: just after whitespace.
        let mut last_break = None;
        while end < cells.len() && used + cells[end].width <= width {
            used += cells[end].width;
            if cells[end].text.chars().all(char::is_whitespace) {
                last_break = Some(end + 1);
            }
            end += 1;
        }
        if end < cells.len()
            && let Some(at) = last_break.filter(|&at| at > start)
        {
            end = at;
        }
        // A grapheme wider than the row still has to go somewhere.
        if end == start {
            end = start + 1;
        }
        place(rows.len(), &cells[start..end], &mut placed);
        rows.push((build(&cells[start..end]), cells[start].offset));
        start = end;
    }
    (rows, placed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::style::{Color, Style};

    fn text(line: &Line) -> String {
        line.spans.iter().map(|s| s.content.as_ref()).collect()
    }

    #[test]
    fn a_line_that_fits_is_one_row() {
        let view = ContentView::new(vec![Line::from("short"), Line::from("")], 20);
        assert_eq!(view.rows.len(), 2);
        assert_eq!(view.line_rows, [0, 1, 2]);
    }

    #[test]
    fn a_long_line_breaks_at_spaces_and_keeps_its_styles() {
        let bold = Style::default().fg(Color::Red);
        let line = Line::from(vec![
            Span::raw("alpha beta "),
            Span::styled("gamma", bold),
            Span::raw(" delta"),
        ]);
        let view = ContentView::new(vec![line, Line::from("next")], 11);
        let rows: Vec<String> = view.rows.iter().map(text).collect();
        assert_eq!(rows, ["alpha beta ", "gamma delta", "next"]);
        assert_eq!(view.rows[1].spans[0].style, bold);
        assert_eq!(view.line_rows, [0, 2, 3]);
        // Every row fits.
        assert!(view.rows.iter().all(|row| row.width() <= 11));
    }

    #[test]
    fn tabs_become_spaces_to_the_next_stop() {
        let view = ContentView::new(vec![Line::from("a\tb\t\tc")], 40);
        assert_eq!(text(&view.rows[0]), "a   b       c");
    }

    #[test]
    fn a_word_wider_than_the_row_is_split() {
        let view = ContentView::new(vec![Line::from("abcdefghij")], 4);
        let rows: Vec<String> = view.rows.iter().map(text).collect();
        assert_eq!(rows, ["abcd", "efgh", "ij"]);
        assert_eq!(view.row_origin, [(0, 0), (0, 4), (0, 8)]);
        assert_eq!(view.row_of_offset(0, 5), 1);
    }

    #[test]
    fn wide_characters_are_measured_by_their_columns() {
        let view = ContentView::new(vec![Line::from("日本語日本語")], 4);
        let rows: Vec<String> = view.rows.iter().map(text).collect();
        assert_eq!(rows, ["日本", "語日", "本語"]);
    }

    /// A half-width katakana sound mark takes a cell of its own on screen,
    /// though `unicode-width` counts it as none.
    #[test]
    fn half_width_katakana_marks_are_counted_as_the_terminal_draws_them() {
        let view = ContentView::new(vec![Line::from("ｶﾞｷﾞｸﾞｹﾞｺﾞ")], 6);
        let rows: Vec<String> = view.rows.iter().map(text).collect();
        assert_eq!(rows, ["ｶﾞｷﾞｸﾞ", "ｹﾞｺﾞ"]);
    }

    proptest::proptest! {
        /// No row is wider than the pane unless it is one grapheme too wide
        /// to fit anywhere, and the rows put back together are the line.
        #[test]
        fn wrapping_fits_the_width_and_loses_nothing(
            line in "[a-z \u{65e5}\u{672c}\u{1f600}-]{0,120}",
            width in 1u16..40,
        ) {
            let view = ContentView::new(vec![Line::from(line.clone())], width);
            for row in &view.rows {
                proptest::prop_assert!(
                    row.width() <= usize::from(width) || text(row).graphemes(true).count() == 1
                );
            }
            let joined: String = view.rows.iter().map(text).collect();
            proptest::prop_assert_eq!(joined, line);
            proptest::prop_assert_eq!(view.line_rows, vec![0, view.rows.len()]);
        }
    }

    /// An element is placed from its own block's drawn start, so a block
    /// counted one line short does not shift the next block's elements.
    #[test]
    fn element_rows_are_anchored_to_their_block() {
        let lines = (0..6).map(|i| Line::from(format!("line {i}"))).collect();
        let view = ContentView::laid_out(
            Rendered {
                lines,
                block_lines: vec![0, 3],
                ..Rendered::default()
            },
            40,
        );
        // Counted at line 2 when the renderer started block 1 at line 3.
        assert_eq!(view.element_rows(1, 2, (2, 3)), Some((3, 4)));
        // An end counted past the block is held to it.
        assert_eq!(view.element_rows(0, 0, (0, 9)), Some((0, 3)));
    }
}
