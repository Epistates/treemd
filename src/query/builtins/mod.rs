//! Built-in functions for the query language.
//!
//! This module provides all the standard functions available in queries.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use regex::Regex;

use super::ast::Span;
use super::error::{QueryError, QueryErrorKind};
use super::eval::EvalContext;
use super::registry::{Function, FunctionFn, Registry, StreamMode};
use super::value::Value;

/// A function the engine evaluates itself. For the first five that is
/// because the argument is an expression to run against the input, or
/// against each element of it, rather than a value to compute once. The
/// rest walk the heading outline, and yield a stream of headings from one.
///
/// Each is registered like any other function, so that arity errors,
/// suggestions, aliases and stream collection treat it the same. The engine
/// used to pick these out by name before it looked in the registry, so a
/// function registered over `any` was never called, and the alias `group`
/// reached the registry's placeholder and failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Form {
    Select,
    Any,
    All,
    SortBy,
    GroupBy,
    Parent,
    Children,
    Siblings,
    Next,
    Prev,
    Descendants,
}

impl Form {
    const ALL: [Form; 11] = [
        Form::Select,
        Form::Any,
        Form::All,
        Form::SortBy,
        Form::GroupBy,
        Form::Parent,
        Form::Children,
        Form::Siblings,
        Form::Next,
        Form::Prev,
        Form::Descendants,
    ];

    /// Whether the form takes an expression as its one argument. The
    /// others take none.
    fn takes_expression(self) -> bool {
        matches!(
            self,
            Form::Select | Form::Any | Form::All | Form::SortBy | Form::GroupBy
        )
    }

    /// The placeholder registered as this form's body. The engine never
    /// calls it. It knows the form by this pointer, which a function
    /// registered over the name does not share.
    fn body(self) -> FunctionFn {
        static BODIES: OnceLock<Vec<FunctionFn>> = OnceLock::new();
        let bodies = BODIES.get_or_init(|| {
            Form::ALL
                .iter()
                .map(|_| Arc::new(fn_form) as FunctionFn)
                .collect()
        });
        bodies[self as usize].clone()
    }

    /// The form `func` is, when it is the built-in and not a replacement.
    pub(crate) fn of(func: &Function) -> Option<Form> {
        Form::ALL
            .into_iter()
            .find(|form| Arc::ptr_eq(&func.func, &form.body()))
    }

    /// This form as a registry entry.
    fn function(self) -> Function {
        let arity = if self.takes_expression() { 1 } else { 0 };
        Function {
            func: self.body(),
            arity: arity..=arity,
            description: String::new(),
            takes_input: true,
            stream: StreamMode::PerValue,
        }
    }
}

/// A function that sees a piped stream whole and returns one value.
fn reduce(func: Function) -> Function {
    func.with_stream(StreamMode::Reduce)
}

/// A function that sees a piped stream whole and returns it as a stream.
fn reorder(func: Function) -> Function {
    func.with_stream(StreamMode::Reorder)
}

