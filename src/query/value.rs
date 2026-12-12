//! Runtime values for query evaluation.
//!
//! The value system is designed to be extensible while maintaining
//! type safety and efficient operations.

use indexmap::IndexMap;
use serde::{Serialize, Serializer};
use std::cmp::Ordering;
use std::fmt;

/// Runtime value during query evaluation.
///
/// Values are the currency of the query language - every expression
/// produces and consumes values.
#[derive(Debug, Clone)]
pub enum Value {
    /// Null/empty value
    Null,

    /// Boolean
    Bool(bool),

    /// Number (always f64 for simplicity, like JSON)
    Number(f64),

    /// String
    String(String),

    /// Array of values
    Array(Vec<Value>),

    /// Object/map with ordered keys
    Object(IndexMap<String, Value>),

    /// Heading element
    Heading(HeadingValue),

    /// Code block element
    Code(CodeValue),

    /// Link element
    Link(LinkValue),

    /// Image element
    Image(ImageValue),

    /// Table element
    Table(TableValue),

    /// List element
    List(ListValue),

    /// Blockquote element
    Blockquote(BlockquoteValue),

    /// Paragraph element
    Paragraph(ParagraphValue),

    /// Full document reference
    Document(DocumentValue),

    /// Front matter (YAML)
    FrontMatter(IndexMap<String, Value>),
}

impl Value {
    /// Get the kind/type of this value as a string.
    pub fn kind(&self) -> ValueKind {
        match self {
            Value::Null => ValueKind::Null,
            Value::Bool(_) => ValueKind::Bool,
            Value::Number(_) => ValueKind::Number,
            Value::String(_) => ValueKind::String,
            Value::Array(_) => ValueKind::Array,
            Value::Object(_) => ValueKind::Object,
            Value::Heading(_) => ValueKind::Heading,
            Value::Code(_) => ValueKind::Code,
            Value::Link(_) => ValueKind::Link,
            Value::Image(_) => ValueKind::Image,
            Value::Table(_) => ValueKind::Table,
            Value::List(_) => ValueKind::List,
            Value::Blockquote(_) => ValueKind::Blockquote,
            Value::Paragraph(_) => ValueKind::Paragraph,
            Value::Document(_) => ValueKind::Document,
            Value::FrontMatter(_) => ValueKind::FrontMatter,
        }
    }

