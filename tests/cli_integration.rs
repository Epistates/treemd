//! End-to-end integration tests for the `treemd` binary.
//!
//! These tests invoke the actual built binary and assert on its
//! stdout/stderr/exit code, exercising the full CLI surface.
//!
//! No assert_cmd / predicates dependency — uses the built-in
//! `CARGO_BIN_EXE_treemd` env var that Cargo sets for integration tests.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Path to the built `treemd` binary.
fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_treemd"))
}

/// A small fixture markdown document used across most tests.
const FIXTURE: &str = "\
# Title

Intro paragraph.

## Installation

Install steps here.

```rust
// `# fake heading` inside a code block must be ignored by parsing.
let x = 1;
```

## Usage

Some usage notes.

### Advanced

Deep section.

## Conclusion

End of doc.
";

/// A document written to its own temporary directory, removed on drop.
struct TempDoc {
    _dir: tempfile::TempDir,
    path: PathBuf,
}

impl std::ops::Deref for TempDoc {
    type Target = std::path::Path;

    fn deref(&self) -> &std::path::Path {
        &self.path
    }
}

/// Write `contents` to `doc.md` in a fresh temporary directory.
fn temp_doc(contents: &str) -> TempDoc {
    let dir = tempfile::tempdir().expect("create temp dir");
    let path = dir.path().join("doc.md");
    std::fs::write(&path, contents).expect("write fixture");
    TempDoc { _dir: dir, path }
}

/// The shared fixture in a temporary file.
fn fixture_file() -> TempDoc {
    temp_doc(FIXTURE)
}

/// Run treemd with args, return (stdout, stderr, exit code).
fn run(args: &[&str]) -> (String, String, i32) {
    let out = Command::new(bin())
        .args(args)
        .output()
        .expect("spawn treemd");
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        out.status.code().unwrap_or(-1),
    )
}

/// Run treemd with stdin piped from `input` and the given args.
fn run_with_stdin(args: &[&str], input: &str) -> (String, String, i32) {
    run_with_stdin_in(None, args, input)
}

/// [`run_with_stdin`], from `dir` as the working directory when given.
fn run_with_stdin_in(
    dir: Option<&std::path::Path>,
    args: &[&str],
    input: &str,
) -> (String, String, i32) {
    let mut cmd = Command::new(bin());
    if let Some(dir) = dir {
        cmd.current_dir(dir);
    }
    let mut child = cmd
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn treemd");
    child
        .stdin
        .as_mut()
        .expect("stdin")
        .write_all(input.as_bytes())
        .expect("write stdin");
    let out = child.wait_with_output().expect("wait");
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        out.status.code().unwrap_or(-1),
    )
}

// ------------------------------------------------------------------
// --version / --help — basic CLI plumbing
// ------------------------------------------------------------------

#[test]
fn version_flag_prints_version_and_exits_zero() {
    let (stdout, _, code) = run(&["--version"]);
    assert_eq!(code, 0);
    assert!(
        stdout.contains("treemd"),
        "version output should mention treemd, got: {stdout}"
    );
}

#[test]
fn help_flag_prints_usage_and_exits_zero() {
    let (stdout, _, code) = run(&["--help"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("Usage"), "help output should contain Usage");
    assert!(
        stdout.contains("--list") && stdout.contains("--tree"),
        "help should mention --list and --tree"
    );
}

#[test]
fn query_help_prints_query_docs_and_exits_zero() {
    let (stdout, _, code) = run(&["--query-help"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("Query Language") || stdout.contains("ELEMENT SELECTORS"));
}

// ------------------------------------------------------------------
// --list (plain / json) and filtering
// ------------------------------------------------------------------

#[test]
fn list_plain_emits_all_headings() {
    let f = fixture_file();
    let (stdout, _, code) = run(&["-l", f.to_str().unwrap()]);
    assert_eq!(code, 0);
    // Exactly one line per heading in the fixture (5 of them).
    let lines: Vec<_> = stdout.lines().collect();
    assert_eq!(lines.len(), 5, "expected 5 heading lines, got: {:?}", lines);
    assert!(lines[0].starts_with("# Title"));
    assert!(lines[1].starts_with("## Installation"));
    assert!(lines[2].starts_with("## Usage"));
    assert!(lines[3].starts_with("### Advanced"));
    assert!(lines[4].starts_with("## Conclusion"));
}

#[test]
fn list_with_level_filter_keeps_only_that_level() {
    let f = fixture_file();
    let (stdout, _, code) = run(&["-l", "-L", "2", f.to_str().unwrap()]);
    assert_eq!(code, 0);
    for line in stdout.lines() {
        assert!(line.starts_with("## "), "non-h2 line leaked: {line}");
    }
    assert_eq!(stdout.lines().count(), 3); // Installation, Usage, Conclusion
}

#[test]
fn list_with_text_filter_is_case_insensitive() {
    let f = fixture_file();
    let (stdout, _, code) = run(&["-l", "--filter", "INSTALL", f.to_str().unwrap()]);
    assert_eq!(code, 0);
    assert_eq!(stdout.trim(), "## Installation");
}

/// `-L` used to win outright and drop `--filter`, which the skill recommends
/// combining.
#[test]
fn list_level_and_filter_apply_together() {
    let f = fixture_file();
    let (stdout, _, code) = run(&["-l", "-L", "2", "--filter", "install", f.to_str().unwrap()]);
    assert_eq!(code, 0);
    assert_eq!(stdout, "## Installation\n");
}

/// A document with no headings is given one for the TUI's outline, but in
/// CLI output it is a heading the document does not have.
#[test]
fn a_document_without_headings_reports_none() {
    let input = "just text\nmore text\n";
    let (stdout, _, code) = run_with_stdin(&["-l", "-"], input);
    assert_eq!((code, stdout.as_str()), (0, ""));

    let (stdout, _, code) = run_with_stdin(&["-q", ".h", "-"], input);
    assert_eq!((code, stdout.as_str()), (0, ""));

    let (stdout, _, _) = run_with_stdin(&["-q", ".para | text", "-"], input);
    assert_eq!(stdout, "just text more text\n");
}

/// A heading ending in `{...}` lost that text to the parser's attribute
/// syntax, so an API reference listed `## GET /users/` and `-s` could not
/// find the heading by the name it has.
#[test]
fn a_heading_ending_in_braces_is_listed_and_found() {
    let input = "## GET /users/{id}\nbody\n\n## Install {#install .wide}\n";
    let (stdout, _, code) = run_with_stdin(&["-l", "-"], input);
    assert_eq!(code, 0);
    assert_eq!(stdout, "## GET /users/{id}\n## Install\n");

    let (stdout, stderr, code) = run_with_stdin(&["-s", "GET /users/{id}", "-"], input);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(stdout, "## GET /users/{id}\nbody\n");
}

