//! Interactive element navigation system
//!
//! Provides modal navigation through all interactive elements in markdown:
//! - Details blocks (expand/collapse)
//! - Links (follow/copy)
//! - Checkboxes (toggle/save)
//! - Code blocks (copy)
//! - Tables (navigate cells)
//! - Images (view info)

use crate::parser::output::{Block, InlineElement};
use crate::parser::{Link, LinkTarget};
use std::collections::HashMap;

// Sub-index encoding constants for nested elements within list items
// Format: item_idx * ITEM_MULTIPLIER + nested_idx * NESTED_MULTIPLIER + TYPE_OFFSET
/// Multiplier for list item index in sub_idx encoding
pub const ITEM_MULTIPLIER: usize = 10000;
/// Multiplier for nested block index within a list item
pub const NESTED_MULTIPLIER: usize = 10;
/// Offset for inline links within list items (item_idx * 1000 + inline_idx + LINK_OFFSET)
pub const LINK_OFFSET: usize = 100;
/// Multiplier for link encoding (different from nested blocks)
pub const LINK_ITEM_MULTIPLIER: usize = 1000;
/// Offset for code blocks nested in list items
pub const CODE_BLOCK_OFFSET: usize = 5000;
/// Offset for tables nested in list items
pub const TABLE_OFFSET: usize = 6000;
/// Offset for images nested in list items
pub const IMAGE_OFFSET: usize = 7000;
/// Offset for images carried in a list item's own inline run, which is a
/// different position from an image in one of its nested blocks and so needs
/// its own range.
pub const INLINE_IMAGE_OFFSET: usize = 8000;

/// Placeholder lines reserved for block-level images in rendered output.
/// 1 label line + IMAGE_PLACEHOLDER_LINES blank lines = BLOCK_IMAGE_TOTAL_LINES.
pub const IMAGE_PLACEHOLDER_LINES: usize = 16;
pub const BLOCK_IMAGE_TOTAL_LINES: usize = 1 + IMAGE_PLACEHOLDER_LINES; // 17

/// Placeholder lines reserved for paragraphs containing inline images.
/// 1 text line + PARAGRAPH_IMAGE_PLACEHOLDER_LINES blank lines = PARAGRAPH_WITH_IMAGE_TOTAL_LINES.
pub const PARAGRAPH_IMAGE_PLACEHOLDER_LINES: usize = 13;
pub const PARAGRAPH_WITH_IMAGE_TOTAL_LINES: usize = 1 + PARAGRAPH_IMAGE_PLACEHOLDER_LINES; // 14

/// What of a section the terminal is shown as pictures. The element index
/// and the renderer are both given it, so they reserve the same rows.
///
/// Rows were reserved for every image and every mermaid block, drawn or
/// not. An image that cannot be drawn (a badge fetched from the web, any
/// image with `--no-images` or in a terminal without graphics) left thirteen
/// blank rows under its paragraph, and a diagram left its header and up to
/// a hundred and twenty, with its source nowhere to be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pictures {
    /// The sources, as written, of the images that are drawn. Any other
    /// image is named by its alt text, on the line it is written in.
    pub images: std::collections::HashSet<String>,
    /// Whether mermaid diagrams are drawn. Where they are not, a diagram is
    /// shown as its source, the code it is.
    pub diagrams: bool,
    /// The rows of each diagram drawn so far, by the hash of its source.
    pub diagram_rows: HashMap<u64, usize>,
    /// The diagrams that could not be drawn, which are shown as source too.
    pub failed_diagrams: std::collections::HashSet<u64>,
}

impl Pictures {
    /// Every image and diagram of `blocks` drawn, for a test of the rows
    /// they are given.
    #[cfg(test)]
    pub fn all_of(blocks: &[Block]) -> Self {
        Self {
            images: image_sources(blocks).map(str::to_string).collect(),
            diagrams: true,
            ..Self::default()
        }
    }

    /// Whether the image written as `src` is drawn.
    pub fn shows(&self, src: &str) -> bool {
        self.images.contains(src)
    }

    /// Whether any image among `inline` is drawn, which is what gives a
    /// paragraph or a list item rows to draw into.
    ///
    /// A list item's `inline` is the complete run for the item: the parser
    /// lifts the inline elements of its nested blocks into it too, so this
    /// covers `- item ![a](a.png)` and an image in an indented continuation
    /// alike.
    pub fn shows_any(&self, inline: &[InlineElement]) -> bool {
        inline
            .iter()
            .any(|e| matches!(e, InlineElement::Image { src, .. } if self.shows(src)))
    }

    /// The rows a fenced block is given for its diagram, when it is a
    /// mermaid block that is drawn as one: its measured height once it has
    /// been drawn, an estimate from its source until then.
    pub fn diagram_rows(&self, language: Option<&str>, source: &str) -> Option<usize> {
        #[cfg(all(feature = "mermaid", unix))]
        if self.diagrams && language == Some("mermaid") {
            let hash = mermaid_hash(source);
            if !self.failed_diagrams.contains(&hash) {
                return Some(
                    self.diagram_rows
                        .get(&hash)
                        .copied()
                        .unwrap_or_else(|| mermaid_placeholder_lines(source)),
                );
            }
        }
        let _ = (language, source);
        None
    }

    /// The lines a fenced block is drawn on: a diagram's header and its
    /// rows, or the code between its two fences.
    pub fn code_lines(&self, language: Option<&str>, content: &str) -> usize {
        match self.diagram_rows(language, content) {
            Some(rows) => 1 + rows,
            None => 2 + content.lines().count(),
        }
    }

    /// A number that changes when what is drawn does, for a cache key.
    pub fn key(&self) -> u64 {
        use std::hash::{Hash, Hasher};

        fn one(parts: impl Hash) -> u64 {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            parts.hash(&mut hasher);
            hasher.finish()
        }

        // HashSet/HashMap iteration order is not stable enough for a cache
        // key. Combine per-entry hashes commutatively instead of sorting
        // vectors of references on every frame.
        let mut images = 0u64;
        for image in &self.images {
            images = images.wrapping_add(one(image));
        }
        let mut rows = 0u64;
        for (hash, row_count) in &self.diagram_rows {
            rows = rows.wrapping_add(one((hash, row_count)));
        }
        let mut failed = 0u64;
        for hash in &self.failed_diagrams {
            failed = failed.wrapping_add(one(hash));
        }
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        (
            self.images.len(),
            images,
            self.diagrams,
            self.diagram_rows.len(),
            rows,
            self.failed_diagrams.len(),
            failed,
        )
            .hash(&mut hasher);
        hasher.finish()
    }
}