/// Register all built-in functions.
pub fn register_all(registry: &mut Registry) {
    // Collection functions
    registry.register_function("count", reduce(Function::new(fn_count, 0..=0)));
    registry.register_function("length", reduce(Function::new(fn_count, 0..=0)));
    registry.register_function("first", reduce(Function::new(fn_first, 0..=0)));
    registry.register_function("last", reduce(Function::new(fn_last, 0..=0)));
    registry.register_function("reverse", reorder(Function::new(fn_reverse, 0..=0)));
    registry.register_function("sort", reorder(Function::new(fn_sort, 0..=0)));
    registry.register_function("unique", reorder(Function::new(fn_unique, 0..=0)));
    registry.register_function("flatten", Function::new(fn_flatten, 0..=0));
    registry.register_function("keys", Function::new(fn_keys, 0..=0));
    registry.register_function("values", Function::new(fn_values, 0..=0));
    registry.register_function("empty", Function::new(fn_empty, 0..=0));

    // String functions
    registry.register_function("text", Function::new(fn_text, 0..=0));
    registry.register_function("upper", Function::new(fn_upper, 0..=0));
    registry.register_function("lower", Function::new(fn_lower, 0..=0));
    registry.register_function("trim", Function::new(fn_trim, 0..=0));
    registry.register_function("split", Function::new(fn_split, 1..=1));
    registry.register_function("join", reduce(Function::new(fn_join, 1..=1)));
    registry.register_function("replace", Function::new(fn_replace, 2..=2));
    registry.register_function("lines", Function::new(fn_lines, 0..=0));
    registry.register_function("words", Function::new(fn_words, 0..=0));
    registry.register_function("chars", Function::new(fn_chars, 0..=0));
    registry.register_function("slugify", Function::new(fn_slugify, 0..=0));

    // Boolean/filter functions
    registry.register_function("select", Form::Select.function());
    registry.register_function("contains", Function::new(fn_contains, 1..=1));
    registry.register_function("startswith", Function::new(fn_startswith, 1..=1));
    registry.register_function("endswith", Function::new(fn_endswith, 1..=1));
    registry.register_function("matches", Function::new(fn_matches, 1..=1));
    registry.register_function("has", Function::new(fn_has, 1..=1));
    registry.register_function("type", Function::new(fn_type, 0..=0));

    // Content functions
    registry.register_function("content", Function::new(fn_content, 0..=0));
    registry.register_function("md", Function::new(fn_md, 0..=0));
    registry.register_function("url", Function::new(fn_url, 0..=0));
    registry.register_function("lang", Function::new(fn_lang, 0..=0));

    // Aggregation functions
    registry.register_function("stats", reduce(Function::new(fn_stats, 0..=0)));
    registry.register_function("levels", reduce(Function::new(fn_levels, 0..=0)));
    registry.register_function("langs", reduce(Function::new(fn_langs, 0..=0)));
    registry.register_function("types", reduce(Function::new(fn_types, 0..=0)));

    // Utility functions
    registry.register_function("limit", reorder(Function::new(fn_limit, 1..=1)));
    registry.register_function("skip", reorder(Function::new(fn_skip, 1..=1)));
    registry.register_function("nth", reduce(Function::new(fn_nth, 1..=1)));
    registry.register_function("any", reduce(Form::Any.function()));
    registry.register_function("all", reduce(Form::All.function()));
    registry.register_function("min", reduce(Function::new(fn_min, 0..=0)));
    registry.register_function("max", reduce(Function::new(fn_max, 0..=0)));
    registry.register_function("add", reduce(Function::new(fn_add, 0..=0)));
    registry.register_function("not", Function::new(fn_not, 0..=0));
    registry.register_function("null", Function::new(fn_null, 0..=0));
    registry.register_function("debug", Function::new(fn_debug, 0..=0));
    registry.register_function("group_by", reduce(Form::GroupBy.function()));
    registry.register_function("sort_by", reorder(Form::SortBy.function()));

    // Outline navigation, from a heading
    registry.register_function("parent", Form::Parent.function());
    registry.register_function("children", Form::Children.function());
    registry.register_function("siblings", Form::Siblings.function());
    registry.register_function("next", Form::Next.function());
    registry.register_function("prev", Form::Prev.function());
    registry.register_function("descendants", Form::Descendants.function());

    // Aliases - comprehensive for discoverability
    // Length/count
    registry.register_alias("len", "length");
    registry.register_alias("size", "length");

    // Filter/select (multiple conventions)
    registry.register_alias("where", "select");
    registry.register_alias("filter", "select");

    // String contains (JavaScript style)
    registry.register_alias("includes", "contains");

    // Underscore variants (Rust/Python style)
    registry.register_alias("starts_with", "startswith");
    registry.register_alias("ends_with", "endswith");
    registry.register_alias("group", "group_by");

    // First/last alternatives (FP style)
    registry.register_alias("head", "first");
    registry.register_alias("take", "limit");
    registry.register_alias("drop", "skip");

    // jq compatibility
    registry.register_alias("ascii_downcase", "lower");
    registry.register_alias("ascii_upcase", "upper");
    registry.register_alias("tostring", "text");

    // Content extraction
    registry.register_alias("markdown", "md");
    registry.register_alias("language", "lang");
    registry.register_alias("src", "url");
    registry.register_alias("href", "url");
}