/// `+++` TOML front matter was read as the document's text, so its
/// comments were listed as headings.
#[test]
fn toml_front_matter_comments_are_not_headings() {
    let input = "+++\n# a comment\ntitle = \"Post\"\n+++\n\n# Real\n";
    let (stdout, _, code) = run_with_stdin(&["-l", "-n", "-"], input);
    assert_eq!(code, 0);
    assert_eq!(stdout, "# Real [6-6]\n");
}

/// A byte order mark in front of the first `#` hid that heading.
#[test]
fn a_byte_order_mark_does_not_hide_the_first_heading() {
    let input = "\u{feff}# BOM Title\n\ntext\n\n## Second\n";
    let (stdout, _, code) = run_with_stdin(&["-l", "-n", "-"], input);
    assert_eq!(code, 0);
    assert_eq!(stdout, "# BOM Title [1-5]\n## Second [5-5]\n");
}

/// `-n`, tql's `.line`, and a heading that does not start its line. `.line`
/// counted `lines()` over the prefix, which includes the partial `> ` line.
#[test]
fn heading_lines_agree_between_list_and_query() {
    let input = "# Title\n\n> # quoted\n\nSetext\n======\nbody\n";
    let (listed, _, _) = run_with_stdin(&["-l", "-n", "-"], input);
    let (queried, _, _) = run_with_stdin(&["-q", ".h | .line", "-"], input);
    assert_eq!(listed, "# Title [1-2]\n# quoted [3-4]\n# Setext [5-7]\n");
    assert_eq!(queried, "1\n3\n5\n");
}