/// The source of each image that may be given rows of its own: one in a
/// top-level paragraph or list item, or a top-level image block.
pub(crate) fn image_sources(blocks: &[Block]) -> impl Iterator<Item = &str> {
    fn of(inline: &[InlineElement]) -> impl Iterator<Item = &str> {
        inline.iter().filter_map(|e| match e {
            InlineElement::Image { src, .. } => Some(src.as_str()),
            _ => None,
        })
    }
    blocks
        .iter()
        .flat_map(|block| -> Box<dyn Iterator<Item = &str>> {
            match block {
                Block::Paragraph { inline, .. } => Box::new(of(inline)),
                Block::List { items, .. } => {
                    Box::new(items.iter().flat_map(|item| of(&item.inline)))
                }
                Block::Image { src, .. } => Box::new(std::iter::once(src.as_str())),
                _ => Box::new(std::iter::empty()),
            }
        })
}

/// Compute the hash key for a mermaid source string (mirrors App::mermaid_source_hash).
#[cfg(all(feature = "mermaid", unix))]
fn mermaid_hash(source: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    source.hash(&mut hasher);
    hasher.finish()
}

/// Estimate placeholder lines for a mermaid diagram based on its source content.
///
/// Counts significant lines (nodes, edges, labels) and multiplies by a per-line
/// row estimate. Clamped to a sensible min/max so simple diagrams don't waste
/// space and very complex ones still fit.
#[cfg(all(feature = "mermaid", unix))]
pub fn mermaid_placeholder_lines(source: &str) -> usize {
    let node_lines = source
        .lines()
        .filter(|l| {
            let t = l.trim();
            if t.is_empty() || t.starts_with("%%") {
                return false;
            }
            let first = t.split_whitespace().next().unwrap_or("");
            !matches!(
                first,
                "graph"
                    | "flowchart"
                    | "sequenceDiagram"
                    | "classDiagram"
                    | "stateDiagram"
                    | "stateDiagram-v2"
                    | "gantt"
                    | "pie"
                    | "gitGraph"
                    | "erDiagram"
                    | "journey"
                    | "mindmap"
                    | "timeline"
                    | "xychart-beta"
                    | "block-beta"
                    | "packet-beta"
                    | "sankey-beta"
                    | "quadrantChart"
            )
        })
        .count();
    // ~5 terminal rows per meaningful source line; min 25, max 120
    (node_lines * 5).clamp(25, 120)
}

// Sub-index encoding constants for nested elements within details blocks
/// Base offset for elements nested inside details blocks
pub const DETAILS_NESTED_BASE: usize = 100000;
/// Multiplier for nested block index within details
pub const DETAILS_NESTED_MULTIPLIER: usize = 100;

/// Interactive navigation state
#[derive(Debug, Clone)]
pub struct InteractiveState {
    /// All interactive elements in current view
    pub elements: Vec<InteractiveElement>,
    /// Current selected element index
    pub current_index: Option<usize>,
    /// Per-element state (expanded/collapsed, selected cell, etc.)
    pub element_states: HashMap<ElementId, ElementState>,
    /// Current detail navigation mode (for tables/lists)
    pub detail_mode: Option<DetailMode>,
    /// Rows the last `index_elements` pass walked over.
    ///
    /// Every element's `line_range` is an offset into this, so it has to equal
    /// the number of rows the renderer emits for the same document. `ui` has a
    /// test that holds the two together; without it the two drift silently and
    /// the viewport scrolls to the wrong place.
    pub total_lines: usize,
    /// The line each top-level block was counted at, which places each
    /// element relative to its own block once the renderer reports where the
    /// block was really drawn.
    pub block_lines: Vec<usize>,
}

/// Unique identifier for an element
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ElementId {
    /// Block index in parsed content
    pub block_idx: usize,
    /// Sub-item index for lists, cells in tables
    pub sub_idx: Option<usize>,
}

impl ElementId {
    pub fn new(block_idx: usize, sub_idx: Option<usize>) -> Self {
        Self { block_idx, sub_idx }
    }
}

/// An interactive element that can be navigated to and acted upon
#[derive(Debug, Clone)]
pub struct InteractiveElement {
    pub id: ElementId,
    pub element_type: ElementType,
    /// Line range in rendered content (for scroll-to-view)
    pub line_range: (usize, usize),
}

/// Types of interactive elements
#[derive(Debug, Clone)]
pub enum ElementType {
    Details {
        summary: String,
        block_idx: usize,
    },
    Link {
        link: Link,
        /// Position in rendered content for highlighting
        line_idx: usize,
    },
    Checkbox {
        content: String,
        checked: bool,
        /// Block index and item index within the list
        block_idx: usize,
        item_idx: usize,
    },
    CodeBlock {
        language: Option<String>,
        content: String,
        block_idx: usize,
    },
    Table {
        rows: usize,
        cols: usize,
        block_idx: usize,
    },
    Image {
        alt: String,
        src: String,
        block_idx: usize,
    },
}

/// Per-element state
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ElementState {
    Details {
        expanded: bool,
    },
    Table {
        selected_row: usize,
        selected_col: usize,
    },
    List {
        selected_item: usize,
    },
}

/// Fine-grained navigation mode for complex elements
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum DetailMode {
    Table { element_idx: usize },
    List { element_idx: usize },
}

impl InteractiveState {
    pub fn new() -> Self {
        Self {
            elements: Vec::new(),
            current_index: None,
            element_states: HashMap::new(),
            detail_mode: None,
            total_lines: 0,
            block_lines: Vec::new(),
        }
    }

    /// Hash of the per-element state the renderer reads, independent of
    /// `HashMap` iteration order. Formatting the map with `Debug` allocated
    /// and could produce a different key for the same state.
    pub fn render_state_key(&self) -> u64 {
        use std::hash::{Hash, Hasher};

        let mut states = 0u64;
        for (id, state) in &self.element_states {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            (id, state).hash(&mut hasher);
            states = states.wrapping_add(hasher.finish());
        }
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        (self.element_states.len(), states, &self.detail_mode).hash(&mut hasher);
        hasher.finish()
    }