// ============================================================================
// Collection functions
// ============================================================================

fn fn_count(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    let count = match input {
        // As in jq: `.parent | length` on a top-level heading is 0, not 1.
        Value::Null => 0,
        Value::Array(a) => a.len(),
        // jq counts Unicode codepoints, not bytes.
        Value::String(s) => s.chars().count(),
        other => match other.as_map() {
            Some(map) => map.len(),
            None => 1,
        },
    };
    Ok(vec![Value::Number(count as f64)])
}

fn fn_first(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    match input {
        Value::Array(a) => Ok(a.first().cloned().map(|v| vec![v]).unwrap_or_default()),
        Value::String(s) => Ok(s
            .chars()
            .next()
            .map(|c| vec![Value::String(c.to_string())])
            .unwrap_or_default()),
        _ => Ok(vec![input.clone()]),
    }
}

fn fn_last(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    match input {
        Value::Array(a) => Ok(a.last().cloned().map(|v| vec![v]).unwrap_or_default()),
        Value::String(s) => Ok(s
            .chars()
            .last()
            .map(|c| vec![Value::String(c.to_string())])
            .unwrap_or_default()),
        _ => Ok(vec![input.clone()]),
    }
}

fn fn_reverse(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    match input {
        Value::Array(a) => {
            let mut reversed = a.clone();
            reversed.reverse();
            Ok(vec![Value::Array(reversed)])
        }
        Value::String(s) => Ok(vec![Value::String(s.chars().rev().collect())]),
        _ => Ok(vec![input.clone()]),
    }
}

fn fn_sort(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    match input {
        Value::Array(a) => {
            let mut sorted = a.clone();
            sorted.sort_by(Value::sort_cmp);
            Ok(vec![Value::Array(sorted)])
        }
        _ => Ok(vec![input.clone()]),
    }
}

fn fn_unique(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    match input {
        Value::Array(a) => {
            // Keep the first of each distinct value, in order. Comparing
            // text merged distinct headings that shared a title, and `1`
            // with `"1"`.
            let mut seen = std::collections::HashSet::new();
            let unique: Vec<Value> = a
                .iter()
                .filter(|v| seen.insert(v.identity_key()))
                .cloned()
                .collect();
            Ok(vec![Value::Array(unique)])
        }
        _ => Ok(vec![input.clone()]),
    }
}

fn fn_flatten(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    match input {
        Value::Array(a) => {
            let mut flat = Vec::new();
            for item in a {
                if let Value::Array(inner) = item {
                    flat.extend(inner.clone());
                } else {
                    flat.push(item.clone());
                }
            }
            Ok(vec![Value::Array(flat)])
        }
        _ => Ok(vec![input.clone()]),
    }
}

fn fn_keys(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    if let Some(map) = input.as_map() {
        let keys: Vec<Value> = map.keys().map(|k| Value::String(k.clone())).collect();
        return Ok(vec![Value::Array(keys)]);
    }
    match input {
        Value::Array(a) => {
            let keys: Vec<Value> = (0..a.len()).map(|i| Value::Number(i as f64)).collect();
            Ok(vec![Value::Array(keys)])
        }
        _ => Ok(vec![Value::Array(vec![])]),
    }
}

fn fn_values(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    if let Some(map) = input.as_map() {
        let values: Vec<Value> = map.values().cloned().collect();
        return Ok(vec![Value::Array(values)]);
    }
    match input {
        Value::Array(a) => Ok(vec![Value::Array(a.clone())]),
        _ => Ok(vec![Value::Array(vec![])]),
    }
}

