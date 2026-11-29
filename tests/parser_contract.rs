//! A snapshot of everything treemd extracts from one document covering every
//! construct that has broken here.
//!
//! This exists because three separate bugs shipped from this repo while the
//! whole suite was green. Each time the tests were asking a question narrow
//! enough to miss the answer: callout rendering was checked against
//! hand-written strings rather than parser output, list-item images were
//! checked only in the one shape where the two collection paths cannot
//! overlap, and nothing at all watched for a dependency changing extraction
//! wholesale. That last one took a manual diff of two built binaries across 82
//! documents to catch, and it found real code blocks being replaced by prose.
//!
//! So this test asserts the full extracted shape rather than a property of it.
//! Any change to what the parser reports fails it with a line diff, including
//! changes nobody thought to assert. A failure is not necessarily a bug: an
//! upstream fix will fail it too. Read the diff, decide which it is, and paste
//! the new output in.
//!
//! Regenerate with:
//!
//! ```sh
//! UPDATE_CONTRACT=1 cargo test --test parser_contract
//! ```

use treemd::parse_markdown;
use treemd::query::{self, Value};

/// Every construct that has broken in this repo, plus the ones next to them.
///
/// Do not tidy this file. The oddities are the point: the spaced destination,
/// the image inside a link, the list sitting directly against a fence.
const FIXTURE: &str = r#"---
title: Contract
draft: false
---

# Heading with an image ![heading-img](heading.png)

A paragraph with an ![inline](inline.png) image in it.

![standalone](standalone.png)