    /// Build element index from parsed blocks
    ///
    /// WikiLinks are preprocessed into standard markdown links with `wikilink:` URL prefix,
    /// so they are detected during Block parsing along with regular links.
    pub fn index_elements(&mut self, blocks: &[Block], pictures: &Pictures) {
        self.elements.clear();
        self.block_lines.clear();
        let mut current_line = 0;

        for (block_idx, block) in blocks.iter().enumerate() {
            let start_line = current_line;
            self.block_lines.push(current_line);

            match block {
                Block::Details {
                    summary,
                    blocks: nested,
                    ..
                } => {
                    // Add details block as interactive element
                    let id = ElementId {
                        block_idx,
                        sub_idx: None,
                    };

                    let is_expanded = self.is_details_expanded(id);

                    // Count lines for this details block
                    let lines = 1 + if is_expanded {
                        count_block_lines(nested, pictures)
                    } else {
                        0
                    };

                    self.elements.push(InteractiveElement {
                        id,
                        element_type: ElementType::Details {
                            summary: summary.clone(),
                            block_idx,
                        },
                        line_range: (start_line, start_line + lines),
                    });

                    // Initialize state if not exists, replacing any stale entry
                    // from a previous section that mapped this `block_idx` to a
                    // non-Details variant (e.g., Table). Without this, a stale
                    // `Table` state silently blocks `toggle_details` since it
                    // only matches `Details {..}`.
                    if !matches!(
                        self.element_states.get(&id),
                        Some(ElementState::Details { .. })
                    ) {
                        self.element_states
                            .insert(id, ElementState::Details { expanded: false });
                    }

                    current_line += 1; // Details summary line

                    // If expanded, index nested interactive elements
                    if is_expanded {
                        for (nested_idx, nested_block) in nested.iter().enumerate() {
                            let nested_start_line = current_line;
                            let nested_base =
                                DETAILS_NESTED_BASE + nested_idx * DETAILS_NESTED_MULTIPLIER;

                            match nested_block {
                                Block::Table { headers, rows, .. } => {
                                    let nested_id = ElementId {
                                        block_idx,
                                        sub_idx: Some(nested_base + TABLE_OFFSET),
                                    };

                                    // Renderer emits: top border + header + separator + rows + bottom border
                                    let table_lines = 4 + rows.len();

                                    self.elements.push(InteractiveElement {
                                        id: nested_id,
                                        element_type: ElementType::Table {
                                            rows: rows.len(),
                                            cols: headers.len(),
                                            block_idx,
                                        },
                                        line_range: (
                                            nested_start_line,
                                            nested_start_line + table_lines,
                                        ),
                                    });

                                    if !matches!(
                                        self.element_states.get(&nested_id),
                                        Some(ElementState::Table { .. })
                                    ) {
                                        self.element_states.insert(
                                            nested_id,
                                            ElementState::Table {
                                                selected_row: 0,
                                                selected_col: 0,
                                            },
                                        );
                                    }

                                    current_line += table_lines;
                                }
                                Block::Code {
                                    language, content, ..
                                } => {
                                    let nested_id = ElementId {
                                        block_idx,
                                        sub_idx: Some(nested_base + CODE_BLOCK_OFFSET),
                                    };

                                    // The code it is: only a top-level mermaid block
                                    // is drawn as a diagram.
                                    let code_lines = 2 + content.lines().count();

                                    self.elements.push(InteractiveElement {
                                        id: nested_id,
                                        element_type: ElementType::CodeBlock {
                                            language: language.clone(),
                                            content: content.clone(),
                                            block_idx,
                                        },
                                        line_range: (
                                            nested_start_line,
                                            nested_start_line + code_lines,
                                        ),
                                    });

                                    current_line += code_lines;
                                }
                                Block::Image { alt, src, .. } => {
                                    let nested_id = ElementId {
                                        block_idx,
                                        sub_idx: Some(nested_base + IMAGE_OFFSET),
                                    };

                                    self.elements.push(InteractiveElement {
                                        id: nested_id,
                                        element_type: ElementType::Image {
                                            alt: alt.clone(),
                                            src: src.clone(),
                                            block_idx,
                                        },
                                        line_range: (nested_start_line, nested_start_line + 1),
                                    });

                                    current_line += 1;
                                }
                                Block::Paragraph { inline, .. } => {
                                    // Extract links from nested paragraphs
                                    for (inline_idx, inline_elem) in inline.iter().enumerate() {
                                        if let InlineElement::Link { text, url, .. } = inline_elem {
                                            let nested_id = ElementId {
                                                block_idx,
                                                sub_idx: Some(
                                                    nested_base + LINK_OFFSET + inline_idx,
                                                ),
                                            };

                                            let target = LinkTarget::from_url(url, text);

                                            self.elements.push(InteractiveElement {
                                                id: nested_id,
                                                element_type: ElementType::Link {
                                                    link: Link::new(text.clone(), target, 0),
                                                    line_idx: nested_start_line,
                                                },
                                                line_range: (
                                                    nested_start_line,
                                                    nested_start_line + 1,
                                                ),
                                            });
                                        }
                                    }
                                    current_line += 1;
                                }
                                _ => {
                                    // Other block types - just count lines
                                    current_line +=
                                        count_single_block_lines(nested_block, pictures);
                                }
                            }
                        }
                    }
                }
                Block::Paragraph { inline, .. } => {
                    // Extract links and images from inline elements. An
                    // image that is drawn is given rows under the text.
                    let lines = if pictures.shows_any(inline) {
                        PARAGRAPH_WITH_IMAGE_TOTAL_LINES
                    } else {
                        1
                    };
                    for (inline_idx, inline_elem) in inline.iter().enumerate() {
                        if let InlineElement::Link { text, url, .. } = inline_elem {
                            let id = ElementId {
                                block_idx,
                                sub_idx: Some(inline_idx),
                            };

                            // Parse link target
                            let target = LinkTarget::from_url(url, text);

                            self.elements.push(InteractiveElement {
                                id,
                                element_type: ElementType::Link {
                                    link: Link::new(text.clone(), target, 0),
                                    line_idx: current_line,
                                },
                                line_range: (current_line, current_line + 1),
                            });
                        } else if let InlineElement::Image { alt, src, .. } = inline_elem {
                            let id = ElementId {
                                block_idx,
                                sub_idx: Some(inline_idx),
                            };

                            self.elements.push(InteractiveElement {
                                id,
                                element_type: ElementType::Image {
                                    alt: alt.clone(),
                                    src: src.clone(),
                                    block_idx,
                                },
                                line_range: (current_line, current_line + lines),
                            });
                        }
                    }
                    current_line += lines;
                }
                Block::List { items, .. } => {
                    // Extract checkboxes and links from list items
                    for (item_idx, item) in items.iter().enumerate() {
                        let item_start_line = current_line;

                        if let Some(checked) = item.checked {
                            let id = ElementId {
                                block_idx,
                                sub_idx: Some(item_idx),
                            };

                            self.elements.push(InteractiveElement {
                                id,
                                element_type: ElementType::Checkbox {
                                    content: item.content.clone(),
                                    checked,
                                    block_idx,
                                    item_idx,
                                },
                                line_range: (current_line, current_line + 1),
                            });
                        }

                        // Extract links from list items (e.g., TOC links)
                        // The parser provides line_offset for links inside list items
                        for (inline_idx, inline_elem) in item.inline.iter().enumerate() {
                            if let InlineElement::Link {
                                text,
                                url,
                                line_offset,
                                ..
                            } = inline_elem
                            {
                                // Use a composite sub_idx to differentiate from checkboxes
                                let id = ElementId {
                                    block_idx,
                                    sub_idx: Some(
                                        item_idx * LINK_ITEM_MULTIPLIER + inline_idx + LINK_OFFSET,
                                    ),
                                };

                                // Use parser-provided line_offset (0 for first line, 1 for second, etc.)
                                let offset = line_offset.unwrap_or(0);
                                let link_line = item_start_line + offset;

                                // Parse link target
                                let target = LinkTarget::from_url(url, text);

                                self.elements.push(InteractiveElement {
                                    id,
                                    element_type: ElementType::Link {
                                        link: Link::new(text.clone(), target, 0),
                                        line_idx: link_line,
                                    },
                                    line_range: (link_line, link_line + 1),
                                });
                            }
                        }

                        // Account for all lines in this item (main + nested)
                        let item_line_count = item.content.lines().count().max(1);
                        current_line += item_line_count;

                        // Images in the item's own inline run. `render_inline_images`
                        // positions from this range and skips anything shorter than
                        // three rows, so the range has to span the placeholder the
                        // renderer reserves or the image is silently dropped. One
                        // that is not drawn is on the item's own row, by its name.
                        let shown = pictures.shows_any(&item.inline);
                        let image_rows = if shown {
                            (
                                current_line,
                                current_line + PARAGRAPH_IMAGE_PLACEHOLDER_LINES,
                            )
                        } else {
                            (item_start_line, item_start_line + 1)
                        };
                        for (inline_idx, inline_elem) in item.inline.iter().enumerate() {
                            let InlineElement::Image { alt, src, .. } = inline_elem else {
                                continue;
                            };
                            let id = ElementId {
                                block_idx,
                                sub_idx: Some(
                                    item_idx * ITEM_MULTIPLIER
                                        + inline_idx * NESTED_MULTIPLIER
                                        + INLINE_IMAGE_OFFSET,
                                ),
                            };
                            self.elements.push(InteractiveElement {
                                id,
                                element_type: ElementType::Image {
                                    alt: alt.clone(),
                                    src: src.clone(),
                                    block_idx,
                                },
                                line_range: image_rows,
                            });
                        }
                        if shown {
                            current_line += PARAGRAPH_IMAGE_PLACEHOLDER_LINES;
                        }

                        // Process nested blocks within list items (code blocks, tables, etc.)
                        for (nested_idx, nested_block) in item.blocks.iter().enumerate() {
                            let nested_start_line = current_line;
                            let nested_base =
                                item_idx * ITEM_MULTIPLIER + nested_idx * NESTED_MULTIPLIER;
                            match nested_block {
                                Block::Code {
                                    language, content, ..
                                } => {
                                    let id = ElementId {
                                        block_idx,
                                        sub_idx: Some(nested_base + CODE_BLOCK_OFFSET),
                                    };

                                    // The code it is: only a top-level mermaid block
                                    // is drawn as a diagram.
                                    let lines = 2 + content.lines().count();

                                    self.elements.push(InteractiveElement {
                                        id,
                                        element_type: ElementType::CodeBlock {
                                            language: language.clone(),
                                            content: content.clone(),
                                            block_idx,
                                        },
                                        line_range: (nested_start_line, nested_start_line + lines),
                                    });

                                    current_line += lines;
                                }
                                Block::Table { headers, rows, .. } => {
                                    let id = ElementId {
                                        block_idx,
                                        sub_idx: Some(nested_base + TABLE_OFFSET),
                                    };

                                    // Renderer emits: top border + header + separator + rows + bottom border
                                    let lines = 4 + rows.len();

                                    self.elements.push(InteractiveElement {
                                        id,
                                        element_type: ElementType::Table {
                                            rows: rows.len(),
                                            cols: headers.len(),
                                            block_idx,
                                        },
                                        line_range: (nested_start_line, nested_start_line + lines),
                                    });

                                    if !matches!(
                                        self.element_states.get(&id),
                                        Some(ElementState::Table { .. })
                                    ) {
                                        self.element_states.insert(
                                            id,
                                            ElementState::Table {
                                                selected_row: 0,
                                                selected_col: 0,
                                            },
                                        );
                                    }

                                    current_line += lines;
                                }
                                // Not registered here. The item's own inline run
                                // already carries every image in the item, at
                                // any depth, and that is where the element and
                                // its reserved rows come from. Claiming it here
                                // as well would report the image twice, which is
                                // the same trap the query side hit.
                                Block::Image { .. } => {
                                    current_line += 1;
                                }
                                _ => {
                                    // Non-interactive nested blocks
                                    current_line +=
                                        count_single_block_lines(nested_block, pictures);
                                }
                            }
                        }
                    }
                }
                Block::Code {
                    language, content, ..
                } => {
                    let id = ElementId {
                        block_idx,
                        sub_idx: None,
                    };

                    // Mermaid blocks use placeholder lines; regular code uses fences + content
                    let lines = pictures.code_lines(language.as_deref(), content);

                    self.elements.push(InteractiveElement {
                        id,
                        element_type: ElementType::CodeBlock {
                            language: language.clone(),
                            content: content.clone(),
                            block_idx,
                        },
                        line_range: (current_line, current_line + lines),
                    });

                    current_line += lines;
                }
                Block::Table { headers, rows, .. } => {
                    let id = ElementId {
                        block_idx,
                        sub_idx: None,
                    };

                    let lines = 4 + rows.len(); // Top border + header + separator + rows + bottom border

                    self.elements.push(InteractiveElement {
                        id,
                        element_type: ElementType::Table {
                            rows: rows.len(),
                            cols: headers.len(),
                            block_idx,
                        },
                        line_range: (current_line, current_line + lines),
                    });

                    // Initialize table state, replacing any stale wrong-variant entry.
                    if !matches!(
                        self.element_states.get(&id),
                        Some(ElementState::Table { .. })
                    ) {
                        self.element_states.insert(
                            id,
                            ElementState::Table {
                                selected_row: 0,
                                selected_col: 0,
                            },
                        );
                    }

                    current_line += lines;
                }
                Block::Image { alt, src, .. } => {
                    let id = ElementId {
                        block_idx,
                        sub_idx: None,
                    };
                    // Its label, and under it the rows it is drawn in.
                    let lines = if pictures.shows(src) {
                        BLOCK_IMAGE_TOTAL_LINES
                    } else {
                        1
                    };

                    self.elements.push(InteractiveElement {
                        id,
                        element_type: ElementType::Image {
                            alt: alt.clone(),
                            src: src.clone(),
                            block_idx,
                        },
                        line_range: (current_line, current_line + lines),
                    });

                    current_line += lines;
                }
                _ => {
                    // Non-interactive blocks (still count lines)
                    current_line += count_single_block_lines(block, pictures);
                }
            }

            // Account for blank line added after each block in render_markdown_enhanced
            current_line += 1;
        }

        self.total_lines = current_line;

        // Sort elements by line position for proper navigation order
        self.elements.sort_by_key(|e| e.line_range.0);

        // Reset selection if elements changed
        if self.current_index.is_some() {
            if self.elements.is_empty() {
                self.current_index = None;
            } else if let Some(idx) = self.current_index
                && idx >= self.elements.len()
            {
                self.current_index = Some(0);
            }
        }
    }