fn fn_empty(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    let is_empty = match input {
        Value::Null => true,
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        other => other.as_map().is_some_and(|map| map.is_empty()),
    };
    Ok(vec![Value::Bool(is_empty)])
}

// ============================================================================
// String functions
// ============================================================================

fn fn_text(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    Ok(vec![Value::String(input.to_text())])
}

fn fn_upper(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    Ok(vec![Value::String(input.to_text().to_uppercase())])
}

fn fn_lower(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    Ok(vec![Value::String(input.to_text().to_lowercase())])
}

fn fn_trim(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    Ok(vec![Value::String(input.to_text().trim().to_string())])
}

fn fn_split(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    let sep = args.get(1).map(|v| v.to_text()).unwrap_or_default();
    Ok(vec![super::eval::split_text(&input.to_text(), &sep)])
}

fn fn_join(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    let sep = args.get(1).map(|v| v.to_text()).unwrap_or_default();
    let result = match input {
        Value::Array(a) => a.iter().map(|v| v.to_text()).collect::<Vec<_>>().join(&sep),
        _ => input.to_text(),
    };
    Ok(vec![Value::String(result)])
}

fn fn_replace(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    let from = args.get(1).map(|v| v.to_text()).unwrap_or_default();
    let to = args.get(2).map(|v| v.to_text()).unwrap_or_default();
    Ok(vec![Value::String(input.to_text().replace(&from, &to))])
}

fn fn_lines(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    let count = input.to_text().lines().count();
    Ok(vec![Value::Number(count as f64)])
}

fn fn_words(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    let count = input.to_text().split_whitespace().count();
    Ok(vec![Value::Number(count as f64)])
}

fn fn_chars(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    let count = input.to_text().chars().count();
    Ok(vec![Value::Number(count as f64)])
}

fn fn_slugify(args: &[Value], ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    // The same style as heading slugs, `.slug`, so the two agree.
    let slug = ctx.slug_style.slug(&input.to_text());
    Ok(vec![Value::String(slug)])
}

// ============================================================================
// Boolean/filter functions
// ============================================================================

fn fn_contains(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    let pattern = args.get(1).map(|v| v.to_text()).unwrap_or_default();
    let result = input
        .to_text()
        .to_lowercase()
        .contains(&pattern.to_lowercase());
    Ok(vec![Value::Bool(result)])
}

fn fn_startswith(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    let pattern = args.get(1).map(|v| v.to_text()).unwrap_or_default();
    let result = input
        .to_text()
        .to_lowercase()
        .starts_with(&pattern.to_lowercase());
    Ok(vec![Value::Bool(result)])
}

fn fn_endswith(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    let pattern = args.get(1).map(|v| v.to_text()).unwrap_or_default();
    let result = input
        .to_text()
        .to_lowercase()
        .ends_with(&pattern.to_lowercase());
    Ok(vec![Value::Bool(result)])
}

/// How many compiled patterns are kept. A query uses a handful, and one
/// whose pattern differs for every value gains nothing from keeping more.
const REGEX_CACHE_SIZE: usize = 32;

thread_local! {
    static REGEX_CACHE: RefCell<HashMap<String, Regex>> = RefCell::new(HashMap::new());
}