/// JSON output is one array whatever the count, `[]` when nothing
/// matched, while plain output prints nothing then, as jq does.
#[test]
fn an_empty_query_result_is_an_empty_json_array() {
    let f = fixture_file();
    let path = f.to_str().unwrap();
    let (stdout, _, code) = run(&["-q", ".h6", "--query-output", "json", path]);
    assert_eq!((code, stdout.trim()), (0, "[]"));
    let (stdout, _, code) = run(&["-q", ".h6", "--query-output", "jsonl", path]);
    assert_eq!((code, stdout.as_str()), (0, ""));
    let (stdout, _, code) = run(&["-q", ".h6", path]);
    assert_eq!((code, stdout.as_str()), (0, ""));
}

#[test]
fn query_output_accepts_the_documented_jsonp_alias() {
    let f = fixture_file();
    let (stdout, stderr, code) = run(&[
        "-q",
        ".h1 | text",
        "--query-output",
        "jsonp",
        f.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert_eq!(stdout.trim(), "[\n  \"Title\"\n]");
}

/// Writing into a pipe whose reader has gone, as with `| head -1`, used to
/// panic with "failed printing to stdout". It has to end quietly instead.
#[cfg(unix)]
#[test]
fn a_closed_pipe_ends_output_without_a_panic() {
    let input: String = (0..20_000).map(|i| format!("## h{i}\n")).collect();
    let mut child = Command::new(bin())
        .args(["-l", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn treemd");
    let mut stdin = child.stdin.take().expect("stdin");
    std::thread::spawn(move || {
        let _ = stdin.write_all(input.as_bytes());
    });
    // Read one line, then close our end, as `head -1` does.
    {
        use std::io::BufRead;
        let stdout = child.stdout.take().expect("stdout");
        let mut first = String::new();
        std::io::BufReader::new(stdout)
            .read_line(&mut first)
            .expect("read");
        assert_eq!(first, "## h0\n");
    }
    let out = child.wait_with_output().expect("wait");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!stderr.contains("panicked"), "stderr: {stderr}");
}

#[test]
fn a_level_outside_one_to_six_is_rejected() {
    let f = fixture_file();
    let (_, stderr, code) = run(&["-l", "-L", "9", f.to_str().unwrap()]);
    assert_eq!(code, 2, "{stderr}");
}

/// `-q` with `-l` used to drop `-l` silently.
#[test]
fn a_query_conflicts_with_the_other_output_modes() {
    let f = fixture_file();
    let (_, stderr, code) = run(&["-q", ".h", "-l", f.to_str().unwrap()]);
    assert_eq!(code, 2, "{stderr}");
}

#[test]
fn exit_status_reports_whether_the_query_matched() {
    let f = fixture_file();
    let path = f.to_str().unwrap();
    let (_, _, code) = run(&["-q", ".h2[Usage]", "-e", path]);
    assert_eq!(code, 0);
    let (stdout, _, code) = run(&["-q", ".h6", "-e", path]);
    assert_eq!((code, stdout.as_str()), (1, ""));
    // Without -e, nothing matching is still a success, as in jq.
    let (_, _, code) = run(&["-q", ".h6", path]);
    assert_eq!(code, 0);
}

/// Query errors have jq's codes, 3 to parse and 5 to run. Both were 1, the
/// code `-e` gives no results, so a script could not tell a typo from an
/// empty match.
#[test]
fn query_errors_have_their_own_exit_codes() {
    let f = fixture_file();
    let path = f.to_str().unwrap();
    let (_, stderr, code) = run(&["-q", ".h2 | | text", "-e", path]);
    assert_eq!(code, 3, "{stderr}");
    let (_, stderr, code) = run(&["-q", r#""a" - 1"#, path]);
    assert_eq!(code, 5, "{stderr}");
    assert!(stderr.contains("cannot be subtracted"), "{stderr}");
    let (_, _, code) = run(&["-q", ".h", "--query-output", "xml", path]);
    assert_eq!(code, 2);
}

/// `-l docs/` printed a placeholder `# Select a file` heading.
#[test]
fn a_directory_in_cli_mode_is_an_error() {
    let f = fixture_file();
    let dir = f.parent().unwrap();
    let (stdout, stderr, code) = run(&["-l", dir.to_str().unwrap()]);
    assert_eq!(code, 1);
    assert!(stdout.is_empty(), "{stdout}");
    assert!(stderr.contains("is a directory"), "{stderr}");
}

#[test]
fn extra_files_in_cli_mode_are_reported() {
    let f = fixture_file();
    let path = f.to_str().unwrap();
    let (stdout, stderr, code) = run(&["-l", path, path]);
    assert_eq!(code, 0);
    assert!(stdout.starts_with("# Title"), "{stdout}");
    assert!(stderr.contains("only the first file"), "{stderr}");
}

/// With no terminal to draw on, the TUI wrote its escape sequences into the
/// pipe. It prints the document instead, as bat and less do.
#[test]
fn without_a_terminal_the_document_is_printed() {
    let f = fixture_file();
    let (stdout, _, code) = run(&[f.to_str().unwrap()]);
    assert_eq!(code, 0);
    assert_eq!(stdout, FIXTURE);
}

#[test]
fn list_json_output_is_valid_and_has_expected_shape() {
    let f = fixture_file();
    let (stdout, _, code) = run(&["-l", "-o", "json", f.to_str().unwrap()]);
    assert_eq!(code, 0);
    let v: serde_json::Value = serde_json::from_str(&stdout).expect("valid JSON");
    let doc = &v["document"];
    assert_eq!(doc["metadata"]["headingCount"], 5);
    assert_eq!(doc["metadata"]["maxDepth"], 3);
    let sections = doc["sections"].as_array().expect("sections array");
    assert_eq!(sections.len(), 1);
    assert_eq!(sections[0]["title"], "Title");
    let children = sections[0]["children"].as_array().expect("children");
    assert_eq!(children.len(), 3); // Installation, Usage, Conclusion
}

// ------------------------------------------------------------------
// --tree
// ------------------------------------------------------------------

#[test]
fn tree_output_uses_box_drawing_chars() {
    let f = fixture_file();
    let (stdout, _, code) = run(&["--tree", f.to_str().unwrap()]);
    assert_eq!(code, 0);
    // At least one branch and one terminal connector should appear.
    assert!(stdout.contains("├") || stdout.contains("└"), "no branches");
    assert!(stdout.contains("Title"));
    assert!(stdout.contains("Advanced"));
}

#[test]
fn tree_with_filter_narrows_tree() {
    // Regression: --filter was documented to work with --tree but
    // print_tree ignored it.
    let f = fixture_file();
    let (stdout, _, code) = run(&["--tree", "--filter", "Install", f.to_str().unwrap()]);
    assert_eq!(code, 0);
    assert!(stdout.contains("Installation"));
    assert!(!stdout.contains("Title"), "non-matching headings leaked");
    assert!(!stdout.contains("Usage"), "non-matching headings leaked");
    assert!(
        !stdout.contains("Conclusion"),
        "non-matching headings leaked"
    );
}

#[test]
fn tree_with_level_narrows_tree() {
    let f = fixture_file();
    let (stdout, _, code) = run(&["--tree", "-L", "2", f.to_str().unwrap()]);
    assert_eq!(code, 0);
    assert!(stdout.contains("Installation"));
    assert!(stdout.contains("Usage"));
    assert!(stdout.contains("Conclusion"));
    assert!(!stdout.contains("# Title"), "h1 leaked: {stdout}");
    assert!(!stdout.contains("Advanced"), "h3 leaked: {stdout}");
}

// ------------------------------------------------------------------
// -n / --line-numbers
// ------------------------------------------------------------------

#[test]
fn list_with_line_numbers_appends_ranges() {
    let f = fixture_file();
    let (stdout, _, code) = run(&["-l", "-n", f.to_str().unwrap()]);
    assert_eq!(code, 0);
    let lines: Vec<_> = stdout.lines().collect();
    assert_eq!(lines.len(), 5);
    // "Title" is h1 and nests every other heading in the fixture, so its
    // range must run through the end of the document.
    assert_eq!(lines[0], "# Title [1-24]");
    // "Conclusion" is the last heading and has no children.
    assert_eq!(lines[4], "## Conclusion [22-24]");
    for line in &lines {
        assert!(
            line.contains('[') && line.ends_with(']'),
            "missing line range: {line}"
        );
    }
}

#[test]
fn list_without_line_numbers_has_no_ranges() {
    let f = fixture_file();
    let (stdout, _, code) = run(&["-l", f.to_str().unwrap()]);
    assert_eq!(code, 0);
    assert!(!stdout.contains('['), "unexpected line range: {stdout}");
}

#[test]
fn tree_with_line_numbers_appends_ranges() {
    let f = fixture_file();
    let (stdout, _, code) = run(&["--tree", "-n", f.to_str().unwrap()]);
    assert_eq!(code, 0);
    assert!(stdout.contains("Title [1-24]"));
    assert!(stdout.contains("Conclusion [22-24]"));
}

#[test]
fn list_with_line_numbers_and_level_filter_keeps_document_wide_ranges() {
    // Ranges must reflect the full document even when the *displayed* set
    // of headings is narrowed by --level.
    let f = fixture_file();
    let (stdout, _, code) = run(&["-l", "-n", "-L", "2", f.to_str().unwrap()]);
    assert_eq!(code, 0);
    let lines: Vec<_> = stdout.lines().collect();
    assert_eq!(lines.len(), 3);
    assert!(lines[0].starts_with("## Installation ["));
    assert!(lines[1].starts_with("## Usage ["));
    assert!(lines[2].starts_with("## Conclusion ["));
}

#[test]
fn list_json_output_ignores_line_numbers_flag() {
    let f = fixture_file();
    let (with_n, _, code1) = run(&["-l", "-n", "-o", "json", f.to_str().unwrap()]);
    let (without_n, _, code2) = run(&["-l", "-o", "json", f.to_str().unwrap()]);
    assert_eq!(code1, 0);
    assert_eq!(code2, 0);
    assert_eq!(with_n, without_n, "-n should not affect JSON output");
}

// ------------------------------------------------------------------
// -s / --section
// ------------------------------------------------------------------

#[test]
fn section_extracts_named_section_only() {
    let f = fixture_file();
    let (stdout, _, code) = run(&["-s", "Installation", f.to_str().unwrap()]);
    assert_eq!(code, 0);
    assert!(stdout.contains("Install steps here"));
    assert!(!stdout.contains("Some usage notes"));
}

#[test]
fn section_missing_exits_nonzero() {
    let f = fixture_file();
    let (_, stderr, code) = run(&["-s", "Nonexistent", f.to_str().unwrap()]);
    assert_ne!(code, 0, "missing section should exit nonzero");
    assert!(stderr.contains("not found"));
}

// ------------------------------------------------------------------
// --count
// ------------------------------------------------------------------

#[test]
fn count_reports_per_level_and_total() {
    let f = fixture_file();
    let (stdout, _, code) = run(&["--count", f.to_str().unwrap()]);
    assert_eq!(code, 0);
    assert!(stdout.contains("#: 1"), "expected one h1");
    assert!(stdout.contains("##: 3"), "expected three h2");
    assert!(stdout.contains("###: 1"), "expected one h3");
    assert!(stdout.contains("Total: 5"));
}

// ------------------------------------------------------------------
// -q / query mode
// ------------------------------------------------------------------

#[test]
fn query_h2_returns_only_h2_headings() {
    let f = fixture_file();
    let (stdout, _, code) = run(&["-q", ".h2", f.to_str().unwrap()]);
    assert_eq!(code, 0, "stdout: {stdout}");
    // Should reference all three h2 headings.
    assert!(stdout.contains("Installation"));
    assert!(stdout.contains("Usage"));
    assert!(stdout.contains("Conclusion"));
    assert!(!stdout.contains("Advanced"), "h3 leaked into h2 query");
}

#[test]
fn query_invalid_syntax_exits_nonzero() {
    let f = fixture_file();
    let (_, stderr, code) = run(&["-q", ".h2 | nonexistent_fn(((", f.to_str().unwrap()]);
    assert_ne!(code, 0);
    assert!(!stderr.is_empty(), "expected an error message on stderr");
}

// ------------------------------------------------------------------
// stdin piping
// ------------------------------------------------------------------

#[test]
fn list_reads_markdown_from_stdin() {
    let input = "# Alpha\n## Beta\n";
    let (stdout, _, code) = run_with_stdin(&["-l", "-"], input);
    assert_eq!(code, 0, "stdout: {stdout}");
    let lines: Vec<_> = stdout.lines().collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0], "# Alpha");
    assert_eq!(lines[1], "## Beta");
}

/// Piping without `-` is the documented form (`cat doc.md | treemd -q '.h'`),
/// and it has to win over the startup file picker. That picker looks for
/// markdown in the working directory, so run from one that has some, which
/// is where it used to take over, and from one that has none, where treemd
/// used to print usage and exit.
#[test]
fn piped_stdin_is_read_without_a_dash() {
    let with_markdown = fixture_file();
    let with_markdown = with_markdown.parent().expect("fixture dir");
    let empty = with_markdown.join("empty");
    std::fs::create_dir_all(&empty).expect("create empty dir");

    for dir in [with_markdown, empty.as_path()] {
        let (stdout, stderr, code) = run_with_stdin_in(Some(dir), &["-l"], "# Alpha\n## Beta\n");
        assert_eq!(code, 0, "from {dir:?}, stderr: {stderr}");
        assert_eq!(stdout, "# Alpha\n## Beta\n", "from {dir:?}");

        let (stdout, stderr, code) =
            run_with_stdin_in(Some(dir), &["-q", ".h2 | text"], "# Alpha\n## Beta\n");
        assert_eq!(code, 0, "from {dir:?}, stderr: {stderr}");
        assert_eq!(stdout, "Beta\n", "from {dir:?}");
    }
}

// ------------------------------------------------------------------
// --at-line
// ------------------------------------------------------------------

#[test]
fn at_line_finds_enclosing_heading() {
    let f = fixture_file();
    // 1-indexed line number of "## Usage" in FIXTURE.
    let usage_line = FIXTURE
        .lines()
        .position(|l| l.starts_with("## Usage"))
        .expect("Usage heading present")
        + 1;
    // A line *inside* the Usage section — should resolve to "## Usage".
    let target = usage_line + 1;
    let (stdout, stderr, code) = run(&["--at-line", &target.to_string(), f.to_str().unwrap()]);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert_eq!(stdout.trim(), "## Usage");
}

#[test]
fn at_line_on_heading_line_returns_that_heading() {
    let f = fixture_file();
    let install_line = FIXTURE
        .lines()
        .position(|l| l.starts_with("## Installation"))
        .expect("Installation heading present")
        + 1;
    let (stdout, _, code) = run(&["--at-line", &install_line.to_string(), f.to_str().unwrap()]);
    assert_eq!(code, 0);
    assert_eq!(stdout.trim(), "## Installation");
}

#[test]
fn at_line_before_first_heading_exits_nonzero() {
    // First heading is on line 5; line 2 has no heading at or before it.
    let path = temp_doc("lorem\nipsum\ndolor\nsit\n# Hello\nbody\n");
    let (_, stderr, code) = run(&["--at-line", "2", path.to_str().unwrap()]);
    assert_ne!(code, 0);
    assert!(stderr.contains("No heading"));
}

#[test]
fn at_line_zero_is_rejected() {
    let f = fixture_file();
    let (_, stderr, code) = run(&["--at-line", "0", f.to_str().unwrap()]);
    assert_ne!(code, 0);
    assert!(stderr.contains(">= 1"));
}

// ------------------------------------------------------------------
// -s with formatted heading text (regression: previously broken because
// main.rs::extract_section did string-search on heading.text, which is
// the stripped form, so `## **Bold** Section` was never found).
// ------------------------------------------------------------------

#[test]
fn section_with_inline_markdown_in_heading() {
    let path = temp_doc("# Top\n\n## **Bold** Section\nbody-of-bold\n\n## Next\nbody-of-next\n");

    let (stdout, stderr, code) = run(&["-s", "Bold Section", path.to_str().unwrap()]);
    assert_eq!(code, 0, "stderr: {stderr}");
    assert!(
        stdout.contains("body-of-bold"),
        "expected body of formatted-heading section, got: {stdout:?}"
    );
    assert!(!stdout.contains("body-of-next"));
}

// ------------------------------------------------------------------
// One mode at a time, and the options that shape a listing need one.
// Given two modes, all but one were silently ignored; given a listing
// option without a listing, it was ignored and the TUI started.
// ------------------------------------------------------------------

#[test]
fn modes_cannot_be_combined() {
    let f = fixture_file();
    for args in [
        &["-l", "--tree"][..],
        &["--tree", "-s", "Installation"],
        &["--count", "-l"],
        &["--at-line", "1", "-l"],
        &["-q", ".h1", "--tree"],
    ] {
        let mut argv = args.to_vec();
        argv.push(f.to_str().unwrap());
        let (_, stderr, code) = run(&argv);
        assert_eq!(code, 2, "{args:?}: {stderr}");
        assert!(stderr.contains("cannot be used with"), "{args:?}: {stderr}");
    }
}

#[test]
fn listing_options_need_a_listing() {
    let f = fixture_file();
    for args in [
        &["--filter", "usage"][..],
        &["-L", "2"],
        &["-n"],
        &["-o", "json"],
        &["--count", "-L", "2"],
    ] {
        let mut argv = args.to_vec();
        argv.push(f.to_str().unwrap());
        let (_, stderr, code) = run(&argv);
        assert_eq!(code, 2, "{args:?}: {stderr}");
        assert!(stderr.contains("--list|--tree"), "{args:?}: {stderr}");
    }
}

/// `-o tree` was listed as an output format and refused with -l.
#[test]
fn list_with_tree_output_prints_the_tree() {
    let f = fixture_file();
    let (stdout, _, code) = run(&["-l", "-o", "tree", f.to_str().unwrap()]);
    assert_eq!(code, 0);
    let (tree, _, _) = run(&["--tree", f.to_str().unwrap()]);
    assert_eq!(stdout, tree);
}

/// `-s` reaches only the first heading of a name, and said nothing of the
/// others.
#[test]
fn a_section_named_more_than_once_says_so() {
    let input = "# A\n\n## Setup\n\none\n\n# B\n\n## Setup\n\ntwo\n";
    let (stdout, stderr, code) = run_with_stdin(&["-s", "Setup", "-"], input);
    assert_eq!(code, 0);
    assert_eq!(stdout, "## Setup\n\none\n");
    assert!(
        stderr.contains("2 headings are named 'Setup', on lines 3, 9"),
        "{stderr}"
    );

    let (_, stderr, _) = run_with_stdin(&["-s", "A", "-"], input);
    assert_eq!(stderr, "");
}

/// A heading in a quote starts after its `>`, so its section came out with
/// every line quoted but the first.
#[test]
fn a_quoted_section_keeps_its_first_quote_mark() {
    let (stdout, _, code) = run_with_stdin(&["-s", "Q", "-"], "> ## Q\n> text\n");
    assert_eq!(code, 0);
    assert_eq!(stdout, "> ## Q\n> text\n");
}

/// The JSON output is the whole document: what comes before the first
/// heading was not in it.
#[test]
fn json_output_has_the_text_before_the_first_heading() {
    let (stdout, _, code) = run_with_stdin(&["-l", "-o", "json", "-"], "intro text\n\n# A\nbody\n");
    assert_eq!(code, 0);
    let json: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(json["document"]["preamble"]["content"]["raw"], "intro text");
    assert_eq!(json["document"]["sections"][0]["title"], "A");
    assert!(
        json["document"]["metadata"]["source"].is_null(),
        "piped: no name"
    );
}

/// `--query-output` with no query printed the document and exited 0.
#[test]
fn query_output_needs_a_query() {
    // Argument validation can close stdin before the parent writes anything.
    let (_, stderr, code) = run_with_stdin(&["--query-output", "json", "-"], "");
    assert_eq!(code, 2);
    assert!(stderr.contains("--query"), "{stderr}");
}

/// A link with any scheme is external, not a file to look for.
#[test]
fn links_with_other_schemes_are_external() {
    let input = "[x](HTTP://example.com) [y](ftp://h/f) [z](//cdn.example/a.md) [f](a.md)\n";
    let (stdout, _, code) = run_with_stdin(&["-q", ".link[external] | count", "-"], input);
    assert_eq!(code, 0);
    assert_eq!(stdout.trim(), "3");
}

#[test]
fn query_contract_and_diagnostics_are_separate() {
    let (out, err, code) = run_with_stdin(
        &[
            "-q",
            ".h | count",
            "--query-output",
            "json-v1",
            "--query-report",
        ],
        "# Hi\n",
    );
    assert_eq!(code, 0, "{err}");
    assert_eq!(out.trim(), r#"{"version":1,"results":[1]}"#);
    let stats: serde_json::Value = serde_json::from_str(&err).unwrap();
    assert_eq!(stats["input_bytes"], 5);
    assert_eq!(stats["results"], 1);
    let (_, err, code) = run_with_stdin(&["-q", "(", "--query-report"], "# Hi");
    assert_eq!(code, 3);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&err).unwrap()["exit_code"],
        3
    );
}

#[test]
fn input_budget_applies_to_local_files() {
    let result = Command::new(bin())
        .env("TREEMD_MAX_INPUT_BYTES", "3")
        .args(["-l", "README.md"])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&result.stderr).contains("3 byte limit"));
}

