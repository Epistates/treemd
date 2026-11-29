//! Build nested JSON output from document structure

use super::content::{SlugStyle, parse_content};
use super::document::{Document, HeadingNode};
use super::output::*;
use std::path::Path;

/// Build complete JSON output with nested sections and markdown intelligence
pub fn build_json_output(doc: &Document, source_path: Option<&Path>) -> DocumentOutput {
    build_json_output_with(doc, source_path, SlugStyle::default())
}

/// [`build_json_output`], with each section's `id` and `slug` in `slug_style`.
pub fn build_json_output_with(
    doc: &Document,
    source_path: Option<&Path>,
    slug_style: SlugStyle,
) -> DocumentOutput {
    let tree = doc.build_tree();

    // Calculate metadata
    let max_depth = calculate_max_depth(&tree);
    let word_count = count_words(&doc.content);

    let metadata = DocumentMetadata {
        source: source_path.map(|p| p.to_string_lossy().to_string()),
        heading_count: doc.headings.len(),
        max_depth,
        word_count,
    };

    // Build sections with content
    let headings = HeadingFacts {
        lines: doc.heading_lines(),
        slugs: doc.heading_slugs(slug_style),
    };
    let sections = tree
        .iter()
        .map(|node| build_section(node, doc, &headings))
        .collect();

    DocumentOutput {
        document: DocumentRoot {
            metadata,
            preamble: build_preamble(doc),
            sections,
        },
    }
}

/// What the document says before its first heading, past any front matter.
///
/// The output is called the whole document, and was built from the headings
/// alone: an introduction above the first heading appeared nowhere in it,
/// and a document with no headings came out empty.
fn build_preamble(doc: &Document) -> Option<Preamble> {
    let end = doc
        .headings
        .first()
        .map_or(doc.content.len(), |heading| heading.offset);
    let start = super::frontmatter_range(&doc.content)
        .map_or(0, |range| range.end)
        .min(end);
    let text = &doc.content[start..end];
    let raw = text.trim();
    if raw.is_empty() {
        return None;
    }
    let offset = start + (text.len() - text.trim_start().len());
    let line = 1 + doc.content[..offset].matches('\n').count();
    Some(Preamble {
        position: Position { line, offset },
        content: Content {
            raw: raw.to_string(),
            blocks: parse_content(raw, line),
        },
    })
}

/// What each heading needs from the whole document, by heading index.
struct HeadingFacts {
    lines: Vec<usize>,
    slugs: Vec<String>,
}

fn build_section(node: &HeadingNode, doc: &Document, headings: &HeadingFacts) -> Section {
    let heading = &node.heading;
    let lines = &headings.lines;

    // Extract content for this section
    let (raw_content, offset, line) = extract_section_content(doc, node.index, lines[node.index]);

    // Parse content into blocks
    let blocks = parse_content(&raw_content, line);

    // Build child sections
    let children = node
        .children
        .iter()
        .map(|child| build_section(child, doc, headings))
        .collect();

    let slug = &headings.slugs[node.index];
    Section {
        id: slug.clone(),
        level: heading.level,
        title: heading.text.clone(),
        slug: slug.clone(),
        position: Position { line, offset },
        content: Content {
            raw: raw_content,
            blocks,
        },
        children,
    }
}

/// Extract the raw body of section `idx` for nested JSON output.
///
/// Bounds the body at the *next heading of any level* (child sections are
/// emitted separately in the `children` array), and shares `Document::body_start`
/// so CRLF, setext underlines, and EOF headings are handled correctly.
///
/// Returns `(raw_body, body_offset, body_line)`, given the 1-indexed line the
/// heading sits on.
fn extract_section_content(
    doc: &Document,
    idx: usize,
    heading_line: usize,
) -> (String, usize, usize) {
    let offset = doc.headings[idx].offset;
    let end = doc.section_end_any(idx);
    let content_start = doc.body_start(idx).min(end);

    // The body is reported trimmed, so its offset and line are those of its
    // first non-blank text. Given the line right after the heading instead,
    // every block's line numbers were off by the blank lines in between,
    // which is nearly always one.
    let body = &doc.content[content_start..end];
    let lead = body.len() - body.trim_start().len();
    let body_start = content_start + lead;

    // The body starts on the line after the heading's last line, which for a
    // setext heading is its underline, two lines down rather than one.
    let body_line = heading_line + doc.content[offset..body_start].matches('\n').count();

    (body.trim().to_string(), body_start, body_line)
}

