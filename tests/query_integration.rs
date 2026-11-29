//! Integration tests for the public query API (`query::execute`) and
//! `parse_markdown`, exercising the correctness fixes end-to-end.

use treemd::parse_markdown;
use treemd::query::{self, Function, Registry, Value};

/// A document with front matter, two top-level sections, code under two
/// headings, a table, a quote, two links and an image.
const GUIDE: &str = "---\ntitle: Demo\ntags: [rust, cli]\ndraft: false\n---\n# Title\n\n\
    Intro para with [ext](https://example.com) and ![pic](a.png).\n\n## Install\n\n\
    ```rust\nfn main() {}\n```\n\nSome text.\n\n### Prereqs\n\n- one\n- two\n\n\
    ```sh\necho hi\n```\n\n## Usage\n\n| A | B |\n|---|---|\n| 1 | 2 |\n| 3 | 4 |\n\n\
    > quote here\n\n## API\n\nMore text with [anchor](#install).\n\n# Second\n\n## Sub\n\n\
    para two\n";

/// What a query that matches nothing returns.
const NOTHING: [&str; 0] = [];

/// Run a query and return the result values' plain-text representations.
fn run(md: &str, q: &str) -> Vec<String> {
    let doc = parse_markdown(md);
    query::execute(&doc, q)
        .unwrap_or_else(|e| panic!("query {q:?} failed: {e}"))
        .iter()
        .map(|v| v.to_text())
        .collect()
}

/// Run a query expecting it to error.
fn run_err(md: &str, q: &str) {
    let doc = parse_markdown(md);
    assert!(
        query::execute(&doc, q).is_err(),
        "expected query {q:?} to error"
    );
}

// ---------------------------------------------------------------------------
// Parser consolidation (item 1)
// ---------------------------------------------------------------------------

#[test]
fn crlf_section_extraction_excludes_heading_and_underline() {
    // CRLF file with a multibyte char — must not panic and must exclude the
    // heading lines from the body.
    let md = "# Top\r\naaa\r\nccé\r\n# Next\r\n";
    let out = run(md, ".h[Top] | .content");
    assert_eq!(out.len(), 1);
    assert!(out[0].contains("aaa"));
    assert!(out[0].contains("ccé"));
    assert!(!out[0].contains("# Top"));
    assert!(!out[0].contains("# Next"));
}

#[test]
fn setext_content_excludes_underline() {
    let md = "Title\n=====\nbody\n\nSub\n-----\nsub body\n";
    let out = run(md, ".h2 | .content");
    assert_eq!(out, vec!["sub body".to_string()]);
}

#[test]
fn eof_solo_heading_has_empty_content() {
    let md = "# First\nbody\n\n# Solo";
    let out = run(md, ".h[Solo] | .content");
    assert_eq!(out, vec![String::new()]);
}

// ---------------------------------------------------------------------------
// Property chaining (item 4a)
// ---------------------------------------------------------------------------

#[test]
fn property_chain_applies_to_each_element() {
    let md = "# A\ntext\n## Sub\nx\n";
    assert_eq!(run(md, ".h2.text"), vec!["Sub".to_string()]);
}

#[test]
fn property_chain_multi() {
    let md = "# H1\n## H2a\n## H2b\n";
    assert_eq!(run(md, ".h2.text"), vec!["H2a", "H2b"]);
}

// ---------------------------------------------------------------------------
// Pipe context restore (item 5a)
// ---------------------------------------------------------------------------

#[test]
fn pipe_inside_object_restores_current() {
    let md = "# Title\ntext\n";
    let doc = parse_markdown(md);
    let out = query::execute(&doc, ".h1 | {a: (.text | upper), b: .level}").unwrap();
    assert_eq!(out.len(), 1);
    if let Value::Object(o) = &out[0] {
        assert_eq!(o.get("a").map(|v| v.to_text()), Some("TITLE".to_string()));
        assert_eq!(o.get("b").map(|v| v.to_text()), Some("1".to_string()));
    } else {
        panic!("expected object, got {:?}", out[0]);
    }
}

// ---------------------------------------------------------------------------
// Arithmetic / lexer (item 3)
// ---------------------------------------------------------------------------

#[test]
fn subtraction_lexes_as_two_numbers() {
    assert_eq!(run("# X\n", "5-3"), vec!["2".to_string()]);
}

#[test]
fn negative_literal_in_prefix_position() {
    assert_eq!(run("# X\n", "-3"), vec!["-3".to_string()]);
}

#[test]
fn malformed_number_errors() {
    run_err("# X\n", "1.2.3");
}

// ---------------------------------------------------------------------------
// Indexing / slicing (item 5b)
// ---------------------------------------------------------------------------

#[test]
fn array_single_index() {
    assert_eq!(run("# X\n", "[10,20,30][1]"), vec!["20".to_string()]);
}

#[test]
fn array_negative_index() {
    assert_eq!(run("# X\n", "[10,20,30][-1]"), vec!["30".to_string()]);
}

/// A dot followed by an operator or brackets is the identity. Only the end
/// of the query and a few closing tokens were accepted after it, so each of
/// these was a parse error.
#[test]
fn identity_before_an_operator_or_brackets() {
    assert_eq!(run("# X\n", "\"a\" | . == \"a\""), vec!["true"]);
    assert_eq!(run("# X\n", "5 | . + 1"), vec!["6"]);
    assert_eq!(run("# X\n", "[1, 2] | .[]"), vec!["1", "2"]);
    assert_eq!(run("# X\n", "[1, 2] | .[1]"), vec!["2"]);
    assert_eq!(run("# X\n", "[3, 4] | .[] | select(. == 4)"), vec!["4"]);
}

/// An index after a stream of arrays applies to each array. It indexed the
/// stream, so `.table[0].rows[][0]` returned the first row's cells rather
/// than the first cell of each row.
#[test]
fn index_applies_to_each_array_in_a_stream() {
    let md = "| a | b |\n|---|---|\n| 1 | 2 |\n| 3 | 4 |\n\n| c |\n|---|\n| 5 |\n";
    assert_eq!(run(md, ".table[0].rows[][0]"), vec!["1", "3"]);
    assert_eq!(run(md, ".table[0].rows[][-1]"), vec!["2", "4"]);
    assert_eq!(run(md, ".table[0].rows[0][1]"), vec!["2"]);
    assert_eq!(run(md, ".table.rows[0] | .[0]"), vec!["1", "5"]);
    assert_eq!(run(md, ".table[].rows[] | count"), vec!["3"]);
    // A stream of non-arrays is still indexed as a stream.
    assert_eq!(
        run("# A\n## B\n## C\n", "(.h | select(.level == 2))[0] | .text"),
        vec!["B"]
    );
}

/// A second index on a selector replaced the first, so `.h2[1:][0]` was
/// `.h2[0]`.
#[test]
fn a_second_index_applies_to_what_the_first_one_left() {
    assert_eq!(run(GUIDE, ".h2[1:][0] | text"), ["Usage"]);
    assert_eq!(run(GUIDE, ".h2[1:][1:] | text"), ["API", "Sub"]);
    assert_eq!(run(GUIDE, ".h2[-2:][-1] | text"), ["Sub"]);
    assert_eq!(run(GUIDE, ".h2[1:][] | text"), ["Usage", "API", "Sub"]);
    assert_eq!(run(GUIDE, ".h2[0][0] | text"), ["Install"]);
    assert_eq!(run(GUIDE, ".h2[0][1] | text"), NOTHING);
    // Front matter is one value, and an index picks from it as before.
    assert_eq!(run(GUIDE, ".fm[0] | keys"), ["draft\ntags\ntitle"]);
    assert_eq!(run(GUIDE, ".fm[-1] | keys"), ["draft\ntags\ntitle"]);
    assert_eq!(run(GUIDE, ".fm[1:]"), NOTHING);
}

/// `[]` is iteration, and on an object that is its values, as in jq.
/// `{a: 1, b: 2} | .[]` and `.fm[]` handed the object back whole.
#[test]
fn empty_brackets_run_through_the_values_of_an_object() {
    assert_eq!(run("", "{a: 1, b: 2} | .[]"), ["1", "2"]);
    assert_eq!(run(GUIDE, ".fm[]"), ["false", "rust\ncli", "Demo"]);
    assert_eq!(
        run(GUIDE, ".fm | .[] | type"),
        ["boolean", "array", "string"]
    );
    assert_eq!(run(GUIDE, ".fm[] | count"), ["3"]);
    assert_eq!(run("", "{k: {b: 1, c: 2}} | .k[]"), ["1", "2"]);
    // A key named like a selector (`.a` is `.link`) reads the same way.
    assert_eq!(run("", "{a: {b: 1, c: 2}} | .a[]"), ["1", "2"]);
    assert_eq!(run("", "{a: [1, 2], b: [3]} | .[] | .[]"), ["1", "2", "3"]);
    assert_eq!(run("# No front matter\n", ".fm[]"), NOTHING);
    // Arrays and selectors iterate as they did.
    assert_eq!(run("", "[1, 2] | .[]"), ["1", "2"]);
    assert_eq!(run(GUIDE, ".h1[] | text"), ["Title", "Second"]);
}

