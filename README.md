# treemd

[![Crates.io](https://img.shields.io/crates/v/treemd.svg)](https://crates.io/crates/treemd)
[![Rust CI](https://github.com/Epistates/treemd/actions/workflows/rust.yml/badge.svg?branch=main)](https://github.com/Epistates/treemd/actions/workflows/rust.yml)
[![API documentation](https://docs.rs/treemd/badge.svg)](https://docs.rs/treemd)
[![License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

**treemd is a terminal Markdown reader and command-line query tool.** Browse a
foldable outline beside the rendered document, jump to a heading, and follow
links across files. From the shell, use the same headings to extract a section
or query the code blocks, tables, and links inside it.

![treemd selecting code, editing a table, viewing images and diagrams, browsing docs with the file picker, and querying Markdown in the shell](assets/demo.gif)

[Install](#install) · [Quick start](#quick-start) · [Keyboard shortcuts](docs/reference.md#keys) · [Query language](docs/QUERY_LANGUAGE.md) · [Configuration](#configuration)

## Install

Choose the command for your package manager.

```sh
brew install treemd           # Homebrew
cargo install treemd --locked # crates.io
pacman -S treemd              # Arch Linux
pkgin install treemd          # NetBSD
```

[Download a release](https://github.com/Epistates/treemd/releases/latest)
for Linux, macOS, or Windows. The [binary reference](docs/reference.md#release-binaries)
lists architectures and verification commands.

## Quick start

```sh
treemd README.md              # Open a local document
treemd .                      # Pick a file in this directory
treemd github:rust-lang/rust  # Read a repository's README
treemd --tree -n README.md    # Print the outline with line ranges
treemd -s Install README.md   # Print the Install section
```

Run `treemd` without arguments to open the only Markdown file in the current
directory. If there are several, the file picker opens with the README
selected when present.

The reader displays [GitHub-style math](docs/reference.md#mathematical-expressions) inline and in equation blocks, even offline.

### Navigate a document

Open this README, press `s`, and type `install`. The outline narrows as you
type. Press `Enter` to keep the filter or `Esc` to restore the full outline.
Use `/` to search the text of the current section.

| Key | Action |
| --- | --- |
| `j` / `k` or ↓ / ↑ | Move through headings in the outline |
| `Enter` | Fold or unfold the selected heading |
| `F6` | Switch between outline and content |
| `Tab` / `Shift+Tab` | Focus the next or previous widget |
| `f` | Show numbered links in the section |
| `y` / `Y` | Copy the section or its heading link |
| `i` / `Esc` | Focus a nearby widget or return to reading |
| `t` | Preview themes |
| `:` / `?` | Open the command palette or help |
| `q` | Quit |

Click the filename at the top left or press `o` to browse files in the
open document’s directory. Use `Enter` to
open a file or folder, `/` to filter names, and `Backspace` to go up a level.
Use `b` and `F` to go back and forward through your reading history.

Type `:map` and press `Enter` to see section lengths and find code, tables,
images, and tasks. Filter by heading name and press `Enter` to jump.
Click a parent heading in the status bar or use `:history` to revisit a section.

Try the [section tools](docs/reference.md#section-tools) on this page.
Every table opens in the explorer layout. Click a header to sort or click
`/ Filter` to search rows. Press `Enter` to finish filtering. Press `z` to
expand the table and again to return with the same cell selected. Use
`:table` to start in the expanded view.

Click code and drag across a snippet to copy it. Drag the line numbers for
whole lines. Click an animated GIF to play it full screen. Click a still image
or run `:gallery` to browse and zoom. Click a link to preview its destination
and again to follow it. With the keyboard, use `Tab` to focus a widget and `Enter` to activate it.
The footer shows the shortcuts for the focused widget.

Drag to copy text, or press `v` to select by character and `V` to select
whole lines. See the [full controls](docs/reference.md#the-tui) for mouse
gestures, bookmarks, and navigation history.

### Edit a local file

Press `e` to open the current heading in your editor. With a widget
focused, `e` jumps to its source line in supported editors.

Click a checkbox or focus it and press `Enter`. **Toggling a checkbox saves
immediately.** Click a cell twice to edit in place. From a focused table, press
`Enter` to navigate cells and `Enter` again to edit. Press `Enter` to apply the
draft or `Esc` to cancel.
Leave the table and use `:w` to save pending changes or `:u` to undo the last edit.

If the file changes on disk, treemd refuses to overwrite it. Use
`:saveas draft.md` to keep a separate copy. See [storage and recovery](docs/operations.md)
for details.

Try these tasks in a **copy** of this README. Click a box or use `:tasks` to
track progress. After editing a table cell, use `:diff` to review the changed
Markdown before saving.

- [ ] Copy an install command
- [ ] Find a shortcut in the navigation table
- [ ] Open the [theme gallery](docs/reference.md#themes)

### Read from a URL or pipe

Run `ssh -t host treemd README.md` to browse a file on a host with treemd
installed. To fetch a public document locally, pass its URL directly.

```sh
treemd https://raw.githubusercontent.com/Epistates/treemd/main/README.md
```

You can also pipe Markdown into `treemd`. Remote
documents have a 10 MiB limit. Piped input restricts local links and images
to the working directory by default. See [input handling](docs/reference.md#remote-and-piped-documents).

## Queries

Use the jq-like treemd query language (tql) to select Markdown elements with `-q`. A selector after a heading searches
only that section. Try these examples in this repository.

```sh
treemd -q '.h2 | text' README.md
treemd -q '.h2["Install"] | .code[sh]' README.md
treemd -s Install README.md | treemd -q '.link | url' --query-output json-pretty
treemd -q '.h2' --query-output json-v1 README.md
git show HEAD:CHANGELOG.md | treemd -l -L 2
```

In the reader, type `:query .h2 | text` to preview the same query as you
type. Press `Enter` to copy a shell command or `Tab` to copy the results.
See the [query playground](docs/reference.md#query-playground) for limits.

For scripts, `--query-output json-v1` returns a versioned object with a
`results` array. Add `-e` to exit with status 1 on an empty result.
`--query-report` writes diagnostics to stderr, keeping stdout available
for the next command.

See the [CLI examples](docs/reference.md#the-cli), [query reference](docs/QUERY_LANGUAGE.md), [automation contract](docs/operations.md#automation),
and [coding agent skill](skills/treemd/SKILL.md). Run `treemd --query-help`
for a short guide in the terminal.

To save tokens on large Markdown files, give your coding agent this prompt.

> Run `treemd --query-help` for the query cheat sheet. Map the file with
> `treemd --tree -n FILE.md`, then read only the sections you need with
> `treemd -s "Heading" FILE.md`.

## Configuration

Press `t` to preview themes and `Enter` to save your choice. To follow the
terminal background and remember your place in local files, add these
settings to [config.toml](docs/reference.md#configuration).

```toml
[ui]
theme = "auto"

[session]
remember_position = true
```

- [Themes and code highlighting](docs/reference.md#themes) cover light and dark palettes, custom colors, and code themes.
- [Images and diagrams](docs/reference.md#images) covers terminal graphics support and the `--no-images` flag.
- [Shell integration](docs/reference.md#shell-integration) covers completions and man pages.

## Contributing

Build from a checkout with Rust 1.90 or newer. The project uses
[just](https://github.com/casey/just) for development tasks.

```sh
cargo run --locked -- README.md
just gate          # Format, lint, build docs, and test both feature sets
just deny          # Check dependencies with cargo-deny
just demo          # Regenerate the README animation
```

See the [demo source](assets/demo/), [changelog](CHANGELOG.md), and
[issue tracker](https://github.com/Epistates/treemd/issues).

## License

[MIT](LICENSE)
