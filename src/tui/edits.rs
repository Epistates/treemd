//! Pure text transformations for in-place file edits (checkbox toggling,
//! table cell editing).
//!
//! These functions are kept free of I/O and `App` state so the file-mutation
//! logic can be unit-tested directly. An edit replaces one byte range and
//! nothing else, so line endings and a missing trailing newline survive it,
//! and what it edits is found by the parser the app selected it with, so an
//! edit never lands in fenced code that merely looks like a table or a task
//! list, or in a table or a task the app does not offer.

use std::{borrow::Cow, ops::Range};

/// Inner byte ranges of outermost details blocks. Match the block parser's
/// tag pairing, including nested tags, attributes and literal examples in code.
fn details_ranges(markdown: &str) -> Vec<Range<usize>> {
    use pulldown_cmark::{Event, Parser, Tag};
    if !markdown.contains("<details") {
        return Vec::new();
    }
    let code: Vec<_> = Parser::new_ext(markdown, parser_options())
        .into_offset_iter()
        .filter_map(|(event, range)| {
            matches!(event, Event::Code(_) | Event::Start(Tag::CodeBlock(_))).then_some(range)
        })
        .collect();
    let mut opened = Vec::new();
    let mut bodies: Vec<Range<usize>> = Vec::new();
    for (at, _) in markdown.match_indices('<') {
        let tag = &markdown[at..];
        if !tag.starts_with("<details") && !tag.starts_with("</details>") {
            continue;
        }
        let i = code.partition_point(|r| r.start <= at);
        if i > 0 && code[i - 1].contains(&at) {
            continue;
        }
        if let Some(attrs) = tag.strip_prefix("<details")
            && attrs.starts_with(|c: char| c == '>' || c.is_whitespace())
            && let Some(end) = tag[1..].find(['<', '>'])
            && tag.as_bytes()[end + 1] == b'>'
        {
            opened.push(at + end + 2);
        } else if tag.starts_with("</details>")
            && let Some(start) = opened.pop()
        {
            while bodies.last().is_some_and(|body| body.start > start) {
                bodies.pop();
            }
            bodies.push(start..at);
        }
    }
    bodies
}

/// The block parser trims the Markdown following the summary before
/// parsing its children. Keep the offset into the original file.
pub(super) fn details_body(markdown: &str, index: usize, count: usize) -> Option<Range<usize>> {
    let markdown = without_comments(markdown);
    let ranges = details_ranges(&markdown);
    if ranges.len() != count {
        return None;
    }
    let range = ranges.get(index)?;
    let inner = &markdown[range.clone()];
    let body = inner
        .split_once("</summary>")
        .map_or(inner, |(_, body)| body);
    let start = range.end - body.trim_start().len();
    Some(start..start + body.trim().len())
}

/// The block parser omits Obsidian comments. Keep their bytes as spaces so
/// edits after a hidden task or table still address the original document.
fn without_comments(markdown: &str) -> Cow<'_, str> {
    mask_ranges(markdown, turbovault_parser::comment_ranges(markdown))
}

fn without_details(markdown: &str) -> Cow<'_, str> {
    // Keep each opening tag to end a list or table at the same point as
    // the block parser's placeholder.
    let ranges = details_ranges(markdown)
        .into_iter()
        .map(|body| body.start..body.end + "</details>".len());
    mask_ranges(markdown, ranges)
}

fn mask_ranges(markdown: &str, ranges: impl IntoIterator<Item = Range<usize>>) -> Cow<'_, str> {
    let mut masked: Option<String> = None;
    for range in ranges {
        let out = masked.get_or_insert_with(|| String::with_capacity(markdown.len()));
        out.push_str(&markdown[out.len()..range.start]);
        out.extend(markdown[range].bytes().map(|byte| match byte {
            b'\n' | b'\r' => char::from(byte),
            _ => ' ',
        }));
    }
    match masked {
        Some(mut out) => {
            out.push_str(&markdown[out.len()..]);
            out.into()
        }
        None => markdown.into(),
    }
}