    /// Get the currently selected element
    pub fn current_element(&self) -> Option<&InteractiveElement> {
        self.current_index.and_then(|idx| self.elements.get(idx))
    }

    /// Get the line range of the current element for scrolling
    pub fn current_element_line_range(&self) -> Option<(usize, usize)> {
        self.current_element().map(|elem| elem.line_range)
    }

    /// Move to next element
    pub fn next(&mut self) {
        if self.elements.is_empty() {
            return;
        }

        self.current_index = Some(match self.current_index {
            Some(idx) if idx >= self.elements.len() - 1 => 0, // Wrap to first
            Some(idx) => idx + 1,
            None => 0,
        });
    }

    /// Move to previous element
    pub fn previous(&mut self) {
        if self.elements.is_empty() {
            return;
        }

        self.current_index = Some(match self.current_index {
            Some(0) | None => self.elements.len() - 1, // Wrap to last
            Some(idx) => idx - 1,
        });
    }

    /// Check if details block is expanded
    pub fn is_details_expanded(&self, id: ElementId) -> bool {
        matches!(
            self.element_states.get(&id),
            Some(ElementState::Details { expanded: true })
        )
    }

    /// Toggle details block expansion
    pub fn toggle_details(&mut self, id: ElementId) {
        if let Some(ElementState::Details { expanded }) = self.element_states.get_mut(&id) {
            *expanded = !*expanded;
        }
    }