/// `nth(-1e300)` overflowed negating the saturated index (a panic in debug
/// builds, the first element in release), and any index too far back gave
/// the first element.
#[test]
fn nth_out_of_range_is_empty() {
    let md = "# X\n";
    assert_eq!(run(md, "[1, 2, 3] | nth(-1)"), vec!["3"]);
    assert_eq!(run(md, "[1, 2, 3] | nth(1)"), vec!["2"]);
    assert!(run(md, "[1, 2, 3] | nth(-4)").is_empty());
    assert!(run(md, "[1, 2, 3] | nth(-1e300)").is_empty());
    assert!(run(md, "[1, 2, 3] | nth(1e300)").is_empty());
    assert_eq!(run(md, "\"abc\" | nth(-1)"), vec!["c"]);
    assert!(run(md, "\"abc\" | nth(-1e300)").is_empty());
}

/// Each result as compact JSON, for results that are arrays or objects.
fn json(md: &str, q: &str) -> Vec<String> {
    let doc = parse_markdown(md);
    query::execute(&doc, q)
        .unwrap_or_else(|e| panic!("query {q:?} failed: {e}"))
        .iter()
        .map(|v| v.to_json().to_string())
        .collect()
}

/// A slice of an array is an array, as in jq. It was a stream of the
/// items, so `.fm.tags[1:] | count` counted 1.
#[test]
fn array_slice() {
    let md = "---\ntags: [a, b, c]\n---\n# X\n## Y\n## Z\n";
    assert_eq!(json(md, "[10,20,30][0:2]"), ["[10,20]"]);
    assert_eq!(json(md, "[1, 2, 3] | .[1:]"), ["[2,3]"]);
    assert_eq!(json(md, ".fm.tags[1:]"), [r#"["b","c"]"#]);
    assert_eq!(run(md, ".fm.tags[1:] | count"), ["2"]);
    // Past either end of an array is null.
    assert_eq!(json(md, "[1, 2, 3] | .[7]"), ["null"]);
    assert_eq!(json(md, "[1, 2, 3] | .[-9]"), ["null"]);
    // Strings slice by character.
    assert_eq!(run(md, r#""trée" | .[1:3]"#), ["ré"]);
    // Selector results stay a stream.
    assert_eq!(run(md, ".h2[0:2] | count"), ["2"]);
    assert_eq!(run(md, "(.h | select(.level == 2))[0:1] | .text"), ["Y"]);
}

/// Arithmetic follows jq. Mismatched types used to give `null`, or for
/// `+` the two values' text run together (`{} + 1` was `{}1`), so a typo
/// passed as a result.
#[test]
fn arithmetic_follows_jq() {
    let md = "# X\n";
    for q in [
        r#""a" - 1"#,
        r#""a" + 1"#,
        "{} + 1",
        "[1] * 2",
        r#""10" / 2"#,
        r#"-"a""#,
        "true % 2",
        ".h | .text + 1",
    ] {
        run_err(md, q);
    }
    assert_eq!(json(md, "{a: 1, b: 1} + {b: 2}"), [r#"{"a":1,"b":2}"#]);
    assert_eq!(json(md, "[1, 2, 3, 2] - [2]"), ["[1,3]"]);
    assert_eq!(json(md, r#""a,b" / ",""#), [r#"["a","b"]"#]);
    assert_eq!(json(md, r#""ab" | split("")"#), [r#"["a","b"]"#]);
    assert_eq!(json(md, r#""" | split(",")"#), ["[]"]);
    assert_eq!(run(md, "1 + null"), ["1"]);
    assert_eq!(run(md, "null + null"), [""]);
    assert_eq!(run(md, "5.9 % 3"), ["2"]);
    assert_eq!(run(md, "-7 % 3"), ["-1"]);
    run_err(md, "1 % 0.5");
    assert_eq!(
        run(md, r#".h | .text + " " + (.level | tostring)"#),
        ["X 1"]
    );
}

/// Array subtraction compared every item on the left with every item on
/// the right, writing both out as JSON for each pair. The 20,000 headings
/// here would be 400 million pairs, which never finished. What it removes
/// is what `==` calls equal, as before.
#[test]
fn array_subtraction_looks_each_item_up_once() {
    let md: String = std::iter::once("# Top\n\n".to_string())
        .chain((0..20_000).map(|i| format!("## Section {i}\n\n")))
        .collect();
    assert_eq!(run(&md, "[.h] - [.h2] | .[] | text"), ["Top"]);
    assert_eq!(run(&md, "[.h | .line] - [.h2 | .line]"), ["1"]);
    assert_eq!(run(&md, "[.h | text] - [.h1 | text] | count"), ["20000"]);

    assert_eq!(json("", "[1, 2, 3, 2] - [2]"), ["[1,3]"]);
    assert_eq!(
        json(
            "",
            r#"[1, "1", null, false, [1], {a: 1}] - ["1", null, [1]]"#
        ),
        [r#"[1,false,{"a":1}]"#]
    );
    assert_eq!(json("", "[1, 2] - []"), ["[1,2]"]);
    assert_eq!(json("", "[] - [1]"), ["[]"]);
    // Numbers are taken away when `==` says they are equal, rounding
    // error and all.
    assert_eq!(run("", "0.1 + 0.2 == 0.3"), ["true"]);
    assert_eq!(json("", "[0.1 + 0.2, 1, 5] - [0.3, 5]"), ["[1]"]);
    assert_eq!(json("", "[1, 2, 3] - [2.5, 0, 3]"), ["[1,2]"]);
}

/// A key that is not there is null, as in jq, so a default works. It was an
/// error, which `//` could not catch.
#[test]
fn a_missing_key_is_null() {
    let md = "---\ntitle: T\n---\n# X\n";
    assert_eq!(run(md, ".fm.draft // false"), ["false"]);
    assert_eq!(run(md, "{a: 1} | .b // 2"), ["2"]);
    assert_eq!(run(md, ".h1[0].parent.text // \"top\""), ["top"]);
    // An element's properties are fixed; a typo is still an error.
    run_err(md, ".h | .txt");
}

/// Keys with a dash or a space had no syntax: `.fm["k"]` matched nothing,
/// and `.["k"]` and `."k"` were parse errors.
#[test]
fn quoted_keys() {
    let md = "---\ndraft-of: 3\nmy key: 4\n---\n# X\n";
    assert_eq!(run(md, r#".fm["draft-of"]"#), ["3"]);
    assert_eq!(run(md, r#".fm."draft-of""#), ["3"]);
    assert_eq!(run(md, r#".fm | .["my key"]"#), ["4"]);
    assert_eq!(run(md, r#".fm | ."my key""#), ["4"]);
    assert_eq!(run(md, r#"{"a-b": 1} | .["a-b"]"#), ["1"]);
    // A quoted name is a key even when it spells a selector.
    assert_eq!(run(md, r#"{h2: 5} | ."h2""#), ["5"]);
    // On a selector a quoted filter still matches whole text.
    assert_eq!(run(md, r#".h["X"] | .text"#), ["X"]);
}

/// Three parser fixes from turbovault-parser 4.0.1 (Epistates/turbovault#120).
#[test]
fn fences_and_quoted_tables_parse_as_written() {
    // A block's language is the first word of its info string, so rustdoc's
    // `rust,no_run` and `python title="x"` are found by language.
    let md = "# T\n\n```rust,no_run\nfn a() {}\n```\n\n```python title=\"x\"\nb\n```\n";
    assert_eq!(run(md, ".code | .lang"), ["rust", "python"]);
    assert_eq!(run(md, ".code[rust] | .text"), ["fn a() {}"]);

    // An empty fence is closed, so the paragraph after it is still one.
    let md = "# T\n\n```\n```\n\nafter\n\n```sh\nx\n```\n";
    assert_eq!(run(md, ".para | .text"), ["after"]);
    assert_eq!(run(md, ".code | count"), ["2"]);

    // A table inside a blockquote keeps its cells.
    let md = "# T\n\n> | q | r |\n> |---|---|\n> | 1 | 2 |\n";
    assert_eq!(json(md, ".table | .headers"), [r#"["q","r"]"#]);
    assert_eq!(json(md, ".table | .rows"), [r#"[["1","2"]]"#]);
}

/// A bare filter runs to the `]`. Lexed as tokens, `c++` was a parse error,
/// `c#` an unexpected character, and `-d` lost its `-`.
#[test]
fn bare_filters_take_the_text_as_written() {
    let md = "# Getting Started\n## d-pad\n## dial\n\n```c++\na\n```\n\n```c#\nb\n```\n\n\
              ```objective-c\nc\n```\n";
    assert_eq!(run(md, ".code[c++] | .text"), ["a"]);
    assert_eq!(run(md, ".code[c#] | .text"), ["b"]);
    assert_eq!(run(md, ".code[objective-c] | .text"), ["c"]);
    assert_eq!(run(md, ".h[Getting Started] | .text"), ["Getting Started"]);
    assert_eq!(run(md, ".h[-pad] | .text"), ["d-pad"]);
    // Indexes, slices and single words are read as before.
    assert_eq!(run(md, ".h2[ 1 ] | .text"), ["dial"]);
    assert_eq!(run(md, ".h2[-1:] | .text"), ["dial"]);
    assert_eq!(run(md, ".h2[d][0] | .text"), ["d-pad"]);
    // An array literal is not a filter.
    assert_eq!(json(md, "[.h2[] | .text]"), [r#"["d-pad","dial"]"#]);
}

/// The guide says a bare filter takes punctuation as text, but one holding
/// `,`, `|`, a quote or a bracket was read as query syntax and failed:
/// `.h[Tips, Tricks]` with `Expected ']', found ','`.
#[test]
fn a_bare_filter_takes_any_punctuation_as_text() {
    let md = "# Guide\n\n## Tips, Tricks\n\n## FAQ (new)\n\n## What's New\n\n## a|b\n\n\
              ## Say \"hi\"\n\n## Array[T]\n\nSee [the {x} form](#a).\n";
    for text in [
        "Tips, Tricks",
        "FAQ (new)",
        "What's New",
        "a|b",
        "Say \"hi\"",
        "Array[T]",
    ] {
        assert_eq!(run(md, &format!(".h[{text}] | text")), [text], "{text}");
    }
    assert_eq!(run(md, ".h[, tr] | text"), ["Tips, Tricks"]);
    assert_eq!(run(md, ".link[{x}] | text"), ["the {x} form"]);
    // After the filter the query goes on as usual.
    assert_eq!(run(md, ".h[Array[T]][0] | .level"), ["2"]);
    assert_eq!(
        json(md, "[.h[Tips, Tricks] | text, .h[a|b] | text]"),
        [r#"["Tips, Tricks","a|b"]"#]
    );
    // A quoted filter is a string as before, matching the whole text.
    assert_eq!(run(md, r#".h["tips, tricks"] | text"#), ["Tips, Tricks"]);
    assert_eq!(run(md, ".h['tips'] | text"), NOTHING);
}

/// `not .level == 2` was `(not .level) == 2`, which is never true.
#[test]
fn prefix_not_takes_a_comparison() {
    let md = "# A\n## B\n### C\n";
    assert_eq!(run(md, ".h | select(not .level == 2) | .text"), ["A", "C"]);
    assert_eq!(
        run(md, ".h | select(not .level == 2 and .level > 1) | .text"),
        ["C"]
    );
    assert_eq!(run(md, "not false or false"), ["true"]);
}

/// A stage that starts with a reducing function reduces, so these give one
/// answer. They gave one per heading.
#[test]
fn a_stage_led_by_count_reduces() {
    let md = "# A\n## B\n## C\n";
    assert_eq!(run(md, ".h | count > 2"), ["true"]);
    assert_eq!(run(md, ".h | count + 1"), ["4"]);
    assert_eq!(run(md, ".h2 | count == 2"), ["true"]);
    // `null | length` is 0, as in jq.
    assert_eq!(run(md, ".h1[0] | .parent | length"), ["0"]);
}

/// So does a stage where the function is followed by a property or an
/// index, or sits under `not`, a minus or an `if`. Each of these ran once
/// per heading: the first two printed all seven headings and the third
/// `small` seven times.
#[test]
fn a_stage_that_starts_with_a_collection_function_takes_the_whole_stream() {
    assert_eq!(run(GUIDE, ".h | first.text"), ["Title"]);
    assert_eq!(run(GUIDE, ".h | sort_by(.level)[0] | text"), ["Title"]);
    assert_eq!(
        run(GUIDE, r#".h | if count > 3 then "big" else "small" end"#),
        ["big"]
    );
    assert_eq!(run(GUIDE, ".h | not count > 3"), ["false"]);
    assert_eq!(run(GUIDE, ".h | -count"), ["-7"]);
    assert_eq!(run(GUIDE, ".h | last.level + 1"), ["3"]);
    assert_eq!(
        run(GUIDE, ".h | sort_by(.level)[0].text + \"!\""),
        ["Title!"]
    );

    // An ordering function's stream is still a stream through a property
    // chain or a slice.
    let by_level = [
        "Title", "Second", "Install", "Usage", "API", "Sub", "Prereqs",
    ];
    assert_eq!(run(GUIDE, ".h | sort_by(.level).text"), by_level);
    assert_eq!(
        run(GUIDE, ".h | sort_by(.level)[5:] | .text"),
        by_level[5..]
    );
    assert_eq!(run(GUIDE, ".h | sort_by(.level)[5:] | count"), ["2"]);

    // The branches of a collected `if` see the stream as one array.
    assert_eq!(
        run(GUIDE, ".h1 | if count > 1 then .[] else first end | text"),
        ["Title", "Second"]
    );

    // What did not change: parentheses keep a function to each value, and
    // an ordering function under an operator still works on each value.
    assert_eq!(run(GUIDE, ".h | (count)").len(), 7);
    assert_eq!(
        run(GUIDE, r#".h1 | text | limit(3) + "...""#),
        ["Tit...", "Sec..."]
    );
}

// ---------------------------------------------------------------------------
// Operands and conditions that yield several values
// ---------------------------------------------------------------------------

/// An operator took the first value of each operand and dropped the rest
/// without a word: `.h2.text + "!"` printed `Install!` alone, and
/// `select(.children[].text == "Usage")` tested each heading's first child.
#[test]
fn an_operator_gives_one_result_for_each_combination_of_its_operands_values() {
    assert_eq!(
        run(GUIDE, r#".h2.text + "!""#),
        ["Install!", "Usage!", "API!", "Sub!"]
    );
    assert_eq!(
        run(GUIDE, r#".h | select(.children[].text == "Usage") | text"#),
        ["Title"]
    );
    // jq's order: the right operand's values change slowest.
    assert_eq!(run("", "[1, 2][] + [10, 20][]"), ["11", "12", "21", "22"]);
    assert_eq!(run("", "-[1, 2][]"), ["-1", "-2"]);
    assert_eq!(run("", "not [true, false][]"), ["false", "true"]);
    // The results are a stream, so a collection function takes them all.
    assert_eq!(run(GUIDE, r#".h2.text + "!" | count"#), ["4"]);
}

/// `if` read the first value of its condition only.
#[test]
fn each_value_of_a_condition_picks_a_branch() {
    assert_eq!(
        run("", r#"if [true, false][] then "y" else "n" end"#),
        ["y", "n"]
    );
    assert_eq!(
        run(GUIDE, r#"if .h1.text == "Title" then "first" end"#).len(),
        2
    );
}

/// `a // b` is the truthy values of `a`, or failing any, the values of `b`.
#[test]
fn alternative_keeps_every_truthy_value_of_its_left_side() {
    assert_eq!(
        run("", r#"[null, "a", false, "b"][] // "none""#),
        ["a", "b"]
    );
    assert_eq!(run("", r#"[null, false][] // "none""#), ["none"]);
    assert_eq!(run(GUIDE, r#"(.code | .lang) // "none""#), ["rust", "sh"]);
    assert_eq!(run(GUIDE, r#".code | .lang // "none""#), ["rust", "sh"]);
}

/// An operand that yields nothing still counts as `null`, as it did when
/// only first values counted, so a selector that matches nothing does not
/// make the whole expression vanish.
#[test]
fn an_operand_that_yields_nothing_counts_as_null() {
    assert_eq!(run(GUIDE, ".h3[Missing].level + 1"), ["1"]);
    assert_eq!(run(GUIDE, r#".h2[9] // "none""#), ["none"]);
    assert_eq!(run(GUIDE, r#"if .h2[9] then "y" else "n" end"#), ["n"]);
    assert_eq!(run(GUIDE, "not .h2[9]"), ["true"]);
    assert_eq!(run("# No front matter\n", ".fm.draft != true"), ["true"]);
    assert_eq!(
        run(
            "# No front matter\n",
            ".h | select(.fm.draft != true) | text"
        ),
        ["No front matter"]
    );
}

/// `and`, `or` and `//` evaluated both sides whatever the left one was, so
/// `false and (1 / 0)` failed with `Division by zero`.
#[test]
fn and_or_and_alternative_skip_a_right_side_that_cannot_matter() {
    assert_eq!(run("", "false and (1 / 0)"), ["false"]);
    assert_eq!(run("", "true or (1 / 0)"), ["true"]);
    assert_eq!(run("", "1 // (1 / 0)"), ["1"]);
    assert_eq!(
        run(
            GUIDE,
            ".h | select(.level == 3 and .parent.level == 2) | text"
        ),
        ["Prereqs"]
    );
    // The right side still runs when it decides the answer.
    run_err("", "true and (1 / 0)");
    run_err("", "false or (1 / 0)");
    run_err("", "null // (1 / 0)");
    // As in jq, a left value that settles it gives one result.
    assert_eq!(
        run("", "[true, false][] and [true, false][]"),
        ["true", "false", "false"]
    );
    assert_eq!(
        run("", "[true, false][] or [true, false][]"),
        ["true", "true", "false"]
    );
}

// ---------------------------------------------------------------------------
// Conditionals (item 4b)
// ---------------------------------------------------------------------------

/// `not` as a pipe stage was a parse error, since the keyword always
/// expected an operand, so the registered `not` function was unreachable.
#[test]
fn not_works_as_a_pipe_stage_and_as_a_prefix() {
    let md = "# A\n## B\n";
    assert_eq!(run(md, "true | not"), vec!["false"]);
    assert_eq!(run(md, "not true"), vec!["false"]);
    assert_eq!(run(md, ".h | select(.level == 1 | not) | .text"), vec!["B"]);
    assert_eq!(run(md, ".h | select(not (.level == 1)) | .text"), vec!["B"]);
    assert_eq!(run(md, "[false | not, true]"), vec!["true\ntrue"]);
}

/// Mixed types compared by text, so `1 == "1"` was true.
#[test]
fn equality_is_type_strict() {
    let md = "# X\n";
    assert_eq!(run(md, "1 == \"1\""), vec!["false"]);
    assert_eq!(run(md, "null == \"\""), vec!["false"]);
    assert_eq!(run(md, "true == \"true\""), vec!["false"]);
    assert_eq!(run(md, "1 != \"1\""), vec!["true"]);
    assert_eq!(run(md, "[1, 2] == [1, 2]"), vec!["true"]);
    assert_eq!(run(md, "[1] == [\"1\"]"), vec!["false"]);
    assert_eq!(run(md, "{a: 1} == {a: 1}"), vec!["true"]);
    assert_eq!(run(md, ".h1[0] == .h1[0]"), vec!["true"]);
    assert_eq!(run(md, ".h1[0].level == 1"), vec!["true"]);
}

/// Objects were compared as JSON text, in the order their keys were
/// written, so `{a: 1, b: 2} == {b: 2, a: 1}` was false and `unique` kept
/// both.
#[test]
fn objects_are_equal_whatever_order_their_keys_were_written_in() {
    assert_eq!(run("", "{a: 1, b: 2} == {b: 2, a: 1}"), ["true"]);
    assert_eq!(run("", "{a: 1, b: 2} != {b: 2, a: 1}"), ["false"]);
    assert_eq!(run("", "{a: 1, b: 2} == {a: 1, b: 3}"), ["false"]);
    assert_eq!(run("", "{a: 1} == {a: 1, b: null}"), ["false"]);
    assert_eq!(run("", "{a: 1, b: null} == {a: 1}"), ["false"]);
    // At any depth.
    assert_eq!(
        run(
            "",
            "{x: {a: 1, b: [1, {c: 2, d: 3}]}} == {x: {b: [1, {d: 3, c: 2}], a: 1}}"
        ),
        ["true"]
    );
    assert_eq!(run("", "[{a: 1, b: 2}] == [{b: 2, a: 1}]"), ["true"]);
    // Front matter is an object like any other.
    assert_eq!(
        run(
            GUIDE,
            r#".fm == {title: "Demo", draft: false, tags: ["rust", "cli"]}"#
        ),
        ["true"]
    );
    // `unique` and array subtraction agree with `==`.
    assert_eq!(
        json("", "[{a: 1, b: 2}, {b: 2, a: 1}, {a: 1}] | unique"),
        [r#"[{"a":1,"b":2},{"a":1}]"#]
    );
    assert_eq!(run("", "[{a: 1, b: 2}] - [{b: 2, a: 1}] | count"), ["0"]);
    // Printing keeps the order the keys were written in.
    assert_eq!(json("", "{b: 2, a: 1}"), [r#"{"b":2,"a":1}"#]);
    assert_eq!(run("", "{b: 2, a: 1} | text"), [r#"{"b":2,"a":1}"#]);
}

/// An `if` with no `else` returned null when the condition failed. jq
/// returns the input unchanged.
#[test]
fn if_without_else_passes_the_input_through() {
    let md = "# A\n## B\n";
    assert_eq!(
        run(md, ".h | .text | if . == \"A\" then \"first\" end"),
        vec!["first", "B"]
    );
    assert_eq!(run(md, "5 | if false then 1 end"), vec!["5"]);
    assert_eq!(
        run(md, "5 | if false then 1 elif false then 2 end"),
        vec!["5"]
    );
}

#[test]
fn elif_chain_single_end() {
    assert_eq!(
        run("# X\n", "if false then 1 elif true then 2 else 3 end"),
        vec!["2".to_string()]
    );
}

/// An `elif` chain is walked in a loop. Each value of each condition still
/// goes its own way, in the order the conditions gave them.
#[test]
fn an_elif_chain_follows_every_value_of_every_condition() {
    let q = r#"if [false, true][] then "a" elif [true, false][] then "b" else "c" end"#;
    assert_eq!(run("", q), ["b", "c", "a"]);
    assert_eq!(
        run(
            GUIDE,
            r#".h | if .level == 1 then "top" elif .level == 2 then "mid" else "deep" end"#
        ),
        ["top", "mid", "deep", "mid", "mid", "top", "mid"]
    );
    // With no `else` at the end of the chain the input passes through.
    assert_eq!(
        run("", r#"3 | if . == 1 then "one" elif . == 2 then "two" end"#),
        ["3"]
    );
}

// ---------------------------------------------------------------------------
// Hierarchy vs comparison disambiguation (item 4d)
// ---------------------------------------------------------------------------

#[test]
fn gt_between_non_selectors_is_comparison() {
    // select(2 > .level) keeps only headings with level < 2.
    let md = "# A\n## B\n";
    assert_eq!(run(md, ".h | select(2 > .level) | .text"), vec!["A"]);
}

/// A `>` before a `.` was left for the hierarchy rule whatever stood on its
/// left, and that rule binds loosest of all. `3 > .level and .level > 1`
/// read as `3 > (.level and .level > 1)`, which is true of every heading,
/// and the other two orders matched nothing.
#[test]
fn greater_than_before_a_property_binds_tighter_than_and_or_and_not() {
    let h2s = ["Install", "Usage", "API", "Sub"];
    assert_eq!(
        run(GUIDE, ".h | select(3 > .level and .level > 1) | text"),
        h2s
    );
    assert_eq!(
        run(GUIDE, ".h | select(.level > 1 and 3 > .level) | text"),
        h2s
    );
    assert_eq!(
        run(GUIDE, ".h | select(not 2 > .level) | text"),
        ["Install", "Prereqs", "Usage", "API", "Sub"]
    );
    assert_eq!(run(GUIDE, ".h1 | 1 == 2 or 2 > .level"), ["true", "true"]);

    // Between two selectors it is still the hierarchy.
    assert_eq!(run(GUIDE, ".h1 > .h2 | text"), h2s);
    assert_eq!(run(GUIDE, ".h2[Install] > .code | lang"), ["rust"]);
    assert_eq!(run(GUIDE, ".h1[Title] > .code | lang"), NOTHING);
}

/// On an object whose keys are named like selectors, each name reads its
/// key, so the `>` between them compares. It was evaluated as a hierarchy
/// of two numbers and gave nothing.
#[test]
fn greater_than_between_two_keys_named_like_selectors_compares() {
    assert_eq!(run(GUIDE, "{code: 3, link: 2} | .code > .link"), ["true"]);
    assert_eq!(run(GUIDE, "{code: 1, link: 2} | .code > .link"), ["false"]);
    assert_eq!(
        run(GUIDE, "{code: 3, link: 2} | select(.code > .link) | .code"),
        ["3"]
    );
}

/// `.children` and `.parent` were documented and reported "Property not
/// found".
#[test]
fn heading_children_and_parent() {
    let md = "# A\n## B\n### C\n## D\n#### E\n# F\n";
    assert_eq!(run(md, ".h1[0].children[] | .text"), vec!["B", "D"]);
    assert_eq!(run(md, ".h2[D].children[] | .text"), vec!["E"]);
    assert_eq!(run(md, ".h3[0].children | count"), vec!["0"]);
    assert_eq!(run(md, ".h3.parent.text"), vec!["B"]);
    assert_eq!(run(md, ".h4.parent.text"), vec!["D"]);
    assert_eq!(run(md, ".h1[1].parent"), vec![""]);
    assert_eq!(
        run(
            md,
            "[.h1[0].children[] | {t: .text, n: (.children | count)}] | .[] | .n"
        ),
        vec!["1", "1"]
    );
}

#[test]
fn hierarchy_direct_child_headings() {
    let md = "# A\n## B\n### C\n## D\n";
    assert_eq!(run(md, ".h1 > .h2 | .text"), vec!["B", "D"]);
}

// ---------------------------------------------------------------------------
// Higher-order forms (item 6a)
// ---------------------------------------------------------------------------

#[test]
fn any_evaluates_per_element() {
    assert_eq!(run("# X\n", "[1,2,3] | any(. > 10)"), vec!["false"]);
    assert_eq!(run("# X\n", "[1,2,3] | any(. > 2)"), vec!["true"]);
}

#[test]
fn all_evaluates_per_element() {
    assert_eq!(run("# X\n", "[1,2,3] | all(. > 0)"), vec!["true"]);
    assert_eq!(run("# X\n", "[1,2,3] | all(. > 1)"), vec!["false"]);
}

#[test]
fn sort_by_level() {
    // Input order A(1) C(3) B(2) → sorted by level A B C.
    let md = "# A\n### C\n## B\n";
    let doc = parse_markdown(md);
    let out = query::execute(&doc, "[.h] | sort_by(.level)").unwrap();
    assert_eq!(out.len(), 1);
    if let Value::Array(items) = &out[0] {
        let levels: Vec<String> = items
            .iter()
            .filter_map(|v| v.get_property("level").map(|l| l.to_text()))
            .collect();
        assert_eq!(levels, vec!["1", "2", "3"]);
    } else {
        panic!("expected array, got {:?}", out[0]);
    }
}

#[test]
fn group_by_level() {
    let md = "# A\n# B\n## C\n";
    let doc = parse_markdown(md);
    let out = query::execute(&doc, "[.h] | group_by(.level)").unwrap();
    assert_eq!(out.len(), 1);
    if let Value::Object(o) = &out[0] {
        // Two groups: level 1 (A, B) and level 2 (C).
        assert_eq!(o.len(), 2);
        if let Some(Value::Array(g1)) = o.get("1") {
            assert_eq!(g1.len(), 2);
        } else {
            panic!("missing level-1 group");
        }
        if let Some(Value::Array(g2)) = o.get("2") {
            assert_eq!(g2.len(), 1);
        } else {
            panic!("missing level-2 group");
        }
    } else {
        panic!("expected object, got {:?}", out[0]);
    }
}

/// `sort` compared text, so numbers sorted as strings, and `unique` merged
/// distinct values that printed alike.
#[test]
fn sort_and_unique_compare_values_by_type() {
    let md = "# Same\n## Same\n";
    assert_eq!(run(md, "[10, 9, 1] | sort | .[]"), vec!["1", "9", "10"]);
    assert_eq!(
        run(md, "[\"b\", 2, null, \"a\", 1, true] | sort | .[]"),
        vec!["", "true", "1", "2", "a", "b"]
    );
    assert_eq!(run(md, ".h | .level | sort"), vec!["1", "2"]);
    assert_eq!(run(md, "[.h] | unique | count"), vec!["2"]);
    assert_eq!(run(md, "[1, \"1\", 1] | unique | count"), vec!["2"]);
    assert_eq!(run(md, ".h | text | unique"), vec!["Same"]);
}

/// A string key names a property, as the `--query-help` example
/// `group_by("level")` assumes. It was evaluated as an expression, the same
/// string for every element, so everything landed in one group and
/// `sort_by` left the order unchanged.
#[test]
fn string_keys_name_a_property() {
    let md = "# A\n### C\n## B\n# D\n";
    assert_eq!(
        run(md, "[.h] | group_by(\"level\") | keys"),
        vec!["1\n3\n2"]
    );
    assert_eq!(
        run(md, ".h | sort_by(\"level\") | .text"),
        vec!["A", "D", "B", "C"]
    );
    assert_eq!(
        run(md, ".h | sort_by(\"text\") | .text"),
        vec!["A", "B", "C", "D"]
    );
}

/// An element inside an object went through serde's derive, which printed
/// the byte offset and the whole section body and no `type`, while
/// `--query-output json` printed the tagged form. Both use one serializer.
#[test]
fn an_element_serializes_the_same_everywhere() {
    let md = "# Title\n\nbody\n";
    let doc = parse_markdown(md);
    let expected = r#"{"type":"heading","level":1,"text":"Title","line":1}"#;

    assert_eq!(
        run(md, "{a: .h1[0]} | text"),
        vec![format!(r#"{{"a":{expected}}}"#)]
    );
    let heading = query::execute(&doc, ".h1[0]").unwrap();
    assert_eq!(
        query::format_output(&heading, query::OutputFormat::JsonLines),
        expected
    );
    assert_eq!(serde_json::to_string(&heading[0]).unwrap(), expected);
}

// ---------------------------------------------------------------------------
// String repeat overflow / regex (items 5c, 6c)
// ---------------------------------------------------------------------------

#[test]
fn string_repeat_overflow_errors_not_aborts() {
    run_err("# X\n", "\"x\" * 1e300");
}

/// The part of `q` that the error from running it underlines.
fn underlined(md: &str, q: &str) -> String {
    let doc = parse_markdown(md);
    let error = query::execute(&doc, q).unwrap_err().to_string();
    // The last such line: a regex error brings a caret line of its own.
    let is_carets = |l: &&str| l.trim_start().starts_with('^');
    let Some(carets) = error.lines().rev().find(is_carets) else {
        panic!("no caret line in: {error}");
    };
    // The query line is printed after a four-column gutter, `1 | `.
    let start = carets.find('^').unwrap() - 4;
    let len = carets.matches('^').count();
    q[start..start + len].to_string()
}

/// An error found while running a query printed as a single line. It had
/// the span of what failed but not the query's text, so there was nothing
/// to show it against, and an operator's error had no span at all.
#[test]
fn a_runtime_error_points_at_the_expression_that_failed() {
    assert_eq!(underlined(GUIDE, ".h | .nme"), ".nme");
    assert_eq!(underlined(GUIDE, ".h2.nme"), ".nme");
    assert_eq!(underlined(GUIDE, ".h | bogus"), "bogus");
    assert_eq!(underlined(GUIDE, ".h | count(1)"), "count(1)");
    assert_eq!(underlined(GUIDE, "1 + (2 / 0)"), "2 / 0");
    assert_eq!(underlined(GUIDE, "1 + 2 % 0 + 3"), "2 % 0");
    assert_eq!(
        underlined(GUIDE, r#".h1 | .level + "a""#),
        r#".level + "a""#
    );
    assert_eq!(underlined(GUIDE, ".h1 | -.text"), "-.text");
    assert_eq!(underlined(GUIDE, r#""x" * 1e300"#), r#""x" * 1e300"#);
    // A function's own error is placed at the call.
    assert_eq!(
        underlined(GUIDE, r#".h | select(matches("("))"#),
        r#"matches("(")"#
    );
    // `.` has no span of its own, and used to drag the span of whatever
    // held it back to the first character of the query.
    assert_eq!(underlined(GUIDE, ".h1 | .text | . + 1"), ". + 1");
    assert_eq!(underlined(GUIDE, ".h1 | .text | 1 + ."), "1 + .");
    assert_eq!(underlined(GUIDE, ".h1 | .text | -."), "-.");
    // A value nested too deeply is reported where it was built.
    let stages = " | [.]".repeat(257);
    assert_eq!(underlined("", &format!("1{stages}")), "[.]");

    // The whole message, as the command prints it.
    let doc = parse_markdown(GUIDE);
    let error = query::execute(&doc, ".h | .nme").unwrap_err().to_string();
    assert_eq!(
        error,
        "error: Property 'nme' not found on heading\n  --> query\n  |\n\
         1 | .h | .nme\n         ^^^^  no such property"
    );
}

/// The expected count printed as a Rust range: "expects 0..=0 arguments".
#[test]
fn arity_errors_say_the_count_in_words() {
    let message = |q: &str| {
        let doc = parse_markdown("# X\n");
        query::execute(&doc, q).unwrap_err().to_string()
    };
    assert!(
        message("count(1)").contains("Function 'count' takes no arguments, got 1"),
        "{}",
        message("count(1)")
    );
    assert!(message("split").contains("takes 1 argument, got 0"));
    assert!(message("replace(\"a\")").contains("takes 2 arguments, got 1"));
}

#[test]
fn matches_invalid_regex_errors() {
    run_err("# X\nx\n", ".h1.text | matches(\"[\")");
}

/// `matches` compiled its regex again for every value. With a class such
/// as `\w` in the pattern that made this query take minutes in a debug
/// build. The pattern can still differ from one value to the next.
#[test]
fn matches_compiles_a_pattern_once_for_all_the_values_it_tests() {
    let md: String = (0..5_000).map(|i| format!("## Section {i}\n\n")).collect();
    assert_eq!(
        run(&md, r#".h | select(matches("^\\w+ \\d+$")) | count"#),
        ["5000"]
    );
    assert_eq!(
        run(&md, r#".h | select(matches("^Section 4\\d\\d$")) | count"#),
        ["100"]
    );
    assert_eq!(
        run(
            "# a\n## b\n### a\n",
            r#".h | select(matches("^" + .text + "$")) | count"#
        ),
        ["3"]
    );
}

// ---------------------------------------------------------------------------
// Codepoint length (item 6b)
// ---------------------------------------------------------------------------

#[test]
fn count_counts_codepoints_not_bytes() {
    // "ccé" is 3 codepoints but 4 bytes.
    let md = "# A\n\nccé\n";
    assert_eq!(run(md, ".h1[0].content | count"), vec!["3".to_string()]);
}

// ---------------------------------------------------------------------------
// Collection functions see a piped stream whole
// ---------------------------------------------------------------------------

/// Each of these ran once per piped value: `.h | count` printed `1` per
/// heading and `.h | sort_by(.level)` sorted one heading at a time.
#[test]
fn collection_functions_collect_a_piped_stream() {
    let md = "# A\n### C\n## B\n## B\n";
    assert_eq!(run(md, ".h | count"), vec!["4"]);
    assert_eq!(run(md, ".h | length"), vec!["4"]);
    assert_eq!(run(md, ".h | text | first"), vec!["A"]);
    assert_eq!(run(md, ".h | text | last"), vec!["B"]);
    assert_eq!(run(md, ".h | nth(1) | text"), vec!["C"]);
    assert_eq!(run(md, ".h | text | join(\", \")"), vec!["A, C, B, B"]);
    assert_eq!(run(md, ".h | all(.level <= 3)"), vec!["true"]);
    assert_eq!(run(md, ".h | any(.level == 3)"), vec!["true"]);
    assert_eq!(run(md, ".h | .level | min"), vec!["1"]);
    assert_eq!(run(md, ".h | .level | max"), vec!["3"]);
    assert_eq!(run(md, ".h | .level | add"), vec!["8"]);
    assert_eq!(run(md, ".h | group_by(.level) | keys"), vec!["1\n3\n2"]);

    // Ordering functions hand the stream back as a stream.
    assert_eq!(
        run(md, ".h | sort_by(.level) | .text"),
        vec!["A", "B", "B", "C"]
    );
    assert_eq!(run(md, ".h | text | unique"), vec!["A", "C", "B"]);
    assert_eq!(run(md, ".h | text | reverse"), vec!["B", "B", "C", "A"]);
    assert_eq!(run(md, ".h | limit(2) | .text"), vec!["A", "C"]);
    assert_eq!(run(md, ".h | skip(3) | .text"), vec!["B"]);

    // `levels` counts what it is given.
    assert_eq!(run(md, ".h2 | levels | keys"), vec!["h2"]);
    assert_eq!(run(md, ".h2 | levels | .h2"), vec!["2"]);
    assert_eq!(run(md, "levels | keys"), vec!["h1\nh2\nh3"]);
}

/// A stream of one is still a stream, so the result does not depend on how
/// many matches a document happens to have.
#[test]
fn a_one_value_stream_is_still_collected() {
    let md = "# Only\n";
    assert_eq!(run(md, ".h | count"), vec!["1"]);
    assert_eq!(run(md, ".h | text | first"), vec!["Only"]);
    // An empty stream is collected too, and a single value is not.
    assert_eq!(run(md, ".h2 | count"), vec!["0"]);
    assert_eq!(run(md, ".h1[0].text | count"), vec!["4"]);
    assert_eq!(run(md, "[.h] | count"), vec!["1"]);
}

// ---------------------------------------------------------------------------
// Forms the engine evaluates itself: select, any, all, sort_by, group_by
// ---------------------------------------------------------------------------

/// A condition that yields several values holds when any of them is truthy.
/// `select` was handed two or more values as an array, which is truthy
/// whatever it holds, so the first query kept `Title` and `Install`, the
/// two headings with two code blocks under them, though neither is Python.
#[test]
fn select_keeps_its_input_when_any_value_of_the_condition_is_truthy() {
    assert_eq!(
        run(GUIDE, r#".h | select(.code | .lang == "python") | text"#),
        NOTHING
    );
    assert_eq!(
        run(GUIDE, r#".h | select(.code | .lang == "sh") | text"#),
        ["Title", "Install", "Prereqs"]
    );
    // Once, however many values are truthy.
    assert_eq!(
        run(GUIDE, ".h1 | select(.code | .lang != null) | text"),
        ["Title"]
    );
    // The aliases are the same function.
    assert_eq!(
        run(GUIDE, r#".h | where(.code | .lang == "python") | text"#),
        NOTHING
    );
    assert_eq!(
        run(GUIDE, r#".h | filter(.code | .lang == "sh") | count"#),
        ["3"]
    );
    // `any` and `all` read a condition the same way. They looked at its
    // first value only.
    assert_eq!(run(GUIDE, r#".h1 | any(.code | .lang == "sh")"#), ["true"]);
    assert_eq!(run(GUIDE, r#".h1 | all(.code | .lang == "sh")"#), ["false"]);
}

/// `any`, `all`, `sort_by` and `group_by` were matched by name before the
/// registry was asked, so a function registered over one was never called,
/// and the alias `group` reached the registry's placeholder and failed with
/// `Property 'level' not found on array`.
#[test]
fn a_registered_function_replaces_a_built_in_form() {
    let doc = parse_markdown("# A\n## B\n## C\n");
    let mut registry = Registry::with_builtins();
    registry.register_function(
        "any",
        Function::new(|_, _| Ok(vec![Value::String("mine".into())]), 1..=1),
    );
    let query = query::parse("any(true), (.h | all(.level > 0))").unwrap();
    let out = query::engine_with_registry(&doc, registry)
        .execute(&query)
        .unwrap();
    let texts: Vec<String> = out.iter().map(Value::to_text).collect();
    assert_eq!(texts, ["mine", "true"]);

    assert_eq!(
        run("# A\n## B\n## C\n", ".h | group(.level) | keys"),
        ["1\n2"]
    );
    assert_eq!(
        run("# A\n## B\n## C\n", ".h | group_by(.level) | keys"),
        ["1\n2"]
    );
}

/// A collecting function inside a nested pipe sees that pipe's stream.
#[test]
fn nested_pipes_collect_their_own_stream() {
    let md = "# A\n\n```rs\nx\n```\n\n# B\n";
    assert_eq!(run(md, ".h | select(.code | count > 0) | .text"), vec!["A"]);
    assert_eq!(run(md, "{n: (.h | count)} | .n"), vec!["2"]);
}

// ---------------------------------------------------------------------------
// New element kinds (item 5e)
// ---------------------------------------------------------------------------

#[test]
fn paragraphs_are_extracted() {
    let md = "# A\n\nfirst para\n\nsecond para\n";
    let out = run(md, ".para");
    assert!(out.iter().any(|p| p.contains("first para")));
    assert!(out.iter().any(|p| p.contains("second para")));
}

#[test]
fn blockquotes_are_extracted() {
    let md = "# A\n\n> quoted text\n";
    let out = run(md, ".blockquote.text");
    assert_eq!(out.len(), 1);
    assert!(out[0].contains("quoted text"));
}

#[test]
fn frontmatter_is_parsed() {
    let md = "---\ntitle: Hi\nn: 3\n---\n# A\n";
    assert_eq!(run(md, ".frontmatter.title"), vec!["Hi".to_string()]);
}

// ---------------------------------------------------------------------------
// Heading-scoped code blocks (item 5d)
// ---------------------------------------------------------------------------

#[test]
fn descendant_code_blocks_are_scoped_to_heading() {
    let md = "\
# First
```rust
let a = 1;
```

# Second
```python
b = 2
```
";
    // `.h[First] >> .code` must return only the rust block, not the python one.
    let doc = parse_markdown(md);
    let out = query::execute(&doc, ".h[First] >> .code").unwrap();
    assert_eq!(out.len(), 1, "expected exactly one scoped code block");
    assert!(out[0].to_text().contains("let a = 1"));
}

// ---------------------------------------------------------------------------
// Recursion guard (item 4c)
// ---------------------------------------------------------------------------

#[test]
fn deeply_nested_parens_error_not_overflow() {
    // Run on an 8 MiB stack to mirror the real CLI main thread (libtest workers
    // default to a smaller stack).
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            let depth = 50_000;
            let mut q = String::with_capacity(depth * 2 + 1);
            q.push_str(&"(".repeat(depth));
            q.push('.');
            q.push_str(&")".repeat(depth));
            run_err("# X\n", &q);
        })
        .unwrap()
        .join()
        .unwrap();
}

/// A chain written flat is not nesting. Every operator used to count as a
/// level, so a sum of 300 terms failed with "Expression nesting too deep".
/// These run on the test thread's own stack, a quarter of the main
/// thread's.
#[test]
fn a_flat_chain_of_a_few_thousand_terms_is_evaluated() {
    assert_eq!(run("", &vec!["1"; 4000].join(" + ")), ["4000"]);
    assert_eq!(run("", &vec!["true"; 4000].join(" and ")), ["true"]);
    assert_eq!(run("", &vec!["false"; 4000].join(" or ")), ["false"]);
    assert_eq!(run("", &vec!["null"; 4000].join(" // ")), [""]);
    assert_eq!(
        run("", &format!("true{}", " == true".repeat(4000))),
        ["true"]
    );
    let elifs = format!(
        "if false then 0 {} else 1 end",
        "elif false then 0 ".repeat(4000)
    );
    assert_eq!(run("", &elifs), ["1"]);
    // A stage that long still finds the collection function it starts with.
    assert_eq!(
        run(GUIDE, &format!(".h | count{}", " + 1".repeat(4000))),
        ["4007"]
    );
    // Pipes and commas were never nesting, however many there are.
    assert_eq!(
        run("", &format!("1{}", " | . + 1".repeat(20_000))),
        ["20001"]
    );
    assert_eq!(run("", &vec!["1"; 20_000].join(", ")).len(), 20_000);
}

/// A chain too long to be a tree that can be dropped safely is refused when
/// it is parsed. 100,000 `+` terms, 60,000 `elif` branches and the rest
/// each overflowed the stack and aborted the process.
#[test]
fn a_chain_past_the_limit_is_an_error_not_an_abort() {
    for query in [
        vec!["1"; 100_000].join("+"),
        vec!["true"; 100_000].join(" and "),
        format!("1{}", " // 1".repeat(50_000)),
        format!(
            "if false then 0 {} else 1 end",
            "elif false then 0 ".repeat(60_000)
        ),
        format!("[1]{}", "[0:]".repeat(50_000)),
        format!(".h1{}", " > .h2".repeat(50_000)),
        format!(".h1{}", " >> .h2".repeat(50_000)),
        // A syntax error after a long chain drops what was parsed so far.
        format!("{} +", vec!["1"; 100_000].join("+")),
    ] {
        let doc = parse_markdown("# X\n");
        let err = query::execute(&doc, &query).unwrap_err().to_string();
        assert!(
            err.contains("Expression nesting too deep"),
            "{}...: {err}",
            &query[..40]
        );
    }
}

/// A value can nest a level deeper at every stage of a pipeline, with no
/// nesting in the query: `1 | [.] | [.] ...` over 50,000 stages built a
/// value 50,000 arrays deep, and cloning it overflowed the stack.
#[test]
fn a_value_nested_too_deeply_is_an_error_not_an_abort() {
    for stage in [" | [.]", " | {a: .}", " | group_by(1)", " | [[.]]"] {
        let doc = parse_markdown("# X\n");
        let err = query::execute(&doc, &format!("1{}", stage.repeat(50_000)))
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("nested more than 256 levels deep"),
            "{stage}: {err}"
        );
    }
    // Up to the limit a value is fine.
    assert_eq!(
        run("", &format!("1{} | count", " | [.]".repeat(256))),
        ["1"]
    );
    // And a stage that does not nest can repeat as often as it likes.
    assert_eq!(
        run(
            "",
            &format!("[1]{} | count", " | sort_by(.)".repeat(20_000))
        ),
        ["1"]
    );
}

/// The two limits together, on a stack the size of the main thread's: a
/// chain past the limit at the bottom of 250 levels of parentheses is
/// refused, and what was parsed is dropped, with the parser 250 levels deep.
#[test]
fn a_long_chain_inside_deep_nesting_is_an_error_not_an_abort() {
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(|| {
            let open = "(".repeat(250);
            let close = ")".repeat(250);
            for chain in [
                vec!["1"; 5000].join("+"),
                format!("[1]{}", "[0:]".repeat(5000)),
                format!(
                    "if false then 0 {} else 1 end",
                    "elif false then 0 ".repeat(5000)
                ),
            ] {
                run_err("# X\n", &format!("{open}{chain}{close}"));
            }
            // A chain as the first operand of the chain around it, over
            // and over, is one tall tree.
            let mut nested = String::from("1");
            for _ in 0..200 {
                nested = format!("({nested}{})", " + 1".repeat(1000));
            }
            run_err("# X\n", &nested);
            // Within the limits it is evaluated.
            let sum = vec!["1"; 3000].join("+");
            assert_eq!(
                run(
                    "# X\n",
                    &format!("{}{sum}{}", "(".repeat(200), ")".repeat(200))
                ),
                ["3000"]
            );
        })
        .unwrap()
        .join()
        .unwrap();
}

// ---------------------------------------------------------------------------
// Constructs the guide used to list as not implemented
// ---------------------------------------------------------------------------

/// `{level, text}` failed with `Expected ':', found ','`. A key on its own
/// is short for the value of that name, as in jq.
#[test]
fn a_key_on_its_own_in_an_object_takes_the_value_of_that_name() {
    assert_eq!(
        json(GUIDE, ".h1 | {level, text}"),
        [
            r#"{"level":1,"text":"Title"}"#,
            r#"{"level":1,"text":"Second"}"#
        ]
    );
    // Mixed with written-out pairs, and a single key.
    assert_eq!(
        json(GUIDE, ".h3 | {text, up: .parent.text, level}"),
        [r#"{"text":"Prereqs","up":"Install","level":3}"#]
    );
    assert_eq!(json(GUIDE, ".link | {url}").len(), 2);
    assert_eq!(json(GUIDE, r#".fm | {"title"}"#), [r#"{"title":"Demo"}"#]);
    // It means what `.name` means, so a selector's name selects.
    assert_eq!(
        json(GUIDE, ".h2[Install] | {text, code}"),
        json(GUIDE, ".h2[Install] | {text: .text, code: .code}")
    );
    assert_eq!(
        run(GUIDE, ".h2[Install] | {text, code} | .code[] | lang"),
        ["rust", "sh"]
    );
    assert_eq!(
        json(GUIDE, ".h2[Usage] | {text, table} | .table | type"),
        [r#""table""#]
    );
    // A property the input does not have is the error it always was.
    run_err(GUIDE, ".h1 | {level, nme}");
    // And a key still needs a `:` before a value.
    run_err(GUIDE, ".h1 | {level .level}");
}

/// `(.h1, .h2) | text` failed with `Expected ')', found ','`. A comma in
/// parentheses yields what each side does, in turn, as in jq.
#[test]
fn a_comma_inside_parentheses_yields_each_side_in_turn() {
    assert_eq!(
        run(GUIDE, "(.h1, .h3) | text"),
        ["Title", "Second", "Prereqs"]
    );
    assert_eq!(run(GUIDE, "(.h3, .h1) | text | count"), ["3"]);
    assert_eq!(run("", "(1, 2, 3) | . * 2"), ["2", "4", "6"]);
    assert_eq!(run("", "(1, 2) + (10, 20)"), ["11", "12", "21", "22"]);
    assert_eq!(run("", "[(1, 2), 3] | count"), ["3"]);
    // A side that yields an array yields it as one value.
    assert_eq!(json("", "([1, 2], [3])"), ["[1,2]", "[3]"]);
    // A side that yields nothing adds nothing.
    assert_eq!(run(GUIDE, "(.h5, .h3) | text"), ["Prereqs"]);
    assert_eq!(run(GUIDE, "(.h5, .h6) | text"), NOTHING);
    // Each side is a whole pipeline.
    assert_eq!(
        run(GUIDE, "(.h3 | text, .code | lang)"),
        ["Prereqs", "rust", "sh"]
    );
    assert_eq!(
        run(GUIDE, r#".h3 | select((.text, .level) == 3) | text"#),
        ["Prereqs"]
    );
    // Selectors listed this way are still selectors to `>` and `>>`.
    assert_eq!(
        run(GUIDE, "(.h2[Install], .h2[Usage]) > .h3 | text"),
        ["Prereqs"]
    );
    assert_eq!(run(GUIDE, "(.h1, .h3) > .code | lang"), ["sh"]);
    assert_eq!(run(GUIDE, "(.h1[Second], .h3) >> .code | lang"), ["sh"]);
    // Parentheses around one expression are grouping, as before.
    assert_eq!(run("", "(1 + 2) * 3"), ["9"]);
}

/// `parent`, `children`, `siblings`, `next`, `prev` and `descendants` were
/// each `Unknown function`. They walk the outline from a heading and yield
/// headings as a stream.
#[test]
fn outline_functions_walk_from_a_heading() {
    assert_eq!(run(GUIDE, ".h3 | parent | text"), ["Install"]);
    assert_eq!(
        run(GUIDE, ".h2 | parent | text | unique"),
        ["Title", "Second"]
    );
    assert_eq!(
        run(GUIDE, ".h1[0] | children | text"),
        ["Install", "Usage", "API"]
    );
    assert_eq!(
        run(GUIDE, ".h1[0] | descendants | text"),
        ["Install", "Prereqs", "Usage", "API"]
    );
    assert_eq!(
        run(GUIDE, ".h2[Usage] | siblings | text"),
        ["Install", "API"]
    );
    assert_eq!(run(GUIDE, ".h2[Install] | next | text"), ["Usage"]);
    assert_eq!(run(GUIDE, ".h2[Usage] | prev | text"), ["Install"]);

    // Where there is nothing to yield they yield nothing, not null.
    assert_eq!(run(GUIDE, ".h1 | parent"), NOTHING);
    assert_eq!(run(GUIDE, ".h3 | children"), NOTHING);
    assert_eq!(run(GUIDE, ".h3 | siblings"), NOTHING);
    assert_eq!(run(GUIDE, ".h2[API] | next"), NOTHING);
    assert_eq!(run(GUIDE, ".h2[Install] | prev"), NOTHING);

    // A heading with no parent is a child of the document, so top-level
    // headings are each other's siblings.
    assert_eq!(run(GUIDE, ".h1[0] | siblings | text"), ["Second"]);
    assert_eq!(run(GUIDE, ".h1[0] | next | text"), ["Second"]);
    assert_eq!(run(GUIDE, "children | text"), ["Title", "Second"]);
    assert_eq!(run(GUIDE, ". | descendants | count"), ["7"]);

    // They yield a stream, whatever the input was, so a collection
    // function after one takes all of it.
    assert_eq!(run(GUIDE, ".h1[0] | children | count"), ["3"]);
    assert_eq!(run(GUIDE, ".h | children | count"), ["5"]);
    assert_eq!(run(GUIDE, ".h1[0] | children | first | text"), ["Install"]);
    assert_eq!(
        json(GUIDE, ".h1 | {text, sections: [children | text]}"),
        [
            r#"{"text":"Title","sections":["Install","Usage","API"]}"#,
            r#"{"text":"Second","sections":["Sub"]}"#
        ]
    );
    assert_eq!(
        run(GUIDE, ".h | select(children | count > 1) | text"),
        ["Title"]
    );

    // A child is a heading with nothing shallower between it and its
    // parent, whatever its level, as `.children` and `>` have it.
    let skipped = "# A\n### C\n## B\n#### D\n";
    assert_eq!(run(skipped, ".h1 | children | text"), ["C", "B"]);
    assert_eq!(run(skipped, ".h3 | siblings | text"), ["B"]);
    assert_eq!(run(skipped, ".h3 | next | text"), ["B"]);
    assert_eq!(run(skipped, ".h4 | parent | text"), ["B"]);

    // The properties are what they were: an array, and a heading or null.
    assert_eq!(run(GUIDE, ".h1[0] | .children | count"), ["3"]);
    assert_eq!(json(GUIDE, ".h1[0] | .parent"), ["null"]);
}

/// The outline functions are for headings. Anything else is told so, and
/// they take no arguments.
#[test]
fn outline_functions_refuse_what_is_not_a_heading() {
    let message = |q: &str| {
        let doc = parse_markdown(GUIDE);
        query::execute(&doc, q).unwrap_err().to_string()
    };
    assert!(
        message(".code | parent").starts_with("error: Type error: expected heading, found code"),
        "{}",
        message(".code | parent")
    );
    assert!(message("parent").contains("expected heading, found document"));
    assert!(message(".fm | next").contains("expected heading, found frontmatter"));
    assert!(message(".h | children(1)").contains("Function 'children' takes no arguments, got 1"));
    // A typo is still an unknown function, with the real one suggested.
    assert!(message(".h | childern").contains("did you mean 'children'"));
}

/// `.img | alt` was `Unknown function 'alt'`: of an element's properties
/// only a few had a function of the same name. A bare name that is no
/// function now reads the input's property of that name.
#[test]
fn a_bare_name_reads_a_property_the_input_has() {
    assert_eq!(run(GUIDE, ".img | alt"), ["pic"]);
    assert_eq!(run(GUIDE, ".h1 | level"), ["1", "1"]);
    assert_eq!(run(GUIDE, ".h3 | slug"), ["prereqs"]);
    assert_eq!(run(GUIDE, ".code | start_line"), ["12", "23"]);
    assert_eq!(run(GUIDE, ".table | cols"), ["2"]);
    assert_eq!(run(GUIDE, ".table[0] | headers | count"), ["2"]);
    assert_eq!(run(GUIDE, ".fm | title"), ["Demo"]);
    assert_eq!(run(GUIDE, "{a: 1} | a"), ["1"]);
    assert_eq!(run(GUIDE, "heading_count"), ["7"]);
    // In an expression like any other function.
    assert_eq!(run(GUIDE, ".h | select(level == 3) | text"), ["Prereqs"]);

    // Only a property the input has. Anything else is the error it was.
    let message = |q: &str| {
        let doc = parse_markdown(GUIDE);
        query::execute(&doc, q).unwrap_err().to_string()
    };
    assert!(message(".img | atl").contains("Unknown function 'atl'"));
    assert!(message(".h | alt").contains("Unknown function 'alt'"));
    assert!(message(".fm | missing").contains("Unknown function 'missing'"));
    assert!(message(".img | alt(1)").contains("Unknown function 'alt'"));
    assert!(message(".h | coutn").contains("did you mean 'count'"));

    // A function of that name comes first, as it always did.
    assert_eq!(run(GUIDE, ".link[external] | url"), ["https://example.com"]);
    assert_eq!(run(GUIDE, ".link[external] | type"), ["link"]);
    assert_eq!(run(GUIDE, ".link[external] | .type"), ["external"]);
}

/// A regex in a filter's brackets was read as literal text, which matched
/// nothing, or failed to parse.
#[test]
fn a_regex_filter_selects_by_pattern() {
    let md = "# Guide\n\n## Chapter 1\n\n```js\na\n```\n\n## Chapter 12\n\n```ts\nb\n```\n\n\
              ## chapter 3\n\n```json\nc\n```\n\n## Appendix [A]\n\n```\nd\n```\n\n\
              [docs](https://example.com/docs) and [home](/home).\n";
    assert_eq!(
        run(md, r".h[/Chapter \d+/] | text"),
        ["Chapter 1", "Chapter 12"]
    );
    assert_eq!(run(md, r".h2[/^Chapter \d$/] | text"), ["Chapter 1"]);
    // A regex minds case, unlike a text filter, unless it says otherwise.
    assert_eq!(run(md, ".h[chapter] | count"), ["3"]);
    assert_eq!(run(md, ".h[/chapter/] | text"), ["chapter 3"]);
    assert_eq!(run(md, ".h[/(?i)chapter/] | count"), ["3"]);
    // On code blocks it is tried on the language, as a text filter is.
    assert_eq!(run(md, ".code[/^(js|ts)$/] | text"), ["a", "b"]);
    assert_eq!(run(md, ".code[/^js/] | text"), ["a", "c"]);
    assert_eq!(run(md, ".code[/./] | count"), ["3"]);
    // A `]` in a character class does not end the filter.
    assert_eq!(run(md, ".h[/[0-9]+$/] | count"), ["3"]);
    assert_eq!(run(md, r".h[/\[[A-Z]\]/] | text"), ["Appendix [A]"]);
    // On other elements it is tried on their text, and it combines with
    // other filters, an index and a pipe.
    assert_eq!(run(md, ".link[/^d/] | url"), ["https://example.com/docs"]);
    assert_eq!(run(md, r".h[/\d/][chapter][-1] | text"), ["chapter 3"]);
    assert_eq!(
        run(md, r".h1 > .h2[/1/] | text"),
        ["Chapter 1", "Chapter 12"]
    );

    // A pattern that is not a regex is an error of the query, with the
    // pattern underlined.
    let doc = parse_markdown(md);
    let error = query::execute(&doc, ".h[/(/]").unwrap_err().to_string();
    assert!(error.starts_with("error: Invalid regex '('"), "{error}");
    assert!(
        error.ends_with("1 | .h[/(/]\n       ^^^  invalid regex"),
        "{error}"
    );
    // After anything but a selector it is not a filter.
    run_err(md, ".h | .text[/a/]");
}

/// A function registered over an outline function's name is called.
#[test]
fn a_registered_function_replaces_an_outline_function() {
    let doc = parse_markdown(GUIDE);
    let mut registry = Registry::with_builtins();
    registry.register_function(
        "children",
        Function::new(|_, _| Ok(vec![Value::String("mine".into())]), 0..=0),
    );
    let query = query::parse(".h1[0] | children").unwrap();
    let out = query::engine_with_registry(&doc, registry)
        .execute(&query)
        .unwrap();
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].to_text(), "mine");
}

/// A section is parsed on its own to find its images, tables and lists, and
/// on its own an image written by reference, whose definition is under
/// another heading, is not an image.
#[test]
fn a_section_finds_an_image_whose_definition_is_under_another_heading() {
    let md = "# Doc\n\n## Tips, Tricks\n\n![logo][logo-ref] and ![inline](a.png)\n\n\
              ## Links\n\n[logo-ref]: logo.png \"The logo\"\n[unused]: x.png\n";
    assert_eq!(run(md, ".img | .src"), ["logo.png", "a.png"]);
    assert_eq!(run(md, ".h2[Tips] | .img | .src"), ["logo.png", "a.png"]);
    // The definitions are not text of the section they were given to.
    assert_eq!(run(md, ".h2[Tips] | .para | count"), ["1"]);
    assert_eq!(run(md, ".h2[Links] | .img | count"), ["0"]);
}

/// TOML front matter, as Hugo and Zola write it, is front matter to a query
/// as YAML is.
#[test]
fn toml_front_matter_is_read_like_yaml() {
    let md = "+++\ntitle = \"Post\"\ndraft = true\nweight = 3\ndate = 2026-11-29\n\
              tags = [\"a\", \"b\"]\n\n[extra]\nauthor = \"N\"\n+++\n\n# Real\n";
    assert_eq!(run(md, ".fm.title"), ["Post"]);
    assert_eq!(run(md, ".fm.draft"), ["true"]);
    assert_eq!(run(md, ".fm.weight + 1"), ["4"]);
    assert_eq!(run(md, ".fm.date"), ["2026-11-29"]);
    assert_eq!(run(md, ".fm.tags[]"), ["a", "b"]);
    assert_eq!(run(md, ".fm.extra.author"), ["N"]);
    assert_eq!(
        run(md, ".fm | keys | .[]"),
        ["date", "draft", "extra", "tags", "title", "weight"]
    );
    assert_eq!(run(md, ".h | text"), ["Real"]);
    // What is not TOML is no front matter, and no error.
    assert!(run("+++\nnot toml at all\n+++\n\n# H\n", ".fm | keys").is_empty());
}
