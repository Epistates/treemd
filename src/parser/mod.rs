//! Markdown parsing and document structure extraction.
//!
//! This module provides functions to parse markdown files and extract
//! their heading structure into a hierarchical tree.
//!
//! All parsing is delegated to `turbovault-parser` for unified, code-block-aware
//! OFM (Obsidian Flavored Markdown) support.

pub mod builder;
pub mod content;
mod document;
mod html_images;
pub mod links;
pub mod output;
pub mod utils;

pub use builder::{build_json_output, build_json_output_with};
pub use content::SlugStyle;
pub use document::{Document, Heading, HeadingNode};
pub use links::{Link, LinkTarget, extract_links};
pub use output::{Block, DocumentOutput, InlineElement, Section};
pub use utils::{parse_inline_html, strip_markdown_inline};

use std::path::Path;

/// The byte range of the frontmatter block at the start of `content`: YAML,
/// from its opening `---` line through the closing line, which has to be
/// exactly `---` or `...`, or TOML, between two `+++` lines as Hugo and Zola
/// write it. A byte order mark may come first. `None` when the document
/// does not open with one.
///
/// Only the start of a document holds frontmatter. A `---` line later on is
/// a rule, and a block of `key: value` lines between two rules is content.
pub fn frontmatter_range(content: &str) -> Option<std::ops::Range<usize>> {
    let start = if content.starts_with('\u{feff}') {
        3
    } else {
        0
    };
    let mut lines = content[start..].split_inclusive('\n');
    let closes: fn(&str) -> bool = match lines.next()?.trim_end() {
        "---" => |line| matches!(line, "---" | "..."),
        TOML_FRONTMATTER => |line| line == TOML_FRONTMATTER,
        _ => return None,
    };
    let mut end = start + content[start..].find('\n')? + 1;
    for (i, line) in lines.enumerate() {
        end += line.len();
        let line = line.trim_end();
        // As pulldown-cmark has it, the block's first line can be neither
        // blank nor its end. A deck that opens with a rule and a blank
        // line, as Marp writes it, is content up to its next rule.
        if i == 0 && (line.is_empty() || closes(line)) {
            return None;
        }
        if closes(line) {
            return Some(start..end);
        }
    }
    None
}

/// The line that opens and closes TOML frontmatter.
const TOML_FRONTMATTER: &str = "+++";

/// Parse a markdown file and extract its structure.
///
/// # Arguments
///
/// * `path` - Path to the markdown file
///
/// # Returns
///
/// A `Document` containing the file content and extracted headings.
///
/// # Errors
///
/// Returns an error if the file cannot be read.
pub fn parse_file(path: &Path) -> std::io::Result<Document> {
    let content = crate::input::read_file(path).map_err(|e| match e {
        crate::input::InputError::Io(e) => e,
        other => std::io::Error::other(other),
    })?;
    Ok(parse_owned(content))
}

/// Parse markdown content and extract headings with byte offsets.
///
/// Uses turbovault-parser for unified markdown parsing with proper
/// code-block awareness and OFM support.
///
/// # Arguments
///
/// * `content` - Markdown content as a string
///
/// # Returns
///
/// A `Document` containing the content and extracted headings with byte offsets.
pub fn parse_markdown(content: &str) -> Document {
    parse_owned(content.to_owned())
}

/// Parse a buffer already owned by the caller without copying its source.
pub fn parse_owned(content: String) -> Document {
    let content = if has_lone_cr(content.as_bytes()) {
        normalize_cr(content.into_bytes())
    } else {
        content
    };
    let headings = parse_document_headings(&content);
    Document::new(content, headings)
}

/// Skip a byte order mark and leading metadata while retaining the byte
/// and line positions of the original document.
pub(crate) fn body_offset(content: &str) -> usize {
    frontmatter_range(content).map_or_else(
        || usize::from(content.starts_with('\u{feff}')) * 3,
        // Keep the closing newline. Otherwise a horizontal rule at the
        // start of the body can open a second metadata block in the parser.
        |range| range.end - usize::from(content[..range.end].ends_with('\n')),
    )
}