    /// Check if an element is nested inside a details block
    fn is_nested_in_details(&self, element: &InteractiveElement) -> bool {
        element
            .id
            .sub_idx
            .map(|idx| idx >= DETAILS_NESTED_BASE)
            .unwrap_or(false)
    }

    /// Find the parent details block for a nested element
    fn find_parent_details(&self, element: &InteractiveElement) -> Option<&InteractiveElement> {
        if !self.is_nested_in_details(element) {
            return None;
        }

        // Find the details block with the same block_idx and no sub_idx
        self.elements.iter().find(|e| {
            e.id.block_idx == element.id.block_idx
                && e.id.sub_idx.is_none()
                && matches!(e.element_type, ElementType::Details { .. })
        })
    }

    /// Get a short hint about the current element type for status bar
    pub fn get_status_hint(&self) -> String {
        if let Some(element) = self.current_element() {
            self.describe(element)
        } else if self.elements.is_empty() {
            "No elements".to_string()
        } else {
            "Select element".to_string()
        }
    }

    /// What `element` is, in a few words for the status bar: a link and
    /// where it goes, a task and its state, a table and its selected cell.
    pub fn describe(&self, element: &InteractiveElement) -> String {
        use crate::tui::ui::util::truncate_with_ellipsis;

        // Strip the inline HTML a summary may carry.
        let plain = |summary: &str| {
            summary
                .replace("<strong>", "")
                .replace("</strong>", "")
                .replace("<b>", "")
                .replace("</b>", "")
                .replace("<em>", "")
                .replace("</em>", "")
        };

        // Check if nested inside a details block
        let prefix = match self
            .find_parent_details(element)
            .map(|parent| &parent.element_type)
        {
            Some(ElementType::Details { summary, .. }) => {
                format!("▸{} > ", truncate_with_ellipsis(&plain(summary), 15))
            }
            _ => String::new(),
        };

        let hint = match &element.element_type {
            ElementType::Details { summary, .. } => {
                format!("▸ {}", truncate_with_ellipsis(&plain(summary), 20))
            }
            ElementType::Link { link, .. } => format!(
                "Link: {} → {}",
                truncate_with_ellipsis(&link.text, 20),
                truncate_with_ellipsis(&link.target.as_str(), 48)
            ),
            ElementType::Checkbox {
                content, checked, ..
            } => {
                let mark = if *checked { "☑" } else { "☐" };
                format!("{} {}", mark, truncate_with_ellipsis(content, 15))
            }
            ElementType::CodeBlock { language, .. } => {
                format!("Code: {}", language.as_deref().unwrap_or("code"))
            }
            ElementType::Table { rows, cols, .. } => {
                let selected = self
                    .current_element()
                    .filter(|current| current.id == element.id)
                    .and_then(|_| self.selected_cell());
                match selected {
                    Some((0, col)) => format!("Table {rows}×{cols}, header {}", col + 1),
                    Some((row, col)) => {
                        format!("Table {rows}×{cols}, row {row} column {}", col + 1)
                    }
                    None => format!("Table {rows}×{cols}"),
                }
            }
            ElementType::Image { alt, .. } => {
                format!("Image: {}", truncate_with_ellipsis(alt, 20))
            }
        };

        format!("{prefix}{hint}")
    }

    /// Enter interactive mode (select first element)
    pub fn enter(&mut self) {
        if !self.elements.is_empty() {
            self.current_index = Some(0);
        }
    }