/// A missing file and `-e` with no match both exit 1. With the report on,
/// its line tells a script which of the two happened.
#[test]
fn the_report_names_an_input_error() {
    let result = Command::new(bin())
        .args(["-q", ".h", "--query-report", "no-such-file.md"])
        .output()
        .unwrap();
    assert_eq!(result.status.code(), Some(1));
    let report: serde_json::Value =
        serde_json::from_str(String::from_utf8_lossy(&result.stderr).trim()).unwrap();
    assert_eq!(report["exit_code"], 1);
    assert!(
        report["error"]
            .as_str()
            .unwrap()
            .contains("no-such-file.md")
    );
    assert!(report.get("results").is_none());

    // Without the report the message stays plain text.
    let plain = Command::new(bin())
        .args(["-q", ".h", "no-such-file.md"])
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&plain.stderr).starts_with("Error reading"));
}

/// An empty setting is unset, and surrounding spaces are ignored; anything
/// else that is not a byte count in range is refused.
#[test]
fn input_budget_reads_empty_as_unset() {
    let run = |value: &str| {
        Command::new(bin())
            .env("TREEMD_MAX_INPUT_BYTES", value)
            .args(["-l", "README.md"])
            .output()
            .unwrap()
            .status
            .code()
    };
    assert_eq!(run(""), Some(0));
    assert_eq!(run(" 104857600 "), Some(0));
    assert_eq!(run("0"), Some(1));
    assert_eq!(run("104857601"), Some(1));
    assert_eq!(run("lots"), Some(1));
}

#[test]
fn metadata_is_separate_from_body_selectors() {
    for (delimiter, assignment) in [("---", "link: "), ("+++", "link = ")] {
        let text = format!(
            "{delimiter}\n{assignment}\"[skip](https://example.org)\"\n{delimiter}\n# Body\n[keep](example.md)\n```sh\nls\n```\n"
        );
        for (q, expected) in [
            (".link | text", "keep"),
            (".h | .link | text", "keep"),
            (".code | .start_line", "6"),
        ] {
            let (out, err, code) = run_with_stdin(&["-q", q], &text);
            assert_eq!(code, 0, "{q}: {err}");
            assert_eq!(out.trim(), expected, "{q}");
        }
    }
}