/// The options turbovault-parser gives pulldown-cmark, so that what is a
/// table or a task here is what was one when the user selected it.
fn parser_options() -> pulldown_cmark::Options {
    use pulldown_cmark::Options;
    Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES
}

/// Byte ranges of the top-level tables in `markdown`, in document order.
///
/// Located by pulldown-cmark, the parser turbovault-parser runs, with the
/// same options, so what counts as a table here is what counted as one when
/// the user selected it: pipe-less rows (`a | b`) included, a table nested in
/// a list item, a quote or a `<details>` block excluded, a fence that merely
/// looks like one skipped. Re-detecting tables with a line heuristic
/// disagreed with the parser on all of these, and an index from one applied
/// to the other edited a different table.
fn top_level_tables(markdown: &str) -> Vec<Range<usize>> {
    use pulldown_cmark::{Event, Parser, Tag};

    let markdown = without_details(markdown);
    let mut depth = 0usize;
    let mut tables = Vec::new();
    for (event, range) in Parser::new_ext(&markdown, parser_options()).into_offset_iter() {
        match event {
            Event::Start(Tag::Table(_)) if depth == 0 => {
                tables.push(range);
                depth += 1;
            }
            Event::Start(_) => depth += 1,
            Event::End(_) => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    tables
}

/// Byte ranges of the cells in one table row, between its unescaped pipes,
/// for rows written with or without outer pipes. `\|` does not split.
fn cell_spans(line: &str) -> Vec<Range<usize>> {
    let mut pipes = Vec::new();
    let mut backslashes = 0usize;
    for (i, ch) in line.char_indices() {
        if ch == '|' && backslashes.is_multiple_of(2) {
            pipes.push(i);
        }
        backslashes = if ch == '\\' { backslashes + 1 } else { 0 };
    }

    let leading = line.trim_start().starts_with('|');
    let (mut start, inner) = match pipes.split_first() {
        Some((&first, rest)) if leading => (first + 1, rest),
        _ => (0, pipes.as_slice()),
    };
    let mut spans = Vec::new();
    for &pipe in inner {
        spans.push(start..pipe);
        start = pipe + 1;
    }
    if !line[start..].trim().is_empty() {
        spans.push(start..line.len());
    }
    spans
}

/// Byte offset in `content` where 0-indexed line `line` starts.
fn line_start(content: &str, line: usize) -> Option<usize> {
    if line == 0 {
        return Some(0);
    }
    content
        .match_indices('\n')
        .nth(line - 1)
        .map(|(i, _)| i + 1)
}

/// The byte range in `content` of one cell's source text, between its pipes,
/// surrounding spaces included.
///
/// `table_index` is the 0-based top-level table counting from line
/// `section_start_line` (0-indexed), `row` 0 is the header row and the
/// delimiter row is not counted, `col` is 0-based.
pub fn table_cell_range(
    content: &str,
    section_start_line: usize,
    table_index: usize,
    row: usize,
    col: usize,
) -> Result<Range<usize>, String> {
    let section_start = line_start(content, section_start_line)
        .ok_or_else(|| format!("Line {section_start_line} is past the end of the document"))?;
    let section = without_comments(&content[section_start..]);
    let table = top_level_tables(&section)
        .into_iter()
        .nth(table_index)
        .ok_or_else(|| format!("Table {table_index} not found"))?;

    // Row 0 is the header, line 1 the delimiter row, then the body rows.
    let line_number = if row == 0 { 0 } else { row + 1 };
    // The parser starts the table after the header's indentation; cells are
    // split from the start of the line, or a pipe-less header's first cell
    // loses its leading spaces.
    let table_start = section_start + table.start;
    let mut offset = content[..table_start].rfind('\n').map_or(0, |i| i + 1);
    let (line, line_offset) = section[offset - section_start..table.end]
        .split_inclusive('\n')
        .map(|segment| {
            let at = offset;
            offset += segment.len();
            (segment.trim_end_matches(['\n', '\r']), at)
        })
        .nth(line_number)
        .ok_or_else(|| format!("Row {row} not found in table {table_index}"))?;

    let span = cell_spans(line)
        .into_iter()
        .nth(col)
        .ok_or_else(|| format!("Column {col} out of range in table {table_index} row {row}"))?;
    let range = line_offset + span.start..line_offset + span.end;
    if content[range.clone()] != line[span] {
        return Err("This cell contains a hidden comment and cannot be edited safely".into());
    }
    Ok(range)
}

/// The source text of one table cell, exactly as written between its pipes:
/// formatting, escapes and surrounding spaces included. See
/// [`table_cell_range`] for how the cell is addressed.
#[cfg(test)]
pub fn table_cell_source(
    content: &str,
    section_start_line: usize,
    table_index: usize,
    row: usize,
    col: usize,
) -> Result<String, String> {
    table_cell_range(content, section_start_line, table_index, row, col)
        .map(|range| content[range].to_string())
}

/// `content` with the bytes in `range` replaced by `with`.
///
/// Every edit is one of these, and is undone by one: the range the new text
/// took, replaced by what was there. Undo used to find the cell again by
/// its table, row and column, which fails once the edit itself has changed
/// what the parser makes of the table, and the edit was then dropped from
/// the undo list with its text still in the document.
pub fn replace_range(content: &str, range: Range<usize>, with: &str) -> String {
    let mut out = String::with_capacity(content.len() + with.len());
    out.push_str(&content[..range.start]);
    out.push_str(with);
    out.push_str(&content[range.end..]);
    out
}

/// A table cell's source as it is written for the value `new_value`: padded
/// by a space on each side. `new_value` must already have its pipes escaped.
pub fn cell_source_for(new_value: &str) -> String {
    format!(" {new_value} ")
}

/// Every task in `markdown`, by byte offset, with whether it is checked and
/// whether it is a top-level task.
///
/// Found by the parser rather than by reading lines, so a fence or an HTML
/// block that merely looks like a task list contributes none. Top-level means
/// an item of a list that is itself at the top level: not a nested item's,
/// not one in a quote or a `<details>` block.
fn task_states(markdown: &str) -> Vec<(usize, bool, bool)> {
    use pulldown_cmark::{Event, Parser, Tag};

    let mut open: Vec<bool> = Vec::new();
    let mut tasks = Vec::new();
    for (event, range) in Parser::new_ext(markdown, parser_options()).into_offset_iter() {
        match event {
            Event::Start(tag) => open.push(matches!(tag, Tag::List(_))),
            Event::End(_) => {
                open.pop();
            }
            Event::TaskListMarker(checked) => {
                let top_level =
                    open.first() == Some(&true) && open.iter().filter(|list| **list).count() == 1;
                tasks.push((range.start + 1, checked, top_level));
            }
            _ => {}
        }
    }
    tasks
}

/// The state character of every top-level task in `markdown`, the space or
/// `x` between its brackets, by its byte offset, with whether it is checked,
/// in document order.
pub fn top_level_tasks(markdown: &str) -> Vec<(usize, bool)> {
    let visible = without_comments(markdown);
    let markdown = without_details(&visible);
    task_states(&markdown)
        .into_iter()
        .filter(|(_, _, top_level)| *top_level)
        .map(|(offset, checked, _)| (offset, checked))
        .collect()
}

/// Every task in `markdown`, by byte offset and checked state.
pub(crate) fn all_task_states(markdown: &str) -> Vec<(usize, bool)> {
    task_states(&without_comments(markdown))
        .into_iter()
        .map(|(offset, checked, _)| (offset, checked))
        .collect()
}

/// Flip the task whose state character is at byte `offset` of `content`,
/// leaving every other byte as it is.
pub fn toggle_task(content: &str, offset: usize) -> Result<String, String> {
    let flipped = match content.as_bytes().get(offset) {
        Some(b' ') => "x",
        Some(b'x' | b'X') => " ",
        _ => return Err("That is not a task's box".to_string()),
    };
    Ok(replace_range(content, offset..offset + 1, flipped))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Replace one cell as the app does: find it, then write its source.
    fn replace_table_cell(
        content: &str,
        section_start_line: usize,
        table_index: usize,
        row: usize,
        col: usize,
        new_value: &str,
    ) -> Result<String, String> {
        let range = table_cell_range(content, section_start_line, table_index, row, col)?;
        Ok(replace_range(content, range, &cell_source_for(new_value)))
    }

    /// Toggle the `ordinal`-th top-level task, as the app does.
    fn toggle(content: &str, ordinal: usize) -> String {
        let (offset, _) = top_level_tasks(content)[ordinal];
        toggle_task(content, offset).unwrap()
    }

    // --- checkbox toggling ---

    #[test]
    fn toggles_simple_checkbox() {
        let content = "# T\n\n- [ ] task one\n- [ ] task two\n";
        assert_eq!(
            toggle(content, 1),
            "# T\n\n- [ ] task one\n- [x] task two\n"
        );
    }

    #[test]
    fn unchecks_capital_x_without_touching_text() {
        assert_eq!(toggle("- [X] see [x] note\n", 0), "- [ ] see [x] note\n");
    }

    #[test]
    fn supports_star_plus_and_ordered_bullets() {
        let content = "* [ ] star\n\n+ [ ] plus\n\n3. [ ] ordered\n";
        assert!(toggle(content, 0).starts_with("* [x] star\n"));
        assert!(toggle(content, 1).contains("+ [x] plus\n"));
        assert!(toggle(content, 2).contains("3. [x] ordered\n"));
    }

    #[test]
    fn ignores_checkboxes_inside_code_fences() {
        let content = "```\n- [ ] fake\n```\n- [ ] real\n";
        assert_eq!(top_level_tasks(content).len(), 1);
        assert_eq!(toggle(content, 0), "```\n- [ ] fake\n```\n- [x] real\n");
    }

    #[test]
    fn obsidian_comments_do_not_shift_edits_onto_hidden_tasks_or_tables() {
        let body = "- [ ] task\n\n| A | B |\n|---|---|\n| 1 | 2 |\n";
        let hidden = format!("%% α\n{body}%%\n\n");
        let content = format!("{hidden}{body}");
        assert_eq!(all_task_states(&content), [(hidden.len() + 3, false)]);
        assert_eq!(
            toggle(&content, 0),
            format!("{hidden}{}", body.replace("[ ]", "[x]"))
        );
        assert_eq!(
            replace_table_cell(&content, 0, 0, 1, 0, "X").unwrap(),
            format!("{hidden}{}", body.replace("1", "X"))
        );
        let inline = "| A | B |\n|---|---|\n| 1 %% a | b %% | 2 |\n";
        assert!(table_cell_range(inline, 0, 0, 1, 0).is_err());
        assert_eq!(table_cell_source(inline, 0, 0, 1, 1).unwrap(), " 2 ");
    }

    #[test]
    fn preserves_crlf_and_missing_trailing_newline() {
        assert_eq!(toggle("- [ ] a\r\n- [ ] b", 1), "- [ ] a\r\n- [x] b");
    }

    #[test]
    fn refuses_an_offset_that_is_not_a_box() {
        assert!(toggle_task("- [ ] a\n", 0).is_err());
        assert!(toggle_task("- [ ] a\n", 99).is_err());
    }

    /// A task was found again by its text, among the task lines of the
    /// section, so one with the same text in a nested item, in a quote or in
    /// a `<details>` block was ticked in its place. It is found by where the
    /// parser saw it: only the top-level ones are counted, as the app counts
    /// them.
    #[test]
    fn a_task_is_found_by_its_place_and_not_by_its_text() {
        let content = "\
- [ ] parent
  - [ ] review
- [ ] review

> - [ ] review

<details>
<summary>More</summary>

- [ ] review

</details>

- [ ] review
";
        let tasks = top_level_tasks(content);
        assert_eq!(tasks.len(), 3, "{tasks:?}");
        let toggled = toggle(content, 1);
        let changed: Vec<usize> = content
            .lines()
            .zip(toggled.lines())
            .enumerate()
            .filter(|(_, (before, after))| before != after)
            .map(|(line, _)| line)
            .collect();
        assert_eq!(changed, [2], "{toggled}");
        // The one after the `<details>` block is the third, not the one in it.
        assert!(toggle(content, 2).ends_with("</details>\n\n- [x] review\n"));
    }

    /// Text that the old line match could not strip to what the parser
    /// showed was "not found": a wikilink, inline HTML, bare asterisks.
    #[test]
    fn a_task_is_toggled_whatever_its_text() {
        let content = "- [ ] see [[Note|the note]]\n- [ ] press <kbd>x</kbd>\n- [ ] 2 * 3 * 4\n- [ ] two\n  lines\n";
        assert_eq!(top_level_tasks(content).len(), 4);
        for ordinal in 0..4 {
            let toggled = toggle(content, ordinal);
            assert_eq!(toggled.matches("[x]").count(), 1, "{toggled}");
            assert_eq!(toggled.len(), content.len());
        }
    }

    #[test]
    fn details_body_ignores_literal_tags_and_pairs_nested_sections() {
        let md = "`<details>literal</details>`\n\n```html\n<details>code</details>\n```\n\n<details open><summary>One</summary>\n\nα <details>inner</details> β\n</details>\n\n<details>Two</details>";
        assert_eq!(
            &md[details_body(md, 0, 2).unwrap()],
            "α <details>inner</details> β"
        );
        assert_eq!(&md[details_body(md, 1, 2).unwrap()], "Two");
        assert!(details_body(md, 0, 1).is_none());
    }

    /// Blanking a `<details>` block keeps every offset, multi-byte text and
    /// line endings included.
    #[test]
    fn blanking_details_keeps_every_offset() {
        let content = "a\n<details open>\n<summary>é</summary>\r\n\n| x | y |\n|---|---|\n</details>\nb <details>\n";
        let masked = without_details(content);
        assert_eq!(masked.len(), content.len());
        assert_eq!(masked.matches('\n').count(), content.matches('\n').count());
        assert!(masked.starts_with("a\n<details open>\n"));
        assert!(!masked.contains('|'));
        // An unclosed block is left as it is.
        assert!(masked.ends_with("\nb <details>\n"));
    }

    /// A table inside a `<details>` block is not a top-level table, so the
    /// table after the block is the first.
    #[test]
    fn a_table_inside_details_is_not_counted() {
        let content = "<details>\n<summary>S</summary>\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n</details>\n\n| C | D |\n|---|---|\n| 3 | 4 |\n";
        let out = replace_table_cell(content, 0, 0, 1, 0, "X").unwrap();
        assert!(out.contains("| 1 | 2 |"), "{out}");
        assert!(out.contains("| X | 4 |"), "{out}");
    }

    // --- table cell replacement ---

    #[test]
    fn replaces_cell_in_simple_table() {
        let content = "| A | B |\n| --- | --- |\n| 1 | 2 |\n";
        let out = replace_table_cell(content, 0, 0, 1, 1, "X").unwrap();
        assert_eq!(out, "| A | B |\n| --- | --- |\n| 1 | X |\n");
    }

    #[test]
    fn replaces_header_cell() {
        let content = "| A | B |\n| --- | --- |\n| 1 | 2 |\n";
        let out = replace_table_cell(content, 0, 0, 0, 0, "H").unwrap();
        assert_eq!(out, "| H | B |\n| --- | --- |\n| 1 | 2 |\n");
    }

    #[test]
    fn skips_pipe_lines_inside_code_fences() {
        let content = "```\n| not | table |\n| --- | --- |\n| x | y |\n```\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n";
        let out = replace_table_cell(content, 0, 0, 1, 0, "Z").unwrap();
        assert!(out.contains("| not | table |"));
        assert!(out.contains("| Z | 2 |"));
    }

    #[test]
    fn skips_tilde_fences() {
        let content = "~~~\n| fake | t |\n~~~\n| A | B |\n| --- | --- |\n| 1 | 2 |\n";
        let out = replace_table_cell(content, 0, 0, 1, 1, "Q").unwrap();
        assert!(out.contains("| fake | t |"));
        assert!(out.contains("| 1 | Q |"));
    }

    #[test]
    fn counts_tables_only_from_section_start() {
        let content = "| P | Q |\n| --- | --- |\n| p | q |\n\n# Section\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n";
        // Section starts at line 4; table 0 within the section is the second table
        let out = replace_table_cell(content, 4, 0, 1, 0, "N").unwrap();
        assert!(out.contains("| p | q |"));
        assert!(out.contains("| N | 2 |"));
    }

    #[test]
    fn data_row_containing_dashes_is_not_a_separator() {
        let content = "| A | B |\n| --- | --- |\n| pre --- post | 2 |\n| 3 | 4 |\n";
        // Row 2 is the second data row (header=0, data rows 1, 2)
        let out = replace_table_cell(content, 0, 0, 2, 0, "X").unwrap();
        assert_eq!(
            out,
            "| A | B |\n| --- | --- |\n| pre --- post | 2 |\n| X | 4 |\n"
        );
    }

    #[test]
    fn respects_escaped_pipes_in_cells() {
        let content = "| A | B | C |\n| --- | --- | --- |\n| has \\| pipe | 2 | 3 |\n";
        let out = replace_table_cell(content, 0, 0, 1, 2, "Z").unwrap();
        assert_eq!(
            out,
            "| A | B | C |\n| --- | --- | --- |\n| has \\| pipe | 2 | Z |\n"
        );
    }

    #[test]
    fn preserves_trailing_newline_absence_and_crlf() {
        let content = "| A |\r\n| --- |\r\n| 1 |";
        let out = replace_table_cell(content, 0, 0, 1, 0, "X").unwrap();
        assert_eq!(out, "| A |\r\n| --- |\r\n| X |");
    }

    #[test]
    fn errors_on_missing_table() {
        assert!(replace_table_cell("plain text\n", 0, 0, 0, 0, "x").is_err());
    }

    #[test]
    fn bare_pipe_block_without_separator_is_not_counted_as_a_table() {
        // The leading `|a|b|` block has no delimiter row, so it must not shift
        // the table index — matching the parser's table detection.
        let content = "| a | b |\n| c | d |\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n";
        let out = replace_table_cell(content, 0, 0, 1, 0, "Z").unwrap();
        assert!(out.contains("| a | b |"));
        assert!(out.contains("| c | d |"));
        assert!(out.contains("| Z | 2 |"));
    }

    #[test]
    fn errors_on_out_of_range_column() {
        let content = "| A | B |\n| --- | --- |\n| 1 | 2 |\n";
        let err = replace_table_cell(content, 0, 0, 1, 9, "X").unwrap_err();
        assert!(err.contains("out of range"));
    }

    /// The parser counts a table without outer pipes, and a table nested in
    /// a list item is not a top-level table. A line heuristic disagreed on
    /// both, so the index the app computed from the parser edited a
    /// different table.
    #[test]
    fn tables_are_counted_the_way_the_parser_counts_them() {
        let content = "\
# S

a | b
--|--
1 | 2

- item

  | in | list |
  |----|------|
  | x  | y    |

| C | D |
|---|---|
| 3 | 4 |
";
        // Table 1 is `| C | D |`: the pipe-less one is table 0, and the one
        // inside the list item is not counted.
        let out = replace_table_cell(content, 0, 1, 1, 0, "EDITED").unwrap();
        assert!(out.contains("| EDITED | 4 |"), "{out}");
        assert!(out.contains("1 | 2"));
        assert!(out.contains("| x  | y    |"));

        // And the pipe-less table edits in place.
        let out = replace_table_cell(content, 0, 0, 1, 1, "Z").unwrap();
        assert!(out.contains("\n1 | Z \n"), "{out}");
    }

    /// A table of `cells` (the first row is the header), with or without
    /// outer pipes, between two paragraphs.
    fn table_doc(cells: &[Vec<String>], outer: bool, newline: &str) -> String {
        let row = |cells: &[String]| {
            let inner = cells.join(" | ");
            if outer { format!("| {inner} |") } else { inner }
        };
        let rule = row(&vec!["---".to_string(); cells[0].len()]);
        let mut lines = vec!["Intro.".to_string(), String::new(), row(&cells[0]), rule];
        lines.extend(cells[1..].iter().map(|cells| row(cells)));
        lines.extend([String::new(), "Outro.".to_string(), String::new()]);
        lines.join(newline)
    }

    proptest::proptest! {
        /// An edit changes one line of the document, and putting the cell's
        /// source back gives the document it started from.
        #[test]
        fn a_cell_edit_is_local_and_undoes_exactly(
            cells in proptest::collection::vec(
                proptest::collection::vec("[a-z0-9]{1,6}( [a-z0-9]{1,6})?", 3),
                2..6,
            ),
            outer in proptest::bool::ANY,
            crlf in proptest::bool::ANY,
            pick in (0usize..16, 0usize..3),
            value in "[a-z0-9]{1,8}",
        ) {
            let content = table_doc(&cells, outer, if crlf { "\r\n" } else { "\n" });
            let (row, col) = (pick.0 % cells.len(), pick.1);

            let range = table_cell_range(&content, 0, 0, row, col).unwrap();
            let original = table_cell_source(&content, 0, 0, row, col).unwrap();
            let edited = replace_table_cell(&content, 0, 0, row, col, &value).unwrap();
            let before: Vec<&str> = content.split('\n').collect();
            let after: Vec<&str> = edited.split('\n').collect();
            proptest::prop_assert_eq!(before.len(), after.len());
            let changed = before.iter().zip(&after).filter(|(a, b)| a != b).count();
            proptest::prop_assert!(changed <= 1, "{changed} lines changed:\n{edited}");

            // Undo puts back what was there, where the new source went.
            let written = range.start..range.start + cell_source_for(&value).len();
            proptest::prop_assert_eq!(replace_range(&edited, written, &original), content);
        }
    }

    /// Undo restores a cell from its source text, byte for byte. Restoring
    /// the parser's text instead dropped an escaped pipe's backslash and
    /// split the cell in two.
    #[test]
    fn a_cell_round_trips_through_its_source() {
        let content = "| A | B |\n|---|---|\n| x \\| y | **bold** |\n";
        let original = table_cell_source(content, 0, 0, 1, 0).unwrap();
        assert_eq!(original, " x \\| y ");
        assert_eq!(
            table_cell_source(content, 0, 0, 1, 1).unwrap(),
            " **bold** "
        );

        let range = table_cell_range(content, 0, 0, 1, 0).unwrap();
        let edited = replace_table_cell(content, 0, 0, 1, 0, "new").unwrap();
        let written = range.start..range.start + cell_source_for("new").len();
        assert_eq!(replace_range(&edited, written, &original), content);
    }

    /// Found by the property above: the parser starts a table after its
    /// header's indentation, so once an edit gave a pipe-less header a
    /// leading space, undo put the cell back one space to the right.
    #[test]
    fn an_indented_header_cell_undoes_exactly() {
        let content = "Intro.\n\n a | b\n--- | ---\nc | d\n";
        let original = table_cell_source(content, 0, 0, 0, 0).unwrap();
        assert_eq!(original, " a ");
        let range = table_cell_range(content, 0, 0, 0, 0).unwrap();
        let edited = replace_table_cell(content, 0, 0, 0, 0, "x").unwrap();
        assert_eq!(edited, "Intro.\n\n x | b\n--- | ---\nc | d\n");
        let written = range.start..range.start + cell_source_for("x").len();
        assert_eq!(replace_range(&edited, written, &original), content);
    }

    #[test]
    fn a_fence_that_looks_like_a_table_is_not_one() {
        let content = "```\n| A | B |\n|---|---|\n| 1 | 2 |\n```\n\n| C |\n|---|\n| 3 |\n";
        let out = replace_table_cell(content, 0, 0, 1, 0, "X").unwrap();
        assert!(out.contains("| 1 | 2 |"));
        assert!(out.contains("| X |"));
    }
}