    /// Enter interactive mode at the element closest to the given scroll position
    /// This preserves the user's current view instead of jumping to the first element
    pub fn enter_at_scroll_position(&mut self, scroll_pos: usize) {
        if self.elements.is_empty() {
            self.current_index = None;
            return;
        }

        // Find the element whose start line is closest to the scroll position
        // Prefer elements that are at or just after the scroll position
        let mut best_idx = 0;
        let mut best_distance = usize::MAX;

        for (idx, element) in self.elements.iter().enumerate() {
            let (start_line, _) = element.line_range;

            // Calculate distance, preferring elements at or after scroll position
            let distance = if start_line >= scroll_pos {
                start_line - scroll_pos
            } else {
                // Element is above scroll position - add penalty to prefer visible elements
                (scroll_pos - start_line) + 1000
            };

            if distance < best_distance {
                best_distance = distance;
                best_idx = idx;
            }
        }

        self.current_index = Some(best_idx);
    }

    /// Exit interactive mode
    pub fn exit(&mut self) {
        self.current_index = None;
        self.detail_mode = None;
    }

    /// Check if in interactive mode
    pub fn is_active(&self) -> bool {
        self.current_index.is_some()
    }

    /// Enter table navigation mode
    pub fn enter_table_mode(&mut self) -> Result<(), String> {
        if let Some(idx) = self.current_index
            && let Some(element) = self.elements.get(idx)
            && matches!(element.element_type, ElementType::Table { .. })
        {
            self.detail_mode = Some(DetailMode::Table { element_idx: idx });
            return Ok(());
        }
        Err("Not on a table element".to_string())
    }

    /// Exit table navigation mode
    pub fn exit_table_mode(&mut self) {
        self.detail_mode = None;
    }

    /// Check if in table navigation mode
    pub fn is_in_table_mode(&self) -> bool {
        matches!(self.detail_mode, Some(DetailMode::Table { .. }))
    }

    /// Move to next cell (right)
    pub fn table_move_right(&mut self, cols: usize) {
        if let Some(DetailMode::Table { element_idx }) = &self.detail_mode
            && let Some(element) = self.elements.get(*element_idx)
        {
            let id = element.id;
            if let Some(ElementState::Table {
                selected_row: _,
                selected_col,
            }) = self.element_states.get_mut(&id)
                && *selected_col < cols - 1
            {
                *selected_col += 1;
            }
        }
    }

    /// Move to previous cell (left)
    pub fn table_move_left(&mut self) {
        if let Some(DetailMode::Table { element_idx }) = &self.detail_mode
            && let Some(element) = self.elements.get(*element_idx)
        {
            let id = element.id;
            if let Some(ElementState::Table { selected_col, .. }) = self.element_states.get_mut(&id)
                && *selected_col > 0
            {
                *selected_col -= 1;
            }
        }
    }

    /// Move to next row (down)
    pub fn table_move_down(&mut self, rows: usize) {
        if let Some(DetailMode::Table { element_idx }) = &self.detail_mode
            && let Some(element) = self.elements.get(*element_idx)
        {
            let id = element.id;
            if let Some(ElementState::Table { selected_row, .. }) = self.element_states.get_mut(&id)
            {
                // rows is data row count; row 0 is header, so valid rows are 0..=rows
                if *selected_row < rows {
                    *selected_row += 1;
                }
            }
        }
    }

    /// Move to previous row (up)
    pub fn table_move_up(&mut self) {
        if let Some(DetailMode::Table { element_idx }) = &self.detail_mode
            && let Some(element) = self.elements.get(*element_idx)
        {
            let id = element.id;
            if let Some(ElementState::Table { selected_row, .. }) = self.element_states.get_mut(&id)
                && *selected_row > 0
            {
                *selected_row -= 1;
            }
        }
    }

    /// The selected cell in table mode, as (row, column), row 0 being the
    /// header.
    pub fn selected_cell(&self) -> Option<(usize, usize)> {
        let Some(DetailMode::Table { element_idx }) = &self.detail_mode else {
            return None;
        };
        let id = self.elements.get(*element_idx)?.id;
        match self.element_states.get(&id)? {
            ElementState::Table {
                selected_row,
                selected_col,
            } => Some((*selected_row, *selected_col)),
            _ => None,
        }
    }

    /// Put the table cursor on `cell`, as (row, column), row 0 being the
    /// header.
    pub fn select_cell(&mut self, (row, col): (usize, usize)) {
        let Some(DetailMode::Table { element_idx }) = &self.detail_mode else {
            return;
        };
        if let Some(element) = self.elements.get(*element_idx) {
            self.element_states.insert(
                element.id,
                ElementState::Table {
                    selected_row: row,
                    selected_col: col,
                },
            );
        }
    }

    /// Get the currently selected table cell content
    pub fn get_table_cell(&self, headers: &[String], rows: &[Vec<String>]) -> Option<String> {
        match self.selected_cell()? {
            (0, col) => headers.get(col).cloned(),
            (row, col) => rows.get(row - 1).and_then(|row| row.get(col).cloned()),
        }
    }

    /// Get the currently selected table row
    pub fn get_table_row(&self, headers: &[String], rows: &[Vec<String>]) -> Option<Vec<String>> {
        if let Some(DetailMode::Table { element_idx }) = &self.detail_mode
            && let Some(element) = self.elements.get(*element_idx)
        {
            let id = element.id;
            if let Some(ElementState::Table { selected_row, .. }) = self.element_states.get(&id) {
                if *selected_row == 0 {
                    // Header row
                    return Some(headers.to_vec());
                } else {
                    // Data row
                    let data_row = *selected_row - 1;
                    return rows.get(data_row).cloned();
                }
            }
        }
        None
    }

    /// Get the selected cell position (row, col)
    pub fn get_table_position(&self) -> Option<(usize, usize)> {
        if let Some(DetailMode::Table { element_idx }) = &self.detail_mode
            && let Some(element) = self.elements.get(*element_idx)
        {
            let id = element.id;
            if let Some(ElementState::Table {
                selected_row,
                selected_col,
            }) = self.element_states.get(&id)
            {
                return Some((*selected_row, *selected_col));
            }
        }
        None
    }
}

impl Default for InteractiveState {
    fn default() -> Self {
        Self::new()
    }
}

/// Count lines for nested blocks
pub(crate) fn count_block_lines(blocks: &[Block], pictures: &Pictures) -> usize {
    blocks
        .iter()
        .map(|b| count_single_block_lines(b, pictures))
        .sum()
}

