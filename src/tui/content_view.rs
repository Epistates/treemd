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
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

/// Whether a text selection takes whole rows or the cells between its ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionMode {
    Character,
    Line,
}

/// A cell of the content pane: the row it is on and its column in that row.
///
/// Columns are cells, not bytes, so a wide grapheme is one column wide as
/// the terminal draws it. An empty row has only column 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextPoint {
    pub row: usize,
    pub column: usize,
}

/// The view a selection was made in.
///
/// These fields change independently: the document can be revised, the pane
/// can be resized, and the section can change with the same row count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionLayout {
    pub revision: u64,
    pub width: u16,
    pub rows: usize,
    /// Identity of the displayed content and layout.
    pub content_key: u64,
    /// The interactive marker drawn with the text, which moves it.
    pub marker: Option<ElementId>,
}

/// A selection in the content pane's wrapped rows.
///
/// The ends are cells and may be given in either order. The layout fields
/// are the view the selection was made in: once the document, section, width
/// or row count changes, the selection no longer names the same text and is
/// dropped rather than quietly copying something else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextSelection {
    pub anchor: TextPoint,
    pub cursor: TextPoint,
    pub mode: SelectionMode,
    /// Rows the selection is confined to, for an element's own text.
    pub bounds_rows: Option<(usize, usize)>,
    pub layout: SelectionLayout,
}

impl TextSelection {
    pub fn new(
        anchor: TextPoint,
        cursor: TextPoint,
        mode: SelectionMode,
        layout: SelectionLayout,
    ) -> Self {
        Self {
            anchor,
            cursor,
            mode,
            bounds_rows: None,
            layout,
        }
    }

    /// The ends in reading order.
    pub fn ordered(&self) -> (TextPoint, TextPoint) {
        let key = |point: TextPoint| (point.row, point.column);
        if key(self.anchor) <= key(self.cursor) {
            (self.anchor, self.cursor)
        } else {
            (self.cursor, self.anchor)
        }
    }

    /// How many rows the selection reaches, whatever its mode.
    pub fn line_count(&self) -> usize {
        let (start, end) = self.ordered();
        end.row.saturating_sub(start.row) + 1
    }
}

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
    /// The style of the `→ ` drawn before the selected element. It marks the
    /// element, and is not part of its text.
    pub marker_style: Option<Style>,
}

/// The selected element's marker as the renderer draws it.
const MARKER: &str = "→ ";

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