fn calculate_max_depth(tree: &[HeadingNode]) -> usize {
    tree.iter()
        .map(|node| 1 + calculate_max_depth(&node.children))
        .max()
        .unwrap_or(0)
}

fn count_words(content: &str) -> usize {
    content.split_whitespace().count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_markdown;

    // ---------- section body bounding (via parse_markdown + builder) ----------

    /// Helper: build the JSON output and return the raw body of the first
    /// top-level section.
    fn first_section_raw(md: &str) -> String {
        let doc = parse_markdown(md);
        let out = build_json_output(&doc, None);
        out.document.sections[0].content.raw.clone()
    }

    /// Block lines were counted from the line after the heading, while the
    /// body they were counted in had its leading blank lines trimmed off.
    #[test]
    fn block_lines_are_the_lines_in_the_file() {
        for (md, start) in [
            ("# A\n\n```rs\nx\n```\n", 3),
            ("# A\n\n\n\n```rs\nx\n```\n", 5),
            ("Setext\n======\n\n```rs\nx\n```\n", 4),
        ] {
            let out = serde_json::to_value(build_json_output(&parse_markdown(md), None)).unwrap();
            let block = &out["document"]["sections"][0]["content"]["blocks"][0];
            assert_eq!(block["start_line"], start, "{md:?}: {block}");
            assert_eq!(block["end_line"], start + 2, "{md:?}: {block}");
        }
    }

    /// A lone `\r` after a setext underline sent the body start past the
    /// next heading, and slicing the body panicked.
    #[test]
    fn a_lone_carriage_return_does_not_panic() {
        for md in ["v\n-\r#", "#\rx\n-"] {
            let _ = build_json_output(&parse_markdown(md), None);
        }
    }

    /// A section before a heading nested in a quote or a list item ended at
    /// the heading's `#`, keeping the line's `>` or `-`.
    #[test]
    fn a_section_does_not_end_with_the_next_heading_markers() {
        for md in ["# A\n\ntext\n\n> # Q\n> body\n", "# A\n\ntext\n\n- # Q\n"] {
            assert_eq!(first_section_raw(md), "text", "{md:?}");
        }
    }

    #[test]
    fn section_body_stops_at_first_child_heading() {
        // The nested builder bounds a parent's raw body at the next heading of
        // any level; the child body is emitted separately.
        let md = "# Top\npara one\nmore text\n## Subsection\nbody\n";
        let raw = first_section_raw(md);
        assert!(raw.contains("para one"));
        assert!(raw.contains("more text"));
        assert!(!raw.contains("Subsection"));
        assert!(!raw.contains("body"));
    }

    #[test]
    fn section_body_no_child_heading_takes_rest_of_doc() {
        let md = "# Top\njust a paragraph\nwith two lines\n";
        let raw = first_section_raw(md);
        assert!(raw.contains("just a paragraph"));
        assert!(raw.contains("with two lines"));
    }

    #[test]
    fn section_body_keeps_heading_inside_code_block() {
        // A `# fake heading` inside a fenced block must NOT split the section —
        // turbovault's heading parser is code-block aware, so it is not a heading.
        let md = "# Top\nintro\n\n```rust\n# fake heading\nlet x = 1;\n```\n\n## real heading\n";
        let raw = first_section_raw(md);
        assert!(raw.contains("# fake heading"));
        assert!(!raw.contains("real heading"));
    }

    #[test]
    fn section_body_keeps_indented_code_fence_content() {
        let md = "# Top\nintro\n  ```\n# fake\n  ```\n## real\n";
        let raw = first_section_raw(md);
        assert!(raw.contains("# fake"));
        assert!(!raw.contains("real"));
    }

    // ---------- count_words ----------

    #[test]
    fn count_words_basic() {
        assert_eq!(count_words(""), 0);
        assert_eq!(count_words("one"), 1);
        assert_eq!(count_words("one two three"), 3);
        assert_eq!(count_words("  leading and  trailing  "), 3);
        assert_eq!(count_words("with\nnewlines\nand\ttabs"), 4);
    }

    // ---------- calculate_max_depth ----------

    #[test]
    fn calculate_max_depth_empty_is_zero() {
        assert_eq!(calculate_max_depth(&[]), 0);
    }

    #[test]
    fn calculate_max_depth_counts_deepest_branch() {
        // Build a tree manually:
        // A
        //  ├── B
        //  └── C
        //       └── D
        let tree = parse_markdown("# A\n## B\n## C\n### D\n").build_tree();
        // Depth: A(1) → C(2) → D(3) = 3.
        assert_eq!(calculate_max_depth(&tree), 3);
    }

    // ---------- build_json_output (end-to-end) ----------

    #[test]
    fn build_json_output_metadata_and_shape() {
        let md = "# Top\nintro\n\n## Sub\nsub body\nmore\n";
        let doc = parse_markdown(md);
        let out = build_json_output(&doc, None);

        assert!(out.document.metadata.source.is_none());
        assert_eq!(out.document.metadata.heading_count, 2);
        assert_eq!(out.document.metadata.max_depth, 2);
        assert!(out.document.metadata.word_count > 0);

        assert_eq!(out.document.sections.len(), 1);
        let top = &out.document.sections[0];
        assert_eq!(top.title, "Top");
        assert_eq!(top.level, 1);
        assert_eq!(top.children.len(), 1);
        assert_eq!(top.children[0].title, "Sub");
    }

    #[test]
    fn build_json_output_records_source_path() {
        let doc = parse_markdown("# X\n");
        let p = std::path::Path::new("/tmp/example.md");
        let out = build_json_output(&doc, Some(p));
        assert_eq!(
            out.document.metadata.source.as_deref(),
            Some("/tmp/example.md")
        );
    }

    #[test]
    fn build_json_output_section_raw_excludes_children() {
        // Section "A" raw content should NOT include child "A1" body —
        // children are emitted separately via the children array.
        let md = "# A\nA-body\n\n## A1\nA1-body\n";
        let doc = parse_markdown(md);
        let out = build_json_output(&doc, None);
        let a = &out.document.sections[0];
        assert!(a.content.raw.contains("A-body"));
        assert!(
            !a.content.raw.contains("A1-body"),
            "child body leaked into parent raw"
        );
        assert_eq!(a.children[0].content.raw.trim(), "A1-body");
    }

    /// With GitHub's slugs, repeated headings get unique ids, and the ids
    /// are GitHub's. The default keeps treemd's, where they repeat.
    #[test]
    fn github_slugs_number_repeated_headings() {
        let doc = parse_markdown("# Setup\n## snake_case\n# Setup\n");
        let ids = |style| -> Vec<String> {
            let out = build_json_output_with(&doc, None, style);
            let mut ids = Vec::new();
            for section in &out.document.sections {
                ids.push(section.id.clone());
                ids.extend(section.children.iter().map(|c| c.slug.clone()));
            }
            ids
        };
        assert_eq!(ids(SlugStyle::Github), ["setup", "snake_case", "setup-1"]);
        assert_eq!(ids(SlugStyle::Treemd), ["setup", "snakecase", "setup"]);
    }

    #[test]
    fn build_json_output_slugifies_titles() {
        let doc = parse_markdown("# Hello, World!\n");
        let out = build_json_output(&doc, None);
        let s = &out.document.sections[0];
        assert_eq!(s.title, "Hello, World!");
        // Just sanity-check the slug is lowercase and has no spaces/punct.
        assert!(!s.slug.contains(' '));
        assert!(!s.slug.contains(','));
        assert_eq!(s.slug, s.id);
    }

    #[test]
    fn build_json_output_position_line_is_1_indexed() {
        // First heading on line 1 → reported line of the *content* should be > 1
        // (build_section returns line + 1 for the section content start).
        let md = "# Top\nbody\n";
        let doc = parse_markdown(md);
        let out = build_json_output(&doc, None);
        assert!(out.document.sections[0].position.line >= 2);
    }

    /// The output was built from the headings alone, so what a document
    /// says before its first heading appeared nowhere in it.
    #[test]
    fn what_comes_before_the_first_heading_is_in_the_output() {
        let doc = parse_markdown("---\ntitle: t\n---\n\nintro text\n\n# A\n\nbody\n");
        let out = build_json_output(&doc, None);
        let preamble = out.document.preamble.expect("a preamble");
        assert_eq!(preamble.content.raw, "intro text");
        assert_eq!(preamble.position.line, 5);
        assert_eq!(&doc.content[preamble.position.offset..][..5], "intro");
        assert_eq!(out.document.sections.len(), 1);

        // A document of no headings is all preamble.
        let doc = parse_markdown("just text\n");
        let out = build_json_output(&doc, None);
        assert_eq!(out.document.preamble.unwrap().content.raw, "just text");
        assert!(out.document.sections.is_empty());

        // With nothing before the first heading the key is left out, so
        // the output is what it was.
        let doc = parse_markdown("# A\n\nbody\n");
        let json = serde_json::to_string(&build_json_output(&doc, None)).unwrap();
        assert!(!json.contains("preamble"), "{json}");
    }
}