[![linked](badge.png)](https://ci.example)

![titled](titled.png "The Title")

![spaced](my image.png "Spaced Title")

## Lists

- tight item ![tight](tight.png)
- tight item with a [link](https://example.com)

- loose item ![loose](loose.png)

- loose second ![loose2](loose2.png)

- multi-block item

  ![nested-in-item](nested.png)

- item with its own image ![own](own.png)

  and a nested one ![nested](nested2.png)

- item holding a fence

  ```rust
  fn in_list_item() {}
  ```

- [ ] nested outer
  - [x] nested inner ![nested-deep-img](deep.png)
    1. nested deep

## Blockquotes

> - quoted step
>
>   quoted continuation

> a plain quote

> first line
> second line
> third line

> ![quoted-img](quoted.png)

> a [quoted link](https://quoted.example)

> - a list inside a quote
>
> ```rust
> fn after_list_in_quote() {}
> ```

> some prose inside a quote
>
> ```rust
> fn after_prose_in_quote() {}
> ```

## Callouts

> [!NOTE] Single line callout

> [!WARNING] Multi line callout
> body line one
> body line two

> [!TIP] Callout with a fence
> before the fence
>
> ```rust
> fn in_callout() {}
> ```

## Code

```rust
fn top_level() {}
```

```
no language
```

## Table

| Column A | B |
|----------|---|
| 1        | 2 |

## Braces

### GET /users/{id}

### JSON {"a": 1}

### Install {#install .wide}

### Escaped \{#literal}

Setext with a placeholder {name}
--------------------------------
"#;

/// One line per extracted value, in a fixed order, so a change shows up as a
/// line diff rather than a wall of restructured debug output.
fn contract(md: &str) -> String {
    let doc = parse_markdown(md);
    let mut out = String::new();

    let q = |query: &str| -> Vec<Value> {
        query::execute(&doc, query).unwrap_or_else(|e| panic!("query {query:?} failed: {e}"))
    };
    out.push_str("== headings ==\n");
    for v in q(".h") {
        if let Value::Heading(h) = v {
            out.push_str(&format!("h{} {:?}\n", h.level, h.text));
        }
    }

    out.push_str("== images ==\n");
    for v in q(".img") {
        if let Value::Image(i) = v {
            out.push_str(&format!(
                "alt={:?} src={:?} title={:?}\n",
                i.alt, i.src, i.title
            ));
        }
    }

    out.push_str("== code ==\n");
    for v in q(".code") {
        if let Value::Code(c) = v {
            out.push_str(&format!(
                "lang={:?} start={} end={} body={:?}\n",
                c.language, c.start_line, c.end_line, c.content
            ));
        }
    }

    out.push_str("== blockquotes ==\n");
    for v in q(".quote") {
        if let Value::Blockquote(b) = v {
            out.push_str(&format!("{:?}\n", b.content));
        }
    }

    out.push_str("== lists ==\n");
    for v in q(".list") {
        if let Value::List(l) = v {
            out.push_str(&format!("ordered={} items={}\n", l.ordered, l.items.len()));
            for item in &l.items {
                out.push_str(&format!("  - {:?}\n", item.content));
            }
        }
    }

    out.push_str("== links ==\n");
    for v in q(".link") {
        if let Value::Link(l) = v {
            out.push_str(&format!("text={:?} url={:?}\n", l.text, l.url));
        }
    }

    out.push_str("== tables ==\n");
    for v in q(".table") {
        if let Value::Table(t) = v {
            out.push_str(&format!("headers={:?} rows={}\n", t.headers, t.rows.len()));
        }
    }

    out.push_str("== counts ==\n");
    for sel in [
        ".para", ".img", ".code", ".quote", ".list", ".link", ".table",
    ] {
        out.push_str(&format!("{} {}\n", sel, q(sel).len()));
    }

    out
}

#[test]
fn the_extracted_shape_of_every_construct_is_unchanged() {
    let actual = contract(FIXTURE);

    if std::env::var("UPDATE_CONTRACT").is_ok() {
        println!("\n----- BEGIN CONTRACT -----\n{actual}----- END CONTRACT -----\n");
        panic!("UPDATE_CONTRACT set: copy the block above into EXPECTED");
    }

    if actual != EXPECTED {
        // Compared as sets rather than pairwise. One inserted line shifts every
        // line after it, and a positional diff reports all of them, which
        // buries the one line that actually changed.
        let expected_lines: Vec<&str> = EXPECTED.lines().collect();
        let actual_lines: Vec<&str> = actual.lines().collect();

        let mut diff = String::new();
        for line in &expected_lines {
            if !actual_lines.contains(line) {
                diff.push_str(&format!("  gone: {line}\n"));
            }
        }
        for line in &actual_lines {
            if !expected_lines.contains(line) {
                diff.push_str(&format!("  new:  {line}\n"));
            }
        }
        if diff.is_empty() {
            diff.push_str("  (same lines, different order)\n");
        }

        panic!(
            "what treemd extracts has changed.\n\n{diff}\nIf this came from a parser upgrade, \
             check each line is an improvement, then regenerate with \
             UPDATE_CONTRACT=1 cargo test --test parser_contract"
        );
    }
}

/// The parser reads a `{...}` block that ends a heading as attributes and
/// drops it, whatever is inside: `## GET /users/{id}` was listed as
/// `GET /users/` and `-s 'GET /users/{id}'` found nothing. Only a block of
/// `#id`, `.class` and `key=value` tokens (or Pandoc's `-`) is attributes;
/// anything else is the heading's text.
#[test]
fn a_heading_keeps_a_trailing_brace_block_that_is_not_attributes() {
    for (source, text) in [
        // Text: a bare word, JSON, an empty block, punctuation.
        ("## GET /users/{id}\n", "GET /users/{id}"),
        ("## JSON {\"a\": 1}\n", "JSON {\"a\": 1}"),
        ("## Placeholder {}\n", "Placeholder {}"),
        ("## Spread {...}\n", "Spread {...}"),
        ("## Shell ${HOME}\n", "Shell ${HOME}"),
        ("## Set {a, b}\n", "Set {a, b}"),
        ("## Mixed {#id word}\n", "Mixed {#id word}"),
        ("## Call {.map(f)}\n", "Call {.map(f)}"),
        ("## Trailing spaces {id}   \n", "Trailing spaces {id}"),
        ("## Windows {id}\r\nbody\r\n", "Windows {id}"),
        ("## No newline {id}", "No newline {id}"),
        ("## After a closer ## {id}\n", "After a closer ## {id}"),
        ("> ## Quoted {id}\n> body\n", "Quoted {id}"),
        ("- ## Listed {id}\n", "Listed {id}"),
        ("Setext {id}\n===========\n", "Setext {id}"),
        ("Two\nlines {id}\n----------\n", "Two lines {id}"),
        ("> Quoted setext {id}\n> ---\n", "Quoted setext {id}"),
        // Inline markup in and around the block is still read as markup.
        ("## An *emphasized {word*}\n", "An emphasized {word}"),
        (
            "## A [link][r] {id}\n\n[r]: https://example.com\n",
            "A link {id}",
        ),
        // An escaped brace is how to write one that is text.
        ("## Escaped \\{#literal}\n", "Escaped {#literal}"),
        // Attributes, stripped as before.
        ("## Install {#install .wide}\n", "Install"),
        ("## Only an id {#only}\n", "Only an id"),
        ("## A class {.wide}\n", "A class"),
        ("## Numbered id {#1-intro}\n", "Numbered id"),
        ("## Pandoc {-}\n", "Pandoc"),
        ("## Pandoc {#sec:intro .unnumbered}\n", "Pandoc"),
        ("## Quarto {background-color=\"aqua\"}\n", "Quarto"),
        ("## Mixed {#id data-level=2}\n", "Mixed"),
        ("Setext {#id}\n============\n", "Setext"),
        // Never an attribute block, and untouched.
        ("## Mid {id} sentence\n", "Mid {id} sentence"),
        ("## Closed {id} ##\n", "Closed {id}"),
        ("## Template {{name}}\n", "Template {{name}}"),
        ("## Format {:>8}\n", "Format {:>8}"),
    ] {
        let doc = parse_markdown(source);
        assert_eq!(doc.headings.len(), 1, "{source:?}");
        assert_eq!(doc.headings[0].text, text, "{source:?}");
    }
}

/// Putting the text back must not move anything: offsets and lengths are
/// still those of the document as written.
#[test]
fn a_restored_brace_block_leaves_offsets_alone() {
    let source = "# A {x}\none\n\n## GET /users/{id}\ntwo\n\n## Last {#id}\nthree\n";
    let doc = parse_markdown(source);
    let texts: Vec<&str> = doc.headings.iter().map(|h| h.text.as_str()).collect();
    assert_eq!(texts, ["A {x}", "GET /users/{id}", "Last"]);
    assert_eq!(doc.content, source);
    assert_eq!(
        doc.extract_section("GET /users/{id}").as_deref(),
        Some("two")
    );
    assert_eq!(
        doc.extract_section("A {x}").as_deref(),
        Some("one\n\n## GET /users/{id}\ntwo\n\n## Last {#id}\nthree")
    );
    assert_eq!(doc.heading_lines(), [1, 4, 7]);
}

/// Generated output, not hand-written. Verified against turbovault-parser
/// 2.1.0, which fixed quoted images and links, quoted fences after a list,
/// and code block line numbers. The `start`/`end` pairs are the opening and
/// closing fence rows and were checked against the fixture by hand.
///
/// Since 3.3 the first heading reads `Heading with an image`. It used to end
/// in its image's alt, `heading-img`, copied into the heading text as well as
/// onto the image (Epistates/turbovault#78).
///
/// The headings under `Braces` are as treemd reports them, not the parser:
/// it drops every trailing `{...}` block, and treemd puts back the ones that
/// are text. See `a_heading_keeps_a_trailing_brace_block_that_is_not_attributes`.
const EXPECTED: &str = r#"== headings ==
h1 "Heading with an image"
h2 "Lists"
h2 "Blockquotes"
h2 "Callouts"
h2 "Code"
h2 "Table"
h2 "Braces"
h3 "GET /users/{id}"
h3 "JSON {\"a\": 1}"
h3 "Install"
h3 "Escaped {#literal}"
h2 "Setext with a placeholder {name}"
== images ==
alt="heading-img" src="heading.png" title=None
alt="inline" src="inline.png" title=None
alt="standalone" src="standalone.png" title=None
alt="linked" src="badge.png" title=None
alt="titled" src="titled.png" title=Some("The Title")
alt="spaced" src="my image.png" title=Some("Spaced Title")
alt="tight" src="tight.png" title=None
alt="loose" src="loose.png" title=None
alt="loose2" src="loose2.png" title=None
alt="nested-in-item" src="nested.png" title=None
alt="own" src="own.png" title=None
alt="nested" src="nested2.png" title=None
alt="nested-deep-img" src="deep.png" title=None
alt="quoted-img" src="quoted.png" title=None
== code ==
lang=Some("rust") start=37 end=39 body="fn in_list_item() {}"
lang=Some("rust") start=63 end=65 body="fn after_list_in_quote() {}"
lang=Some("rust") start=69 end=71 body="fn after_prose_in_quote() {}"
lang=Some("rust") start=84 end=86 body="fn in_callout() {}"
lang=Some("rust") start=90 end=92 body="fn top_level() {}"
lang=None start=94 end=96 body="no language"
== blockquotes ==
"- quoted step\n\n  quoted continuation"
"a plain quote"
"first line\nsecond line\nthird line"
"![quoted-img](quoted.png)"
"a [quoted link](https://quoted.example)"
"- a list inside a quote\n\n```rust\nfn after_list_in_quote() {}\n```"
"some prose inside a quote\n\n```rust\nfn after_prose_in_quote() {}\n```"
"[!NOTE] Single line callout"
"[!WARNING] Multi line callout\nbody line one\nbody line two"
"[!TIP] Callout with a fence\nbefore the fence\n\n```rust\nfn in_callout() {}\n```"
== lists ==
ordered=false items=8
  - "tight item ![tight](tight.png)"
  - "tight item with a [link](https://example.com)"
  - "loose item ![loose](loose.png)"
  - "loose second ![loose2](loose2.png)"
  - "multi-block item"
  - "item with its own image ![own](own.png)"
  - "item holding a fence"
  - "nested outer"
ordered=false items=1
  - "nested inner ![nested-deep-img](deep.png)"
ordered=true items=1
  - "nested deep"
ordered=false items=1
  - "quoted step"
ordered=false items=1
  - "a list inside a quote"
== links ==
text="linked" url="https://ci.example"
text="link" url="https://example.com"
text="quoted link" url="https://quoted.example"
== tables ==
headers=["Column A", "B"] rows=1
== counts ==
.para 16
.img 14
.code 6
.quote 10
.list 5
.link 3
.table 1
"#;