    /// Check if this value is truthy.
    pub fn is_truthy(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Bool(b) => *b,
            Value::Number(n) => *n != 0.0,
            Value::String(s) => !s.is_empty(),
            Value::Array(a) => !a.is_empty(),
            Value::Object(o) => !o.is_empty(),
            _ => true, // Element types are always truthy
        }
    }

    /// Try to get this value as a string.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s),
            _ => None,
        }
    }

    /// Try to get this value as a number.
    pub fn as_number(&self) -> Option<f64> {
        match self {
            Value::Number(n) => Some(*n),
            _ => None,
        }
    }

    /// Try to get this value as a bool.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    /// Try to get this value as an array.
    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(a) => Some(a),
            _ => None,
        }
    }

    /// Try to get this value as an object.
    pub fn as_object(&self) -> Option<&IndexMap<String, Value>> {
        match self {
            Value::Object(o) => Some(o),
            _ => None,
        }
    }

    /// Borrow the key/value pairs of a map-like value.
    ///
    /// Front matter and constructed objects share a representation, so
    /// builtins that walk keys should accept either rather than matching
    /// `Object` alone and silently ignoring front matter.
    pub fn as_map(&self) -> Option<&IndexMap<String, Value>> {
        match self {
            Value::Object(map) | Value::FrontMatter(map) => Some(map),
            _ => None,
        }
    }

    /// Get a property from this value by name.
    ///
    /// This is the core property access mechanism used by `.property` syntax.
    pub fn get_property(&self, name: &str) -> Option<Value> {
        match self {
            Value::Object(obj) => obj.get(name).cloned(),
            Value::Heading(h) => h.get_property(name),
            Value::Code(c) => c.get_property(name),
            Value::Link(l) => l.get_property(name),
            Value::Image(i) => i.get_property(name),
            Value::Table(t) => t.get_property(name),
            Value::List(l) => l.get_property(name),
            Value::Blockquote(b) => b.get_property(name),
            Value::Paragraph(p) => p.get_property(name),
            Value::Document(d) => d.get_property(name),
            Value::FrontMatter(fm) => fm.get(name).cloned(),
            _ => None,
        }
    }

    /// Get the "text" representation of this value.
    ///
    /// Used by the `text` function and for plain output.
    pub fn to_text(&self) -> String {
        match self {
            Value::Null => String::new(),
            Value::Bool(b) => b.to_string(),
            Value::Number(n) => match exact_integer(*n) {
                Some(i) => i.to_string(),
                None => n.to_string(),
            },
            Value::String(s) => s.clone(),
            Value::Array(a) => a.iter().map(|v| v.to_text()).collect::<Vec<_>>().join("\n"),
            Value::Object(_) | Value::FrontMatter(_) => self.to_json().to_string(),
            Value::Heading(h) => h.text.clone(),
            Value::Code(c) => c.content.clone(),
            Value::Link(l) => l.text.clone(),
            Value::Image(i) => i.alt.clone(),
            Value::Table(t) => format!("Table({}x{})", t.headers.len(), t.rows.len()),
            Value::List(l) => l
                .items
                .iter()
                .map(|i| i.content.clone())
                .collect::<Vec<_>>()
                .join("\n"),
            Value::Blockquote(b) => b.content.clone(),
            Value::Paragraph(p) => p.content.clone(),
            Value::Document(d) => d.content.to_string(),
        }
    }

    /// The JSON form of this value.
    ///
    /// This is the one serializer: `--query-output json`, the text of an
    /// object (`{a: .h1[0]} | text`), and `Serialize` all go through it, so
    /// an element looks the same wherever it is printed. Elements carry a
    /// `type` tag and their public fields, not internal ones like the byte
    /// offset or the whole section body.
    pub fn to_json(&self) -> serde_json::Value {
        use serde_json::json;

        let map = |m: &IndexMap<String, Value>| {
            serde_json::Value::Object(m.iter().map(|(k, v)| (k.clone(), v.to_json())).collect())
        };

        match self {
            Value::Null => serde_json::Value::Null,
            Value::Bool(b) => serde_json::Value::Bool(*b),
            Value::Number(n) => match exact_integer(*n) {
                Some(i) => json!(i),
                None => json!(n),
            },
            Value::String(s) => serde_json::Value::String(s.clone()),
            Value::Array(a) => serde_json::Value::Array(a.iter().map(Value::to_json).collect()),
            Value::Object(o) | Value::FrontMatter(o) => map(o),
            Value::Heading(h) => json!({
                "type": "heading",
                "level": h.level,
                "text": h.text,
                "line": h.line,
            }),
            Value::Code(c) => json!({
                "type": "code",
                "language": c.language,
                "content": c.content,
                "start_line": c.start_line,
                "end_line": c.end_line,
            }),
            Value::Link(l) => json!({
                "type": "link",
                "text": l.text,
                "url": l.url,
                "link_type": l.link_type.as_str(),
            }),
            Value::Image(i) => json!({
                "type": "image",
                "alt": i.alt,
                "src": i.src,
                "title": i.title,
            }),
            Value::Table(t) => json!({
                "type": "table",
                "headers": t.headers,
                "rows": t.rows,
            }),
            Value::List(l) => json!({
                "type": "list",
                "ordered": l.ordered,
                "items": l.items.iter().map(|i| json!({
                    "content": i.content,
                    "checked": i.checked,
                })).collect::<Vec<_>>(),
            }),
            Value::Blockquote(b) => json!({
                "type": "blockquote",
                "content": b.content,
            }),
            Value::Paragraph(p) => json!({
                "type": "paragraph",
                "content": p.content,
            }),
            Value::Document(d) => json!({
                "type": "document",
                "heading_count": d.heading_count,
                "word_count": d.word_count,
            }),
        }
    }

    /// Total order used by `sort`, `sort_by` and `unique`, after jq's: null,
    /// then booleans, numbers, strings, arrays, objects, and last the
    /// document's elements. Numbers compare as numbers and arrays element
    /// by element, so `[10, 9, 1] | sort` is `1 9 10`.
    pub fn sort_cmp(&self, other: &Value) -> Ordering {
        fn rank(v: &Value) -> u8 {
            match v {
                Value::Null => 0,
                Value::Bool(_) => 1,
                Value::Number(_) => 2,
                Value::String(_) => 3,
                Value::Array(_) => 4,
                Value::Object(_) | Value::FrontMatter(_) => 5,
                _ => 6,
            }
        }

        match (self, other) {
            (Value::Bool(a), Value::Bool(b)) => a.cmp(b),
            (Value::Number(a), Value::Number(b)) => a.partial_cmp(b).unwrap_or(Ordering::Equal),
            (Value::String(a), Value::String(b)) => a.cmp(b),
            (Value::Array(a), Value::Array(b)) => a
                .iter()
                .zip(b)
                .map(|(x, y)| x.sort_cmp(y))
                .find(|o| o.is_ne())
                .unwrap_or_else(|| a.len().cmp(&b.len())),
            _ => rank(self).cmp(&rank(other)).then_with(|| {
                // Maps and elements: by text, then by their full JSON so two
                // values only tie when they are the same value.
                self.to_text()
                    .cmp(&other.to_text())
                    .then_with(|| self.identity_key().cmp(&other.identity_key()))
            }),
        }
    }

    /// A string that two values share exactly when they are the same value,
    /// type included: their JSON. Two headings with the same text differ by
    /// line, and `1` differs from `"1"`.
    ///
    /// An object's keys go in sorted order, so that two objects holding the
    /// same pairs share a key however each was written. In the order of
    /// writing, `[{a: 1, b: 2}, {b: 2, a: 1}] | unique` kept both.
    pub(crate) fn identity_key(&self) -> String {
        let mut key = String::new();
        self.write_identity_key(&mut key);
        key
    }

    fn write_identity_key(&self, key: &mut String) {
        match self {
            Value::Array(items) => {
                key.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        key.push(',');
                    }
                    item.write_identity_key(key);
                }
                key.push(']');
            }
            Value::Object(map) | Value::FrontMatter(map) => {
                let mut pairs: Vec<_> = map.iter().collect();
                pairs.sort_by(|a, b| a.0.cmp(b.0));
                key.push('{');
                for (i, (name, value)) in pairs.into_iter().enumerate() {
                    if i > 0 {
                        key.push(',');
                    }
                    key.push_str(&serde_json::Value::from(name.as_str()).to_string());
                    key.push(':');
                    value.write_identity_key(key);
                }
                key.push('}');
            }
            other => key.push_str(&other.to_json().to_string()),
        }
    }

    /// Whether arrays and objects nest more than `limit` levels deep in
    /// this value. A scalar or an element has no levels, and `[[1]]` two.
    pub(crate) fn nests_deeper_than(&self, limit: usize) -> bool {
        let deeper = |item: &Value| item.nests_deeper_than(limit - 1);
        match self {
            Value::Array(items) => limit == 0 || items.iter().any(deeper),
            Value::Object(map) | Value::FrontMatter(map) => limit == 0 || map.values().any(deeper),
            _ => false,
        }
    }

    /// Get the length of this value (for arrays, strings, objects).
    pub fn len(&self) -> Option<usize> {
        match self {
            // jq counts Unicode codepoints, not bytes.
            Value::String(s) => Some(s.chars().count()),
            Value::Array(a) => Some(a.len()),
            Value::Object(o) => Some(o.len()),
            Value::Table(t) => Some(t.rows.len()),
            Value::List(l) => Some(l.items.len()),
            _ => None,
        }
    }

    /// Check if this value is empty.
    pub fn is_empty(&self) -> bool {
        self.len().map(|l| l == 0).unwrap_or(false)
    }
}