/// Run `with` on the compiled regex for `pattern`, or give the error for a
/// pattern that is invalid, rather than silently treating it as a
/// non-match.
///
/// The regex is compiled once and kept. `matches` compiled its pattern for
/// every value it was given, which with a class such as `\w` or `\d` in it
/// is a third of a millisecond each time: `select(matches("^\\w+ \\d+$"))`
/// took 7 seconds over 20,000 headings. It is used where it is kept, too:
/// a clone starts with empty scratch space, and filling that for each
/// value cost more than the match.
fn with_regex<T>(pattern: &str, with: impl FnOnce(&Regex) -> T) -> Result<T, QueryError> {
    REGEX_CACHE.with_borrow_mut(|cache| {
        if !cache.contains_key(pattern) {
            let regex = Regex::new(pattern).map_err(|e| {
                QueryError::new(
                    QueryErrorKind::InvalidRegex {
                        pattern: pattern.to_string(),
                        error: e.to_string(),
                    },
                    Span::default(),
                    String::new(),
                )
            })?;
            if cache.len() >= REGEX_CACHE_SIZE {
                cache.clear();
            }
            cache.insert(pattern.to_string(), regex);
        }
        Ok(with(&cache[pattern]))
    })
}

/// The compiled regex for `pattern`, to keep, as a regex filter does.
pub(crate) fn compiled_regex(pattern: &str) -> Result<Regex, QueryError> {
    with_regex(pattern, Regex::clone)
}

fn fn_matches(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    let pattern = args.get(1).map(|v| v.to_text()).unwrap_or_default();
    let matched = with_regex(&pattern, |regex| regex.is_match(&input.to_text()))?;

    Ok(vec![Value::Bool(matched)])
}

fn fn_has(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    let key = args.get(1).map(|v| v.to_text()).unwrap_or_default();

    let result = input.as_map().is_some_and(|map| map.contains_key(&key));

    Ok(vec![Value::Bool(result)])
}

fn fn_type(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    Ok(vec![Value::String(input.kind().to_string())])
}

// ============================================================================
// Content functions
// ============================================================================

fn fn_content(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    match input {
        Value::Heading(h) => Ok(vec![Value::String(h.content.to_string())]),
        _ => Ok(vec![Value::String(input.to_text())]),
    }
}

fn fn_md(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    match input {
        Value::Heading(h) => Ok(vec![Value::String(h.raw_md.to_string())]),
        _ => Ok(vec![Value::String(input.to_text())]),
    }
}

fn fn_url(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    match input {
        Value::Link(l) => Ok(vec![Value::String(l.url.clone())]),
        Value::Image(i) => Ok(vec![Value::String(i.src.clone())]),
        _ => Ok(vec![Value::Null]),
    }
}

fn fn_lang(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    match input {
        Value::Code(c) => Ok(vec![
            c.language.clone().map(Value::String).unwrap_or(Value::Null),
        ]),
        _ => Ok(vec![Value::Null]),
    }
}

// ============================================================================
// Aggregation functions
// ============================================================================

fn fn_stats(args: &[Value], ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let _ = args;
    let mut obj = indexmap::IndexMap::new();
    obj.insert(
        "headings".to_string(),
        Value::Number(ctx.headings.len() as f64),
    );
    obj.insert(
        "code_blocks".to_string(),
        Value::Number(ctx.code_blocks.len() as f64),
    );
    obj.insert("links".to_string(), Value::Number(ctx.links().len() as f64));
    obj.insert("images".to_string(), Value::Number(ctx.images.len() as f64));
    obj.insert("tables".to_string(), Value::Number(ctx.tables.len() as f64));
    obj.insert("lists".to_string(), Value::Number(ctx.lists.len() as f64));
    obj.insert(
        "words".to_string(),
        Value::Number(ctx.document.word_count as f64),
    );
    Ok(vec![Value::Object(obj)])
}

/// What `levels`, `langs` and `types` count: the matching elements of the
/// input when it is an array, such as the collected stream in `.h2 |
/// levels`, and the whole document's otherwise (`. | levels`, or `levels`
/// on its own).
fn counted<'a, T>(
    input: Option<&'a Value>,
    pick: impl Fn(&'a Value) -> Option<T>,
    document: impl Iterator<Item = T>,
) -> Vec<T> {
    match input {
        Some(Value::Array(items)) => items.iter().filter_map(pick).collect(),
        _ => document.collect(),
    }
}