impl TableGrid {
    /// The cell at `line` of the table, `column` cells in.
    pub(crate) fn cell_at(&self, line: usize, column: usize) -> Option<(usize, usize)> {
        let row = self.rows.iter().position(|rows| rows.contains(&line));
        let col = self.cols.iter().position(|cols| cols.contains(&column));
        row.zip(col)
    }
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
    /// Lazily align source headings to this whole-document layout once.
    pub(crate) heading_rows: std::sync::OnceLock<Vec<Option<usize>>>,
    /// The width these rows were wrapped to.
    pub width: u16,
    /// Identity of the content and layout, for anything anchored to it.
    ///
    /// Unlike a document revision this changes with the section, and unlike
    /// the renderer's cache key it does not change when only the selected
    /// element's marker moves. A text selection is tied to it.
    pub content_key: u64,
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
    /// For each row, the column of its line the row starts at, so measuring
    /// a row walks only its own text, not the line before it. Copying a long
    /// paragraph otherwise cost its rows times its length.
    row_column: Vec<usize>,
    /// Each top-level heading drawn: its line, its level and its anchor.
    pub headings: Vec<(usize, usize, Option<String>)>,
    /// The elements that take a click anywhere on their lines, or by cell.
    blocks: Vec<Region>,
    /// (screen row, element, data rows) for the table controls in reading mode.
    pub(crate) tables: Vec<(usize, ElementId, usize)>,
    /// The elements drawn inside a line, by the cells they ended up in once
    /// the line was wrapped: the row, its columns, and what a click does.
    spans: Vec<(usize, Range<usize>, ElementId, Press)>,
    /// Where each rendered line's text ends, before the invisible padding a
    /// code block paints its background with.
    content_end: Vec<usize>,
    /// The bytes of the selected element's `→ ` marker, by line. Copied text
    /// leaves them out.
    markers: Vec<(usize, Range<usize>)>,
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
            marker_style,
        } = rendered;
        let mut view = Self {
            width,
            block_lines,
            headings,
            ..Self::default()
        };

        // `fill_block_background` pads a code block with hidden spaces. They
        // are paint, not text: remember where each line really ends so a
        // selection never copies a pane-wide run of them.
        view.content_end = lines
            .iter()
            .map(|line| {
                let mut offset = 0;
                for span in &line.spans {
                    if span.style.add_modifier.contains(Modifier::HIDDEN)
                        && !span.content.is_empty()
                        && span.content.chars().all(char::is_whitespace)
                    {
                        return offset;
                    }
                    offset += span.content.len();
                }
                offset
            })
            .collect();

        if let Some(style) = marker_style {
            for (index, line) in lines.iter().enumerate() {
                let mut offset = 0;
                for span in &line.spans {
                    if span.content == MARKER && span.style == style {
                        view.markers.push((index, offset..offset + MARKER.len()));
                        break;
                    }
                    offset += span.content.len();
                }
            }
        }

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
            for (row, offset, column) in rows {
                view.rows.push(row);
                view.row_origin.push((index, offset));
                view.row_column.push(column);
            }
            for (mark, row, cols) in placed {
                let (_, _, id, press) = marks[mark];
                view.spans.push((first_row + row, cols, id, press));
            }
        }
        view.line_rows.push(view.rows.len());
        for region in &view.blocks {
            if let RegionArea::Table(grid) = &region.area {
                view.tables.push((
                    view.row_of_line(region.lines.start),
                    region.id,
                    grid.rows.len().saturating_sub(1),
                ));
            }
        }
        view.tables.sort_by_key(|entry| entry.0);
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

    /// The hovered row and column, clipped to the rendered table grid.
    pub(crate) fn table_crosshair(
        &self,
        id: ElementId,
        row: usize,
        col: usize,
    ) -> Option<[(Range<usize>, Range<usize>); 2]> {
        let region = self.blocks.iter().find(|region| region.id == id)?;
        let RegionArea::Table(grid) = &region.area else {
            return None;
        };
        let lines = |range: &Range<usize>| {
            self.row_of_line(region.lines.start + range.start)
                ..self.row_of_line(region.lines.start + range.end)
        };
        let rows = lines(grid.rows.get(row)?);
        let cols = grid.cols.get(col)?.clone();
        let all = lines(&(grid.rows.first()?.start..grid.rows.last()?.end));
        Some([
            (rows, grid.cols.first()?.start..grid.cols.last()?.end),
            (all, cols),
        ])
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
        let cell = if let RegionArea::Table(grid) = &region.area {
            // A short table doesn't own the empty space beside it. Include
            // the border, but leave out the indent and selection marker.
            let wrapped = self.row_of_line(line + 1) - self.row_of_line(line) != 1;
            let left = grid
                .cols
                .first()
                .map_or(0, |cols| cols.start.saturating_sub(1));
            if (!wrapped && column < left) || column >= self.row_content_width(row) {
                return None;
            }
            // A forced grid can wrap, invalidating its column coordinates.
            if wrapped {
                None
            } else {
                grid.cell_at(line - region.lines.start, column)
            }
        } else {
            None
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

    /// The rendered lines of the element `id`.
    pub fn region_lines(&self, id: ElementId) -> Option<Range<usize>> {
        self.blocks
            .iter()
            .find(|region| region.id == id)
            .map(|region| region.lines.clone())
    }

    /// The row and columns of an element drawn inside a line, such as a
    /// link. A link that wraps has one entry per row; the first is the one
    /// a selection starts on.
    pub fn span_of(&self, id: ElementId) -> Option<(usize, Range<usize>)> {
        self.spans
            .iter()
            .find(|(_, _, found, _)| *found == id)
            .map(|(row, columns, ..)| (*row, columns.clone()))
    }

    /// The cell `column` of `row`, clamped to the row's actual text.
    ///
    /// A code block is painted to the pane's width with background spaces.
    /// Those are not text, so a selection may not start or end in them.
    pub fn point_at(&self, row: usize, column: usize) -> Option<TextPoint> {
        let row = row.min(self.rows.len().checked_sub(1)?);
        let width = self.row_content_width(row);
        Some(TextPoint {
            row,
            column: if width == 0 { 0 } else { column.min(width - 1) },
        })
    }

    /// The point under the pointer at cell `column` of `row`. Past the end
    /// of the row's text it is the position after the last character, so a
    /// drag that starts there takes the line break and not that character.
    /// As the end of a selection it still takes the whole row.
    pub fn pointer_at(&self, row: usize, column: usize) -> Option<TextPoint> {
        let row = row.min(self.rows.len().checked_sub(1)?);
        Some(TextPoint {
            row,
            column: column.min(self.row_content_width(row)),
        })
    }

    /// The column of the character after, or before, the one at `column`
    /// of `row`, so a wide character is one step and not two. `None` at
    /// the row's end, or its start.
    pub fn step_column(&self, row: usize, column: usize, forward: bool) -> Option<usize> {
        let base = *self.row_column.get(row)?;
        let mut starts = self.row_cells(row).map(|(_, at, _)| at - base);
        if forward {
            starts.find(|&start| start > column)
        } else {
            starts.take_while(|&start| start < column).last()
        }
    }

    /// The cells of `selection` on each row of `visible`, for drawing.
    ///
    /// Line selections cover the whole pane so a blank line still shows as
    /// selected; character selections stop at the text.
    pub fn selection_segments(
        &self,
        selection: &TextSelection,
        visible: Range<usize>,
        full_width: usize,
    ) -> Vec<(usize, Range<usize>)> {
        if self.rows.is_empty() {
            return Vec::new();
        }
        let (start, end) = selection.ordered();
        let last = self.rows.len() - 1;
        let first_row = start.row.min(last);
        let last_row = end.row.min(last);
        let mut segments = Vec::new();
        for row in visible {
            if row < first_row || row > last_row {
                continue;
            }
            let columns = match selection.mode {
                SelectionMode::Line => 0..full_width,
                SelectionMode::Character => {
                    let width = self.row_content_width(row);
                    let from = if row == first_row { start.column } else { 0 };
                    let to = if row == last_row {
                        end.column.saturating_add(1)
                    } else {
                        width
                    };
                    from.min(width)..to.min(width)
                }
            };
            if !columns.is_empty() {
                segments.push((row, columns));
            }
        }
        segments
    }

    /// The text `selection` names.
    ///
    /// Wrapped rows of one rendered line are joined without a newline, so
    /// copying a paragraph does not put a break where the pane wrapped it.
    /// The pane's own padding and a code block's background fill are not
    /// part of the text.
    pub fn selection_text(&self, selection: &TextSelection) -> String {
        if self.rows.is_empty() {
            return String::new();
        }
        let (start, end) = selection.ordered();
        let last = self.rows.len() - 1;
        let mut out = String::new();
        let mut previous_line = None;
        for row in start.row.min(last)..=end.row.min(last) {
            let Some(&(line, _)) = self.row_origin.get(row) else {
                break;
            };
            let Some(text) = self.line_text.get(line) else {
                break;
            };
            let (from, to) = match selection.mode {
                SelectionMode::Line => {
                    let Some(range) = self.row_byte_range(row) else {
                        break;
                    };
                    (range.start, range.end)
                }
                SelectionMode::Character => {
                    let width = self.row_content_width(row);
                    let from = if row == start.row { start.column } else { 0 };
                    let to = if row == end.row {
                        end.column.saturating_add(1)
                    } else {
                        width
                    };
                    (
                        self.offset_at_column(row, from.min(width), false),
                        self.offset_at_column(row, to.min(width), true),
                    )
                }
            };
            if let Some(previous) = previous_line
                && previous != line
            {
                out.push('\n');
            }
            let to = to.max(from);
            match self
                .markers
                .iter()
                .find(|(at, marker)| *at == line && from < marker.end && marker.start < to)
            {
                Some((_, marker)) => {
                    out.push_str(text.get(from..marker.start.max(from)).unwrap_or(""));
                    out.push_str(text.get(marker.end.min(to)..to).unwrap_or(""));
                }
                None => out.push_str(text.get(from..to).unwrap_or("")),
            }
            previous_line = Some(line);
        }
        out
    }

    /// The byte range of `row` in its rendered line's plain text.
    fn row_byte_range(&self, row: usize) -> Option<Range<usize>> {
        let &(line, start) = self.row_origin.get(row)?;
        let text_end = self
            .content_end
            .get(line)
            .copied()
            .unwrap_or_else(|| self.line_text.get(line).map_or(start, String::len));
        let end = match self.row_origin.get(row + 1) {
            Some(&(next_line, next)) if next_line == line => next.min(text_end),
            _ => text_end,
        };
        Some(start.min(end)..end)
    }

    /// How many columns of `row` are text, before any background fill.
    fn row_content_width(&self, row: usize) -> usize {
        self.row_cells(row)
            .last()
            .map_or(0, |(_, column, width)| column + width)
            .saturating_sub(self.row_column.get(row).copied().unwrap_or(0))
    }

    /// Each grapheme of `row`'s text, before any background fill: its byte
    /// offset in the line, the line column it is drawn at, and its width,
    /// tabs to their stops.
    fn row_cells(&self, row: usize) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
        let range = self.row_byte_range(row).unwrap_or(0..0);
        let text = self
            .row_origin
            .get(row)
            .and_then(|&(line, _)| self.line_text.get(line))
            .and_then(|text| text.get(range.clone()))
            .unwrap_or("");
        let mut column = self.row_column.get(row).copied().unwrap_or(0);
        text.grapheme_indices(true).map(move |(at, grapheme)| {
            let width = if grapheme == "\t" {
                TAB_WIDTH - column % TAB_WIDTH
            } else {
                grapheme_width(grapheme)
            };
            let cell = (range.start + at, column, width);
            column += width;
            cell
        })
    }

    /// The byte of `row` at cell `column`.
    ///
    /// A column in the middle of a wide grapheme rounds down for the start
    /// of a selection and up for its end, so the whole grapheme is copied.
    fn offset_at_column(&self, row: usize, column: usize, round_up: bool) -> usize {
        let Some(range) = self.row_byte_range(row) else {
            return 0;
        };
        let target = self.row_column[row].saturating_add(column);
        let mut cells = self.row_cells(row).peekable();
        while let Some((at, column, width)) = cells.next() {
            let after = cells.peek().map_or(range.end, |&(next, ..)| next);
            let next = column + width;
            if target == next {
                return after;
            }
            if target < next {
                return if round_up { after } else { at };
            }
        }
        range.end
    }
}