/// How many rows `render_block_to_lines` will draw for `block`.
///
/// This has to agree with the renderer for every block type. Element line
/// ranges are built from it, so wherever it disagrees the viewport scrolls to
/// the wrong offset, and the error accumulates down the document. `ui` has a
/// test that holds the two together, which is why this is reachable from there.
pub(crate) fn count_single_block_lines(block: &Block, pictures: &Pictures) -> usize {
    match block {
        Block::Heading { .. } => 1,
        // A nested paragraph draws one row whether or not it carries an image:
        // `render_block_to_lines` reserves no placeholder, because nothing
        // indexes a nested image to draw into one. A top-level paragraph does
        // reserve, and `index_elements` measures that one itself.
        Block::Paragraph { .. } => 1,
        // A block nested in another is drawn as code, a mermaid block too:
        // only a top-level one is given rows for a diagram. It was counted
        // as a diagram all the same, so a mermaid block in a list item was
        // measured at twenty-five rows and more where four were drawn, and
        // its diagram was drawn over the text that followed.
        Block::Code { content, .. } => 2 + content.lines().count(),
        // An item is not one row. Its content carries a line per nested item,
        // and the renderer draws its nested blocks underneath it, so a step
        // holding a fenced block is four rows rather than one. Mirrors what
        // `index_elements` already does for a top-level list; this arm is what
        // a list nested in a blockquote or a `<details>` is measured by.
        // No image placeholder here, deliberately. Every caller of this
        // function is measuring a block that `render_block_to_lines` will draw,
        // and that path reserves nothing for images because nothing indexes
        // them there either. Only a top-level list gets rows reserved, and
        // `index_elements` measures that one itself.
        Block::List { items, .. } => items
            .iter()
            .map(|item| {
                item.content.lines().count().max(1) + count_block_lines(&item.blocks, pictures)
            })
            .sum(),
        // A callout draws one row per line of `content` and ignores its nested
        // blocks, so counting those instead would undercount every callout
        // holding a fenced block.
        Block::Blockquote { content, blocks } => {
            crate::tui::ui::rendered_callout_line_count(content).unwrap_or_else(|| {
                if blocks.is_empty() {
                    // Drawn from its raw content, a row a line.
                    content.lines().count()
                } else {
                    count_block_lines(blocks, pictures)
                }
            })
        }
        Block::Table { rows, .. } => 4 + rows.len(),
        // One row, its label: an image nested in another block is given
        // none to be drawn in. It was counted as a top-level one is, label
        // and rows, so what followed an image in a quote sat sixteen rows
        // from where it was drawn.
        Block::Image { .. } => 1,
        Block::HorizontalRule => 1,
        Block::Details { blocks, .. } => 1 + count_block_lines(blocks, pictures),
    }
}

#[cfg(test)]
mod interactive_tests {
    use super::*;
    use crate::parser::content::parse_content;

    /// A callout is drawn from the blockquote's raw `content`, one row per
    /// line, so its height has to be counted the same way. Counting its nested
    /// blocks instead undercounts every callout holding a fenced block, which
    /// scrolls the viewport to the wrong offset. turbovault-parser 2.0.0 made
    /// this reachable by keeping a fenced block inside the quote that 1.6.0
    /// had been hoisting out to the top level.
    #[test]
    fn a_callout_is_counted_by_what_the_renderer_draws() {
        let blocks = parse_content(
            "> [!NOTE] Hi\n> Text.\n>\n> ```rust\n> fn main() {}\n> ```\n",
            0,
        );
        let pictures = Pictures::default();

        let Some(block) = blocks.first() else {
            panic!("expected a blockquote, got {:?}", blocks);
        };
        let Block::Blockquote { blocks: nested, .. } = block else {
            panic!("expected a blockquote, got {:?}", block);
        };

        // The callout draws six rows: the `[!NOTE] Hi` header, `Text.`, the
        // blank separator, and the three rows of the fence. Counting the
        // nested blocks instead gives four, one for the paragraph and three
        // for the code block, which is the undercount this guards.
        assert_eq!(count_single_block_lines(block, &pictures), 6);
        assert_eq!(count_block_lines(nested, &pictures), 4);
    }

    /// A list item is not one row. `1. step` holding a fenced block draws four,
    /// and measuring it as one displaces everything below the list.
    ///
    /// `index_elements` gets a top-level list right on its own, so this only
    /// bit a list nested in a blockquote or a `<details>`, which is where
    /// `count_single_block_lines` is the one doing the measuring.
    #[test]
    fn a_list_item_is_counted_by_its_content_and_its_nested_blocks() {
        let pictures = Pictures::default();
        let count = |md: &str| -> usize {
            let blocks = parse_content(md, 0);
            count_block_lines(&blocks, &pictures)
        };

        // One row for `step`, then 2 + 1 for the fence and its single line.
        assert_eq!(count("1. step\n\n   ```bash\n   cmd\n   ```\n"), 4);
        // A nested item is a nested list block, one row of its own.
        assert_eq!(count("- outer\n  - inner\n"), 2);
        // Plain items are still one row each.
        assert_eq!(count("- a\n- b\n"), 2);
        // Nested inside a quote is the path that was actually reachable. The
        // indented continuation is the item's own paragraph since
        // turbovault-parser 2.2.0 (Epistates/turbovault#77), so two rows.
        assert_eq!(count("> - step\n>\n>   text\n"), 2);
    }

    /// An image in a list item has to reach the element index with rows
    /// reserved for it, or `render_inline_images` has nowhere to draw it and
    /// skips it. It used to reach the index not at all from the item's own
    /// inline run, and with a one-row range from a nested block, so either way
    /// the image simply never appeared.
    #[test]
    fn a_list_item_image_is_indexed_with_room_to_draw() {
        let images = |md: &str| -> Vec<(String, usize)> {
            let mut state = InteractiveState::new();
            let blocks = parse_content(md, 0);
            state.index_elements(&blocks, &Pictures::all_of(&blocks));
            state
                .elements
                .iter()
                .filter_map(|e| match &e.element_type {
                    ElementType::Image { src, .. } => {
                        Some((src.clone(), e.line_range.1 - e.line_range.0))
                    }
                    _ => None,
                })
                .collect()
        };

        // `render_inline_images` skips any range shorter than three rows.
        for (src, span) in images("- item ![a](a.png)\n") {
            assert_eq!(src, "a.png");
            assert!(span >= 3, "no room to draw into: {span} rows");
        }
        assert_eq!(images("- item ![a](a.png)\n").len(), 1);

        assert_eq!(
            images("- one ![a](a.png)\n- two ![b](b.png)\n")
                .into_iter()
                .map(|(src, _)| src)
                .collect::<Vec<_>>(),
            ["a.png", "b.png"]
        );

        // An image in an indented continuation is in the item's inline run
        // too, so it must be claimed once, not once per path that can see it.
        assert_eq!(images("- item\n\n  ![a](a.png)\n").len(), 1);
    }