fn parse_document_headings(content: &str) -> Vec<Heading> {
    let start = body_offset(content);
    let body = &content[start..];

    let mut headings: Vec<Heading> = turbovault_parser::parse_headings(body)
        .into_iter()
        .map(|h| Heading {
            level: h.level as usize,
            text: h.text,
            offset: h.position.offset,
            source_len: h.position.length,
        })
        .collect();

    // The parser reads any `{...}` that ends a heading as an attribute
    // block and drops it, so `## GET /users/{id}` came back as `GET /users/`
    // and `## JSON {"a": 1}` as `JSON`. Where the block is text, the
    // headings are read again with its closing brace escaped, which is how
    // CommonMark writes a brace that is only a brace. Only the text is taken
    // from that second reading: the offsets stay those of the document.
    if let Some(literal) = with_literal_heading_braces(body, &headings) {
        let reread = turbovault_parser::parse_headings(&literal);
        if reread.len() == headings.len() {
            for (heading, reread) in headings.iter_mut().zip(reread) {
                heading.text = reread.text;
            }
        }
    }

    for heading in &mut headings {
        heading.offset += start;
    }
    headings
}

/// `body` with a backslash before the `}` that ends each heading whose
/// trailing `{...}` block is text, or `None` when no heading has one.
fn with_literal_heading_braces(body: &str, headings: &[Heading]) -> Option<String> {
    let mut closers = headings
        .iter()
        .filter_map(|heading| literal_block_close(body, heading))
        .peekable();
    closers.peek()?;

    let mut literal = String::with_capacity(body.len() + headings.len());
    let mut copied = 0;
    for close in closers {
        literal.push_str(&body[copied..close]);
        literal.push('\\');
        copied = close;
    }
    literal.push_str(&body[copied..]);
    Some(literal)
}

/// Where in `body` the `}` is that closes a trailing `{...}` block the
/// parser takes for attributes though it is text, if `heading` ends in one.
///
/// The block is found the way pulldown-cmark finds it: the heading's text
/// ends in `}` (before any trailing whitespace), and the nearest `{`, `}`,
/// `<`, `>`, backslash or line break before that is a `{`. So `{{name}}`,
/// `{:>8}` and a block followed by more text were never attribute blocks.
fn literal_block_close(body: &str, heading: &Heading) -> Option<usize> {
    let source = &body[heading.offset..heading.offset + heading.source_len];
    // An ATX heading is one line. A setext heading ends with its underline,
    // and its text is the lines before that.
    let source = source.trim_end_matches(['\n', '\r']);
    let text = source.rsplit_once('\n').map_or(source, |(text, _)| text);
    let text = text.trim_end_matches([' ', '\t', '\r']);

    let close = text.strip_suffix('}')?.len();
    let open = text[..close].rfind(['{', '}', '<', '>', '\\', '\n', '\r'])?;
    if !text[open..].starts_with('{') {
        return None;
    }
    // `\{#id}` is the author saying the brace is text. The parser took the
    // block anyway and left the backslash behind as the heading's last
    // character.
    let escaped = text[..open]
        .bytes()
        .rev()
        .take_while(|&b| b == b'\\')
        .count()
        % 2
        == 1;
    (escaped || !is_attribute_block(&text[open + 1..close])).then_some(heading.offset + close)
}

/// Whether the inside of a `{...}` block is heading attributes and nothing
/// else, as Pandoc reads them: `#id`, `.class`, `key=value`, and `-` for an
/// unnumbered heading. pulldown-cmark also takes a bare word for an
/// attribute, which is what made `{id}` and `{"a": 1}` disappear.
fn is_attribute_block(inside: &str) -> bool {
    fn is_name(name: &str) -> bool {
        name.chars().any(char::is_alphanumeric)
            && name
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ':' | '.'))
    }

    let mut tokens = inside.split_ascii_whitespace().peekable();
    tokens.peek().is_some()
        && tokens.all(|token| {
            token == "-"
                || token.strip_prefix(['#', '.']).is_some_and(is_name)
                || token
                    .split_once('=')
                    .is_some_and(|(key, value)| is_name(key) && !value.is_empty())
        })
}

/// `content` with each `\r` that is not part of a `\r\n` made a `\n`.
pub fn lone_cr_to_lf(content: &str) -> std::borrow::Cow<'_, str> {
    if !has_lone_cr(content.as_bytes()) {
        return std::borrow::Cow::Borrowed(content);
    }
    std::borrow::Cow::Owned(normalize_cr(content.as_bytes().to_vec()))
}