fn fn_levels(args: &[Value], ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let levels = counted(
        args.first(),
        |v| match v {
            Value::Heading(h) => Some(h.level),
            _ => None,
        },
        ctx.headings.iter().map(|h| h.level),
    );
    let mut counts = std::collections::HashMap::new();
    for level in levels {
        *counts.entry(level).or_insert(0) += 1;
    }

    let mut obj = indexmap::IndexMap::new();
    for level in 1..=6u8 {
        if let Some(count) = counts.get(&level) {
            obj.insert(format!("h{}", level), Value::Number(*count as f64));
        }
    }
    Ok(vec![Value::Object(obj)])
}

fn fn_langs(args: &[Value], ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let langs = counted(
        args.first(),
        |v| match v {
            Value::Code(c) => Some(c.language.as_deref()),
            _ => None,
        },
        ctx.code_blocks.iter().map(|c| c.language.as_deref()),
    );
    // Sorted, so the same document always prints the same object.
    let mut counts = std::collections::BTreeMap::new();
    for lang in langs {
        *counts
            .entry(lang.unwrap_or("none").to_string())
            .or_insert(0) += 1;
    }

    let mut obj = indexmap::IndexMap::new();
    for (lang, count) in counts {
        obj.insert(lang, Value::Number(count as f64));
    }
    Ok(vec![Value::Object(obj)])
}

fn fn_types(args: &[Value], ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let types = counted(
        args.first(),
        |v| match v {
            Value::Link(l) => Some(l.link_type.as_str()),
            _ => None,
        },
        ctx.links().iter().map(|l| l.link_type.as_str()),
    );
    // Sorted, so the same document always prints the same object.
    let mut counts = std::collections::BTreeMap::new();
    for typ in types {
        *counts.entry(typ.to_string()).or_insert(0) += 1;
    }

    let mut obj = indexmap::IndexMap::new();
    for (typ, count) in counts {
        obj.insert(typ, Value::Number(count as f64));
    }
    Ok(vec![Value::Object(obj)])
}

// ============================================================================
// Utility functions
// ============================================================================

fn fn_limit(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    let n = args
        .get(1)
        .and_then(|v| {
            if let Value::Number(n) = v {
                Some(*n as usize)
            } else {
                None
            }
        })
        .unwrap_or(0);

    match input {
        Value::Array(a) => Ok(vec![Value::Array(a.iter().take(n).cloned().collect())]),
        Value::String(s) => Ok(vec![Value::String(s.chars().take(n).collect())]),
        _ => Ok(vec![input.clone()]),
    }
}

fn fn_skip(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    let n = args
        .get(1)
        .and_then(|v| {
            if let Value::Number(n) = v {
                Some(*n as usize)
            } else {
                None
            }
        })
        .unwrap_or(0);

    match input {
        Value::Array(a) => Ok(vec![Value::Array(a.iter().skip(n).cloned().collect())]),
        Value::String(s) => Ok(vec![Value::String(s.chars().skip(n).collect())]),
        _ => Ok(vec![input.clone()]),
    }
}

/// Position `n` within a sequence of `len`, counting from the end when
/// negative, or `None` when it falls outside.
///
/// Worked in f64 throughout: `nth(-1e300)` cast to i64 saturated, and then
/// negating it overflowed, which panicked in a debug build and wrapped to
/// the first element in a release one. An index too far back gave the
/// first element too, through a saturating subtraction.
fn resolve_index(n: f64, len: usize) -> Option<usize> {
    let n = n.trunc();
    let idx = if n < 0.0 { len as f64 + n } else { n };
    (idx >= 0.0 && idx < len as f64).then_some(idx as usize)
}