/// The cells a grapheme takes, as the wrapping and the terminal count it.
fn grapheme_width(grapheme: &str) -> usize {
    if grapheme.contains(char::is_control) {
        0
    } else {
        usize::from(grapheme.cell_width())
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

/// A wrapped line: each row with the byte offset in the line's text and the
/// column where it starts, and each marked byte range by the row and columns
/// it landed on.
type Wrapped = (
    Vec<(Line<'static>, usize, usize)>,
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
            let width = grapheme_width(grapheme);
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
        return (vec![(whole, 0, 0)], placed);
    }

    let mut rows = Vec::new();
    let mut start = 0;
    // The columns of the cells before `start`.
    let mut column = 0;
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
        // A row that starts inside a tab's spaces starts, in the text, at
        // the tab, so its column is where the tab began.
        let tab_spaces: usize = cells[..start]
            .iter()
            .rev()
            .take_while(|cell| cell.offset == cells[start].offset)
            .map(|cell| cell.width)
            .sum();
        rows.push((
            build(&cells[start..end]),
            cells[start].offset,
            column - tab_spaces,
        ));
        column += cells[start..end]
            .iter()
            .map(|cell| cell.width)
            .sum::<usize>();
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

    fn selection(
        anchor: (usize, usize),
        cursor: (usize, usize),
        mode: SelectionMode,
    ) -> TextSelection {
        TextSelection::new(
            TextPoint {
                row: anchor.0,
                column: anchor.1,
            },
            TextPoint {
                row: cursor.0,
                column: cursor.1,
            },
            mode,
            SelectionLayout {
                revision: 0,
                width: 40,
                rows: 100,
                content_key: 0,
                marker: None,
            },
        )
    }

    #[test]
    fn a_long_paragraph_copies_whole_and_in_linear_time() {
        // Thousands of rows, a tab and wide graphemes among them. Each row
        // was measured from the start of its line, so this took minutes.
        let paragraph = "word\tword 漢字 more words. ".repeat(4_000);
        let view = ContentView::new(vec![Line::from(paragraph.clone())], 40);
        assert!(view.rows.len() > 2_000);
        let last = view.rows.len() - 1;
        let all = selection((0, 0), (last, usize::MAX - 1), SelectionMode::Character);
        let started = std::time::Instant::now();
        assert_eq!(view.selection_text(&all), paragraph);
        assert!(started.elapsed() < std::time::Duration::from_secs(5));
    }

    /// Pressed past the end of "alpha" and dragged into the next line, the
    /// selection starts after the last character, not on it; dragged the
    /// other way, the pointer past the end still ends on the whole row.
    #[test]
    fn a_pointer_past_the_end_of_a_line_is_after_its_last_character() {
        let view = ContentView::new(vec![Line::from("alpha"), Line::from("next line")], 40);
        let anchor = view.pointer_at(0, 30).unwrap();
        assert_eq!(anchor, TextPoint { row: 0, column: 5 });
        let cursor = view.pointer_at(1, 1).unwrap();
        let forward = TextSelection {
            anchor,
            cursor,
            ..selection((0, 0), (0, 0), SelectionMode::Character)
        };
        assert_eq!(view.selection_text(&forward), "\nne");
        let backward = TextSelection {
            anchor: view.pointer_at(1, 30).unwrap(),
            cursor: view.pointer_at(0, 2).unwrap(),
            ..forward
        };
        assert_eq!(view.selection_text(&backward), "pha\nnext line");
    }

    #[test]
    fn a_selection_joins_the_rows_a_line_wrapped_onto() {
        let view = ContentView::new(vec![Line::from("alpha beta gamma"), Line::from("next")], 11);
        assert_eq!(
            view.rows.iter().map(text).collect::<Vec<_>>(),
            ["alpha beta ", "gamma", "next"]
        );
        let all = selection((0, 0), (1, 4), SelectionMode::Character);
        assert_eq!(view.selection_text(&all), "alpha beta gamma");
        let middle = selection((0, 6), (1, 3), SelectionMode::Character);
        assert_eq!(view.selection_text(&middle), "beta gamm");
        let lines = selection((0, 0), (2, 3), SelectionMode::Line);
        assert_eq!(view.selection_text(&lines), "alpha beta gamma\nnext");
    }

    #[test]
    fn a_selection_keeps_blank_lines_and_leaves_out_painted_padding() {
        let padding = Span::styled(
            "          ",
            Style::default().add_modifier(Modifier::HIDDEN),
        );
        let view = ContentView::new(
            vec![
                Line::from(vec![Span::raw("one"), padding]),
                Line::from(""),
                Line::from("three"),
            ],
            20,
        );
        let all = selection((0, 0), (2, 4), SelectionMode::Line);
        assert_eq!(view.selection_text(&all), "one\n\nthree");
        // The padding is not a cell a mouse or a key can select.
        assert_eq!(view.point_at(0, 19), Some(TextPoint { row: 0, column: 2 }));
        assert_eq!(
            view.selection_segments(&all, 0..3, 20),
            vec![(0, 0..20), (1, 0..20), (2, 0..20)]
        );
    }

    #[test]
    fn a_selection_counts_wide_graphemes_by_the_cells_they_are_drawn_in() {
        let view = ContentView::new(vec![Line::from("a日本b"), Line::from("c")], 20);
        let japanese = selection((0, 1), (0, 3), SelectionMode::Character);
        assert_eq!(view.selection_text(&japanese), "日本");
        let all = selection((0, 1), (1, 0), SelectionMode::Character);
        assert_eq!(view.selection_text(&all), "日本b\nc");
        // Starting or ending inside a wide grapheme still takes the whole of
        // it, not half a character.
        let half = selection((0, 2), (0, 2), SelectionMode::Character);
        assert_eq!(view.selection_text(&half), "日");
    }

    #[test]
    fn a_selection_reads_the_text_a_tab_stands_for() {
        let view = ContentView::new(vec![Line::from("a\tb")], 20);
        assert_eq!(text(&view.rows[0]), "a   b");
        let all = selection((0, 0), (0, 4), SelectionMode::Character);
        assert_eq!(view.selection_text(&all), "a\tb");
        let after = selection((0, 4), (0, 4), SelectionMode::Character);
        assert_eq!(view.selection_text(&after), "b");
    }
}