fn normalize_cr(mut bytes: Vec<u8>) -> String {
    for i in 0..bytes.len() {
        if bytes[i] == b'\r' && bytes.get(i + 1) != Some(&b'\n') {
            bytes[i] = b'\n';
        }
    }
    // One ASCII byte replaced by another, so still UTF-8.
    String::from_utf8(bytes).expect("ASCII swap keeps UTF-8")
}

/// Whether `bytes` has a `\r` that is not part of a `\r\n`.
pub fn has_lone_cr(bytes: &[u8]) -> bool {
    bytes
        .iter()
        .enumerate()
        .any(|(i, &b)| b == b'\r' && bytes.get(i + 1) != Some(&b'\n'))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Bare CR line endings ran every heading after the first into one
    /// line: `# A\rtext\r## B` listed one heading, `Atext## B`.
    #[test]
    fn bare_cr_ends_a_line() {
        let doc = parse_markdown("# A\rtext\r\r## B\rmore\r\n## C\r\n");
        let texts: Vec<&str> = doc.headings.iter().map(|h| h.text.as_str()).collect();
        assert_eq!(texts, ["A", "B", "C"]);
        // Same length, so offsets index the original.
        assert_eq!(doc.content, "# A\ntext\n\n## B\nmore\r\n## C\r\n");
        assert_eq!(doc.heading_lines(), [1, 4, 6]);
        assert!(!has_lone_cr(b"a\r\nb\n"));
        assert!(has_lone_cr(b"a\rb"));
    }

    /// TOML front matter, as Hugo and Zola write it, was not front matter
    /// here, so each `# comment` in it was a heading of the document.
    #[test]
    fn toml_front_matter_holds_no_headings() {
        let md = "+++\n# a comment\ntitle = \"Post\"\n# another\n+++\n\n# Real\n\n## Also real\n";
        let doc = parse_markdown(md);
        let texts: Vec<&str> = doc.headings.iter().map(|h| h.text.as_str()).collect();
        assert_eq!(texts, ["Real", "Also real"]);
        assert_eq!(frontmatter_range(md), Some(0..md.find("\n# Real").unwrap()));

        // Behind a byte order mark too, as for YAML.
        let with_bom = format!("\u{feff}{md}");
        let doc = parse_markdown(&with_bom);
        assert_eq!(doc.headings.len(), 2);
        assert!(doc.content[doc.headings[0].offset..].starts_with("# Real"));
    }

    /// Each kind of front matter closes with its own marker, and only a
    /// block that is closed counts.
    #[test]
    fn front_matter_closes_with_its_own_marker() {
        assert_eq!(frontmatter_range("+++\na = 1\n+++\nbody"), Some(0..14));
        assert_eq!(frontmatter_range("---\na: 1\n---\nbody"), Some(0..13));
        assert_eq!(frontmatter_range("---\na: 1\n...\nbody"), Some(0..13));
        assert_eq!(frontmatter_range("+++\na = 1\n---\nbody"), None);
        assert_eq!(frontmatter_range("+++\na = 1\n...\nbody"), None);
        assert_eq!(frontmatter_range("---\na: 1\n+++\nbody"), None);
        assert_eq!(frontmatter_range("+++\na = 1\n"), None);
        assert_eq!(frontmatter_range("++++\na = 1\n++++\n"), None);

        // Unclosed, the `#` lines are headings, as they are for the parser.
        let doc = parse_markdown("+++\n# not closed\n\n# Real\n");
        assert_eq!(doc.headings.len(), 2);

        // A block opening on a blank line, or closing at once, is two rules.
        assert_eq!(frontmatter_range("---\n\n# A\n---\n# B\n"), None);
        assert_eq!(frontmatter_range("---\n---\n# A\n"), None);
        assert_eq!(frontmatter_range("+++\n\na = 1\n+++\n"), None);
    }

    /// A Marp deck opens with a rule and a blank line. Read as front
    /// matter, its first slide vanished from the outline and every query.
    #[test]
    fn a_deck_opening_with_a_rule_keeps_its_first_slide() {
        let doc = parse_markdown("---\n\n# Slide 1\n\n---\n\n# Slide 2\n\n---\n\n# Slide 3\n");
        let texts: Vec<_> = doc.headings.iter().map(|h| h.text.as_str()).collect();
        assert_eq!(texts, ["Slide 1", "Slide 2", "Slide 3"]);
        assert_eq!(body_offset(&doc.content), 0);
    }

    #[test]
    fn test_parse_headings() {
        let md = r#"# Title
Some content

## Section 1
More content

### Subsection
Details

## Section 2
End"#;

        let doc = parse_markdown(md);
        assert_eq!(doc.headings.len(), 4);
        assert_eq!(doc.headings[0].level, 1);
        assert_eq!(doc.headings[0].text, "Title");
        assert_eq!(doc.headings[1].level, 2);
        assert_eq!(doc.headings[1].text, "Section 1");
    }

    /// A byte order mark in front of the first heading hid it entirely, so
    /// `-l` dropped it and `-s` could not find it.
    #[test]
    fn a_byte_order_mark_does_not_hide_the_first_heading() {
        let md = "\u{feff}# BOM Title\n\ntext\n\n## Second\n";
        let doc = parse_markdown(md);
        let texts: Vec<_> = doc.headings.iter().map(|h| h.text.as_str()).collect();
        assert_eq!(texts, ["BOM Title", "Second"]);

        // Offsets still index the content as given, BOM included.
        assert!(doc.content[doc.headings[0].offset..].starts_with("# BOM Title"));
        assert!(doc.content[doc.headings[1].offset..].starts_with("## Second"));
        assert!(doc.content.starts_with('\u{feff}'));
    }

    #[test]
    fn test_parse_headings_with_bold() {
        let md = r#"# Title

## **Bold** Section

### Normal Subsection

#### **1. Item** with number"#;

        let doc = parse_markdown(md);
        assert_eq!(doc.headings.len(), 4);

        // Verify bold formatting is stripped from heading text
        assert_eq!(doc.headings[1].text, "Bold Section");
        assert_eq!(doc.headings[3].text, "1. Item with number");
    }

    #[test]
    fn test_headings_store_offsets() {
        let md = r#"# First
Content here

## Second
More content"#;

        let doc = parse_markdown(md);
        assert_eq!(doc.headings.len(), 2);

        // Verify offsets are stored
        assert_eq!(doc.headings[0].offset, 0); // "# First" starts at byte 0
        assert!(doc.headings[1].offset > doc.headings[0].offset);

        // Verify we can use offsets to extract
        let first_heading_text = &md[doc.headings[0].offset..doc.headings[0].offset + 7];
        assert_eq!(first_heading_text, "# First");
    }

    #[test]
    fn test_extract_section_with_bold_headings() {
        let md = r#"# Main

## **Bold** Section
Content of bold section

## Next Section
Other content"#;

        let doc = parse_markdown(md);
        let content = doc.extract_section("Bold Section").unwrap();

        // Should extract only the content between bold section and next section
        assert!(content.contains("Content of bold section"));
        assert!(!content.contains("Other content"));
        assert!(!content.contains("## Next Section"));
    }

    #[test]
    fn test_extract_section_with_numbered_bold_headings() {
        let md = r#"# Architecture

### Core Crates

#### 1. **turbocli-parser** (850 LOC)
Robustly parses POSIX-style help text.

#### 2. **turbocli-config** (400 LOC)
Multi-level configuration loading."#;

        let doc = parse_markdown(md);

        // Test extraction of heading with bold and numbers
        let content = doc.extract_section("1. turbocli-parser (850 LOC)").unwrap();
        assert!(content.contains("Robustly parses"));
        assert!(!content.contains("Multi-level configuration"));

        let content2 = doc.extract_section("2. turbocli-config (400 LOC)").unwrap();
        assert!(content2.contains("Multi-level configuration"));
        assert!(!content2.contains("Robustly parses"));
    }

    #[test]
    fn test_extract_section_at_end_of_document() {
        let md = r#"# First

## Last Section
Final content here
More lines
End of doc"#;

        let doc = parse_markdown(md);
        let content = doc.extract_section("Last Section").unwrap();

        assert!(content.contains("Final content"));
        assert!(content.contains("More lines"));
        assert!(content.contains("End of doc"));
    }
}