impl Serialize for Value {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.to_json().serialize(serializer)
    }
}

/// A whole number as an integer, within the range an f64 holds exactly.
///
/// So a count prints as `1` rather than `1.0` in JSON, the way an element's
/// own fields already do, and `1e20` prints as itself rather than clamped to
/// `i64::MAX` by an `as` cast.
pub(crate) fn exact_integer(n: f64) -> Option<i64> {
    const EXACT: f64 = 9_007_199_254_740_992.0; // 2^53
    (n.fract() == 0.0 && n.abs() <= EXACT).then_some(n as i64)
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_text())
    }
}

impl From<String> for Value {
    fn from(s: String) -> Self {
        Value::String(s)
    }
}

impl From<&str> for Value {
    fn from(s: &str) -> Self {
        Value::String(s.to_string())
    }
}

impl From<f64> for Value {
    fn from(n: f64) -> Self {
        Value::Number(n)
    }
}

impl From<i64> for Value {
    fn from(n: i64) -> Self {
        Value::Number(n as f64)
    }
}

impl From<usize> for Value {
    fn from(n: usize) -> Self {
        Value::Number(n as f64)
    }
}

impl From<bool> for Value {
    fn from(b: bool) -> Self {
        Value::Bool(b)
    }
}

impl<T: Into<Value>> From<Vec<T>> for Value {
    fn from(v: Vec<T>) -> Self {
        Value::Array(v.into_iter().map(Into::into).collect())
    }
}

impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(o: Option<T>) -> Self {
        match o {
            Some(v) => v.into(),
            None => Value::Null,
        }
    }
}

/// Value type enumeration for type checking and error messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueKind {
    Null,
    Bool,
    Number,
    String,
    Array,
    Object,
    Heading,
    Code,
    Link,
    Image,
    Table,
    List,
    Blockquote,
    Paragraph,
    Document,
    FrontMatter,
}

impl fmt::Display for ValueKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = match self {
            ValueKind::Null => "null",
            ValueKind::Bool => "boolean",
            ValueKind::Number => "number",
            ValueKind::String => "string",
            ValueKind::Array => "array",
            ValueKind::Object => "object",
            ValueKind::Heading => "heading",
            ValueKind::Code => "code",
            ValueKind::Link => "link",
            ValueKind::Image => "image",
            ValueKind::Table => "table",
            ValueKind::List => "list",
            ValueKind::Blockquote => "blockquote",
            ValueKind::Paragraph => "paragraph",
            ValueKind::Document => "document",
            ValueKind::FrontMatter => "frontmatter",
        };
        write!(f, "{}", s)
    }
}

// ============================================================================
// Element Value Types
// ============================================================================

/// A byte range in the shared source. Nested headings overlap without
/// duplicating their bodies. Only explicit text projections allocate.
#[derive(Clone)]
pub struct SourceRange {
    source: std::sync::Arc<str>,
    range: std::ops::Range<usize>,
}

impl SourceRange {
    pub(super) fn new(source: &std::sync::Arc<str>, range: std::ops::Range<usize>) -> Self {
        Self {
            source: source.clone(),
            range,
        }
    }
}

impl std::ops::Deref for SourceRange {
    type Target = str;
    fn deref(&self) -> &str {
        &self.source[self.range.clone()]
    }
}

impl fmt::Debug for SourceRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        (**self).fmt(f)
    }
}

/// Heading element value.
#[derive(Debug, Clone)]
pub struct HeadingValue {
    pub level: u8,
    pub text: String,
    pub offset: usize,
    pub line: usize,
    /// Body under this heading, subsections included, up to the next
    /// heading at the same or a shallower level
    pub content: SourceRange,
    /// Raw markdown of the entire section
    pub raw_md: SourceRange,
    /// Index in the flat headings list (for navigation)
    pub index: usize,
    /// Anchor slug, in the engine's [`SlugStyle`](crate::parser::SlugStyle)
    pub slug: String,
}

impl HeadingValue {
    pub fn get_property(&self, name: &str) -> Option<Value> {
        match name {
            "level" => Some(Value::Number(self.level as f64)),
            "text" => Some(Value::String(self.text.clone())),
            "offset" => Some(Value::Number(self.offset as f64)),
            "line" => Some(Value::Number(self.line as f64)),
            "content" => Some(Value::String(self.content.to_string())),
            "md" | "markdown" => Some(Value::String(self.raw_md.to_string())),
            "slug" => Some(Value::String(self.slug.clone())),
            _ => None,
        }
    }
}

/// Code block element value.
#[derive(Debug, Clone)]
pub struct CodeValue {
    pub language: Option<String>,
    pub content: String,
    pub start_line: usize,
    pub end_line: usize,
}

impl CodeValue {
    pub fn get_property(&self, name: &str) -> Option<Value> {
        match name {
            "lang" | "language" => self
                .language
                .clone()
                .map(Value::String)
                .or(Some(Value::Null)),
            "text" | "content" => Some(Value::String(self.content.clone())),
            "start_line" => Some(Value::Number(self.start_line as f64)),
            "end_line" => Some(Value::Number(self.end_line as f64)),
            "lines" => Some(Value::Number(self.content.lines().count() as f64)),
            _ => None,
        }
    }
}

/// Link element value.
#[derive(Debug, Clone)]
pub struct LinkValue {
    pub text: String,
    pub url: String,
    pub link_type: LinkType,
    pub offset: usize,
}

impl LinkValue {
    pub fn get_property(&self, name: &str) -> Option<Value> {
        match name {
            "text" => Some(Value::String(self.text.clone())),
            "url" => Some(Value::String(self.url.clone())),
            "type" => Some(Value::String(self.link_type.as_str().to_string())),
            "offset" => Some(Value::Number(self.offset as f64)),
            _ => None,
        }
    }
}

/// Link type enumeration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkType {
    Anchor,
    Relative,
    WikiLink,
    External,
}