fn fn_nth(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    let n = match args.get(1) {
        Some(Value::Number(n)) => *n,
        _ => 0.0,
    };

    match input {
        Value::Array(a) => Ok(resolve_index(n, a.len())
            .map(|i| vec![a[i].clone()])
            .unwrap_or_default()),
        Value::String(s) => Ok(resolve_index(n, s.chars().count())
            .and_then(|i| s.chars().nth(i))
            .map(|c| vec![Value::String(c.to_string())])
            .unwrap_or_default()),
        _ => Ok(vec![]),
    }
}

fn fn_min(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    match input {
        Value::Array(a) => {
            let min = a
                .iter()
                .filter_map(|v| {
                    if let Value::Number(n) = v {
                        Some(*n)
                    } else {
                        None
                    }
                })
                .fold(f64::INFINITY, f64::min);
            if min.is_infinite() {
                Ok(vec![Value::Null])
            } else {
                Ok(vec![Value::Number(min)])
            }
        }
        Value::Number(n) => Ok(vec![Value::Number(*n)]),
        _ => Ok(vec![Value::Null]),
    }
}

fn fn_max(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    match input {
        Value::Array(a) => {
            let max = a
                .iter()
                .filter_map(|v| {
                    if let Value::Number(n) = v {
                        Some(*n)
                    } else {
                        None
                    }
                })
                .fold(f64::NEG_INFINITY, f64::max);
            if max.is_infinite() {
                Ok(vec![Value::Null])
            } else {
                Ok(vec![Value::Number(max)])
            }
        }
        Value::Number(n) => Ok(vec![Value::Number(*n)]),
        _ => Ok(vec![Value::Null]),
    }
}

fn fn_add(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    match input {
        Value::Array(a) => {
            // Check if all are numbers
            let all_numbers = a.iter().all(|v| matches!(v, Value::Number(_)));
            if all_numbers {
                let sum: f64 = a
                    .iter()
                    .filter_map(|v| {
                        if let Value::Number(n) = v {
                            Some(*n)
                        } else {
                            None
                        }
                    })
                    .sum();
                Ok(vec![Value::Number(sum)])
            } else {
                // Concatenate as strings
                let concat: String = a.iter().map(|v| v.to_text()).collect();
                Ok(vec![Value::String(concat)])
            }
        }
        _ => Ok(vec![input.clone()]),
    }
}

fn fn_not(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    Ok(vec![Value::Bool(!input.is_truthy())])
}

fn fn_null(_args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    Ok(vec![Value::Null])
}

fn fn_debug(args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    let input = args.first().unwrap_or(&Value::Null);
    // Print to stderr for debugging
    eprintln!("[DEBUG] {:?}", input);
    Ok(vec![input.clone()])
}

/// Body for a [`Form`]. The engine evaluates the form itself, so this is
/// never called: with the right number of arguments the engine takes over,
/// and with any other the arity check rejects the call first.
fn fn_form(_args: &[Value], _ctx: &EvalContext) -> Result<Vec<Value>, QueryError> {
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cached() -> usize {
        REGEX_CACHE.with_borrow(|cache| cache.len())
    }

    /// `matches` compiled its pattern each time it was called, once for
    /// every value piped to it.
    #[test]
    fn a_pattern_is_compiled_once_and_kept() {
        let before = cached();
        assert!(compiled_regex(r"^\w+ \d+$").unwrap().is_match("Section 12"));
        assert!(!compiled_regex(r"^\w+ \d+$").unwrap().is_match("Section"));
        assert_eq!(cached(), before + 1);

        // An invalid pattern is an error each time, and is not kept.
        assert!(compiled_regex("(").is_err());
        assert!(compiled_regex("(").is_err());
        assert_eq!(cached(), before + 1);
    }

    /// A pattern built from each value is different every time, and must
    /// not be kept for ever.
    #[test]
    fn the_pattern_cache_stays_small() {
        for i in 0..4 * REGEX_CACHE_SIZE {
            assert!(
                compiled_regex(&format!("^{i}$"))
                    .unwrap()
                    .is_match(&i.to_string())
            );
        }
        assert!(cached() <= REGEX_CACHE_SIZE);
    }
}