    /// A blockquote that is not a callout still renders its nested blocks, so
    /// it must still be counted from those.
    #[test]
    fn a_plain_blockquote_is_still_counted_from_its_nested_blocks() {
        let blocks = parse_content("> just a quote\n", 0);
        let pictures = Pictures::default();

        let Some(block @ Block::Blockquote { blocks: nested, .. }) = blocks.first() else {
            panic!("expected a blockquote, got {:?}", blocks);
        };

        assert_eq!(
            count_single_block_lines(block, &pictures),
            count_block_lines(nested, &pictures)
        );
    }

    #[test]
    fn test_nested_code_blocks_in_list_items() {
        // Regression test: code blocks nested inside list items should be detected
        let markdown = r#"# Test Document

1. **First step**
   ```bash
   echo "hello"
   ```

2. **Second step**
   ```python
   print("world")
   ```

| Header | Value |
|--------|-------|
| A      | 1     |
"#;

        let blocks = parse_content(markdown, 0);
        let mut state = InteractiveState::new();
        state.index_elements(&blocks, &Pictures::default());

        // Should find: 2 nested code blocks + 1 table = 3 interactive elements
        assert_eq!(
            state.elements.len(),
            3,
            "Should find 2 code blocks and 1 table"
        );

        // Verify we have the right types
        let code_count = state
            .elements
            .iter()
            .filter(|e| matches!(e.element_type, ElementType::CodeBlock { .. }))
            .count();
        let table_count = state
            .elements
            .iter()
            .filter(|e| matches!(e.element_type, ElementType::Table { .. }))
            .count();

        assert_eq!(code_count, 2, "Should find 2 code blocks");
        assert_eq!(table_count, 1, "Should find 1 table");
    }

    #[test]
    fn test_mixed_interactive_elements() {
        let markdown = r#"# Document

A paragraph with a [link](https://example.com).

- [ ] Unchecked task
- [x] Checked task

```rust
fn main() {}
```

| Col1 | Col2 |
|------|------|
| a    | b    |
"#;

        let blocks = parse_content(markdown, 0);
        let mut state = InteractiveState::new();
        state.index_elements(&blocks, &Pictures::default());

        // Should find: 1 link + 2 checkboxes + 1 code block + 1 table = 5 elements
        assert!(
            state.elements.len() >= 5,
            "Should find at least 5 interactive elements, found {}",
            state.elements.len()
        );
    }

    #[test]
    fn test_nested_list_item_links() {
        // Test that links from nested list items are found in interactive mode
        let markdown = r#"# Table of Contents

- [Features](#features)
  - [Interactive TUI](#interactive-tui)
  - [CLI Mode](#cli-mode)
- [Installation](#installation)
"#;

        let blocks = parse_content(markdown, 0);
        let mut state = InteractiveState::new();
        state.index_elements(&blocks, &Pictures::default());

        // Count link elements
        let link_count = state
            .elements
            .iter()
            .filter(|e| matches!(e.element_type, ElementType::Link { .. }))
            .count();

        // Should find all 4 links: Features, Interactive TUI, CLI Mode, Installation
        assert_eq!(
            link_count, 4,
            "Should find 4 links (including nested), found {}",
            link_count
        );
    }

    #[test]
    fn reindex_replaces_stale_wrong_variant_state() {
        // Regression: when navigating between sections, element_states is keyed
        // only by ElementId (block_idx, sub_idx). A previous section's Table at
        // block_idx=N would silently block a Details inserted at the same key
        // in the new section, since `or_insert` is a no-op when the key exists.
        // toggle_details would then no-op (variant mismatch) while the activate
        // handler still reported "Toggled details".
        let mut state = InteractiveState::new();

        // Section A: a table at block_idx 0.
        let table_md = "| a | b |\n|---|---|\n| 1 | 2 |\n";
        state.index_elements(&parse_content(table_md, 0), &Pictures::default());
        let table_id = ElementId {
            block_idx: 0,
            sub_idx: None,
        };
        assert!(matches!(
            state.element_states.get(&table_id),
            Some(ElementState::Table { .. })
        ));

        // Section B: a Details at the same block_idx.
        let details_md = "<details>\n<summary>S</summary>\n\nbody\n\n</details>\n";
        state.index_elements(&parse_content(details_md, 0), &Pictures::default());

        assert!(
            matches!(
                state.element_states.get(&table_id),
                Some(ElementState::Details { expanded: false })
            ),
            "stale Table state should have been replaced with fresh Details, got {:?}",
            state.element_states.get(&table_id)
        );

        state.toggle_details(table_id);
        assert!(
            state.is_details_expanded(table_id),
            "toggle_details should flip the freshly-inserted Details state"
        );
    }

    /// The render caches compare keys across frames, so hash collection
    /// iteration order must not change them.
    #[test]
    fn render_keys_are_independent_of_hash_iteration_order() {
        let mut first = Pictures::default();
        first.images.insert("a.png".to_string());
        first.images.insert("b.png".to_string());
        first.diagram_rows.insert(1, 10);
        first.diagram_rows.insert(2, 20);
        first.failed_diagrams.insert(3);

        let mut second = Pictures::default();
        second.images.insert("b.png".to_string());
        second.images.insert("a.png".to_string());
        second.diagram_rows.insert(2, 20);
        second.diagram_rows.insert(1, 10);
        second.failed_diagrams.insert(3);

        assert_eq!(first.key(), second.key());

        let table = ElementState::Table {
            selected_row: 1,
            selected_col: 2,
        };
        let details = ElementState::Details { expanded: true };
        let first_id = ElementId::new(0, None);
        let second_id = ElementId::new(1, Some(2));

        let mut first = InteractiveState::new();
        first.element_states.insert(first_id, table.clone());
        first.element_states.insert(second_id, details.clone());
        first.detail_mode = Some(DetailMode::Table { element_idx: 0 });

        let mut second = InteractiveState::new();
        second.element_states.insert(second_id, details);
        second.element_states.insert(first_id, table);
        second.detail_mode = Some(DetailMode::Table { element_idx: 0 });

        assert_eq!(first.render_state_key(), second.render_state_key());
    }
}