impl LinkType {
    pub fn as_str(&self) -> &'static str {
        match self {
            LinkType::Anchor => "anchor",
            LinkType::Relative => "relative",
            LinkType::WikiLink => "wikilink",
            LinkType::External => "external",
        }
    }
}

/// Image element value.
#[derive(Debug, Clone)]
pub struct ImageValue {
    pub alt: String,
    pub src: String,
    pub title: Option<String>,
}

impl ImageValue {
    pub fn get_property(&self, name: &str) -> Option<Value> {
        match name {
            "alt" | "text" => Some(Value::String(self.alt.clone())),
            "src" | "url" => Some(Value::String(self.src.clone())),
            "title" => self.title.clone().map(Value::String).or(Some(Value::Null)),
            _ => None,
        }
    }
}

/// Table element value.
#[derive(Debug, Clone)]
pub struct TableValue {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub alignments: Vec<String>,
}

impl TableValue {
    pub fn get_property(&self, name: &str) -> Option<Value> {
        match name {
            "headers" => Some(Value::Array(
                self.headers
                    .iter()
                    .map(|h| Value::String(h.clone()))
                    .collect(),
            )),
            "rows" => Some(Value::Array(
                self.rows
                    .iter()
                    .map(|row| Value::Array(row.iter().map(|c| Value::String(c.clone())).collect()))
                    .collect(),
            )),
            "cols" | "columns" => Some(Value::Number(self.headers.len() as f64)),
            "alignments" => Some(Value::Array(
                self.alignments
                    .iter()
                    .map(|a| Value::String(a.clone()))
                    .collect(),
            )),
            _ => None,
        }
    }
}

/// List element value.
#[derive(Debug, Clone)]
pub struct ListValue {
    pub ordered: bool,
    pub items: Vec<ListItemValue>,
}

impl ListValue {
    pub fn get_property(&self, name: &str) -> Option<Value> {
        match name {
            "ordered" => Some(Value::Bool(self.ordered)),
            "items" => Some(Value::Array(
                self.items
                    .iter()
                    .map(|i| Value::String(i.content.clone()))
                    .collect(),
            )),
            "length" | "count" => Some(Value::Number(self.items.len() as f64)),
            _ => None,
        }
    }
}

/// List item value.
#[derive(Debug, Clone)]
pub struct ListItemValue {
    pub content: String,
    pub checked: Option<bool>,
}

/// Blockquote element value.
#[derive(Debug, Clone)]
pub struct BlockquoteValue {
    pub content: String,
}

impl BlockquoteValue {
    pub fn get_property(&self, name: &str) -> Option<Value> {
        match name {
            "text" | "content" => Some(Value::String(self.content.clone())),
            _ => None,
        }
    }
}

/// Paragraph element value.
#[derive(Debug, Clone)]
pub struct ParagraphValue {
    pub content: String,
}

impl ParagraphValue {
    pub fn get_property(&self, name: &str) -> Option<Value> {
        match name {
            "text" | "content" => Some(Value::String(self.content.clone())),
            _ => None,
        }
    }
}

/// Document value (root).
#[derive(Debug, Clone)]
pub struct DocumentValue {
    pub content: std::sync::Arc<str>,
    pub heading_count: usize,
    pub word_count: usize,
}

impl DocumentValue {
    pub fn get_property(&self, name: &str) -> Option<Value> {
        match name {
            "content" | "text" => Some(Value::String(self.content.to_string())),
            // No `headings` alias: on the document `.headings` is the
            // heading selector, so the alias could never be reached.
            "heading_count" => Some(Value::Number(self.heading_count as f64)),
            "word_count" | "words" => Some(Value::Number(self.word_count as f64)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_value_kind() {
        assert_eq!(Value::Null.kind(), ValueKind::Null);
        assert_eq!(Value::Bool(true).kind(), ValueKind::Bool);
        assert_eq!(Value::Number(42.0).kind(), ValueKind::Number);
        assert_eq!(Value::String("test".into()).kind(), ValueKind::String);
    }

    #[test]
    fn test_value_truthy() {
        assert!(!Value::Null.is_truthy());
        assert!(!Value::Bool(false).is_truthy());
        assert!(Value::Bool(true).is_truthy());
        assert!(!Value::Number(0.0).is_truthy());
        assert!(Value::Number(1.0).is_truthy());
        assert!(!Value::String("".into()).is_truthy());
        assert!(Value::String("hello".into()).is_truthy());
    }
}
