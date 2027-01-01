# treemd reference

[Quick start](../README.md#quick-start) · [Keyboard shortcuts](#keys) · [Themes](#themes) · [Configuration](#configuration) · [Release binaries](#release-binaries)

## Shell integration

Shell completions, which offer only markdown files and directories:

```sh
treemd --setup-completions   # bash, zsh or fish, set up interactively
treemd --man-page > treemd.1 # the man page, for packagers
```

PowerShell and elvish completions work too. Add the line for your shell to
your PowerShell profile (`$PROFILE`) or to elvish's `rc.elv`:

```powershell
$env:COMPLETE = "powershell"; treemd | Out-String | Invoke-Expression; Remove-Item Env:\COMPLETE
```

```elvish
eval (E:COMPLETE=elvish treemd | slurp)
```

## The TUI

The outline is on the left and the selected section on the right. `F6`
switches between them. Move through the outline with `j`/`k` and fold with
`Enter`, or hide it with `w` and read the content alone.

With `outline_popup = true` the content takes the full width and shows the
whole document, and `F6` (or `w`) opens the outline as a popup in the
middle of the screen. Moving through it scrolls the document to each heading, with what
comes before it still in view and the section highlighted. `Enter` stays
there, `Esc` goes back.

`/` searches the current section and `s` filters the outline. `f` lists the
section's links and follows one by number. Press `Tab` or `Shift+Tab` to focus a widget
in the section. The gutter marks its position and the footer shows the
available actions. Press `Enter` to activate it, `y` to copy it or `e` to open
its line in your editor. Press `Esc` or click empty space to resume reading.

Checkboxes save immediately. Table edits stay
in memory until you run `:w`. `Ctrl+z` or `:u` undoes the last pending edit.

If someone changes the file while you edit, treemd refuses to overwrite it.
Use `:saveas draft.md` to write the current text to a new file in the working
directory. A full path works too. Existing destinations are refused. The
original stays open with edits pending. Undo them with `:u`, then run
`:reload` to read the external changes. Compare the draft with the original
before merging. [Storage and recovery](operations.md) covers crash
recovery and concurrent editing.

Drag across the content to select text: the selection is clipped to the
content pane, so the outline and borders never end up in the clipboard. Drag
past the top or bottom to scroll while selecting. Releasing copies the text
and keeps it highlighted. Click in the document or press `Esc` to clear the
highlight without changing the clipboard. Use `v` or `V` to select by
character or by line from the keyboard.

Over SSH, treemd sends copies to your local terminal using OSC 52. It also
uses OSC 52 when it cannot open the system clipboard. Your terminal and any
multiplexer in between must allow clipboard writes. If a copy appears to
succeed but you cannot paste it, check their OSC 52 settings.

### Keys

See [Keybindings](#keybindings) to customize actions by mode.

<details>
<summary><strong>Moving around</strong></summary>

| Key | Action |
|-----|--------|
| `j` / `k`, `↓` / `↑` | Next / previous heading |
| `g`, `0`, `Home` / `G`, `End` | First / last heading |
| `p` | Parent heading |
| `d` / `u`, `Ctrl+d` / `Ctrl+u`, `Ctrl+f` / `Ctrl+b`, `PageDown` / `PageUp` | Page down / up |
| `Ctrl+e` / `Ctrl+y` | Scroll the content a line |
| `F6` / `Shift+F6` | Switch pane |
| `5j`, `3k` | Repeat a move: digits start a count |
| `m` / `'` | Set the bookmark / jump to it |

</details>

<details>
<summary><strong>Text selection</strong></summary>

| Key | Action |
|-----|--------|
| `v` / `V` | Select by character / by whole line, or switch between them |
| `h` `j` `k` `l`, arrows | Move the cursor end |
| `0` / `$`, `Home` / `End` | Start / end of the row |
| `g` / `G` | First / last row (within an element when started there) |
| `Ctrl+d` / `Ctrl+u` | Page down / up |
| `o` | Swap the anchor and cursor ends |
| `y` / `Enter` | Copy, leave selection mode and keep the highlight |
| `Esc` | Clear the selection |

With a widget focused, selection starts on that widget and skips code
fences. Pressing `y` while reading or focusing a widget copies an
existing selection before falling back to the section or element.

</details>

<details>
<summary><strong>Outline</strong></summary>

| Key | Action |
|-----|--------|
| `Enter` / `Space` | Fold or unfold |
| `h` / `l`, `←` / `→` | Fold (or go to the parent) / unfold |
| `w` | Hide or show the outline |
| `[` / `]` | Outline width: 20%, 30% or 40%; drag the border for any other |
| `#` | Show or hide the `#` level markers |
| `T` | Only headings with open todos (`Esc` clears it) |

</details>

<details>
<summary><strong>Search</strong></summary>

| Key | Action |
|-----|--------|
| `/` | Search the current section |
| `s` | Filter the outline |
| `Tab` | While typing, switch between the two |
| `Tab` / `Shift+Tab` | With an outline filter applied, cycle through matches |
| `Enter` | Keep the search and read with the matches highlighted |
| `n` / `N` | Next / previous match |
| `Esc` | Clear the search |

When a section scrolls, its scrollbar marks the current match with ◆ and
other matches with •. Nearby matches can share a marker. The marks move
with the text when you resize the terminal.

</details>

<details>
<summary><strong>Links and files</strong></summary>

| Key | Action |
|-----|--------|
| `f` | List the section's links |
| `j` / `k`, `Tab` / `Shift+Tab` | Next / previous link |
| `1`-`9` | Link by number |
| `Enter` | Follow it |
| `/` | Search the links |
| `p` | The parent section's links |
| `b` / `Backspace`, `F` | Back / forward through followed links and files |
| `o` / `Ctrl+o` | Open a file |

Click the filename at the top left to open the file picker.
In the file picker, `/` searches, `Backspace` goes up a directory and `h`
shows hidden files.

At 88 columns by 16 rows or larger, the picker previews the highlighted
file’s headings and source line numbers. Highlight a folder to see its
Markdown files and subfolders. Previews read up to 128 KiB of local text
or inspect up to 512 directory entries. They don’t load images, follow
links in the document or change your reading history.

</details>

<details>
<summary><strong>Widget focus and tables</strong></summary>

| Key | Action |
|-----|--------|
| `i` | Focus a nearby widget or release focus |
| `j` / `k` | Next / previous element |
| `Tab` / `Shift+Tab` | Focus the next / previous widget, even from a cell |
| `Enter` / `Space` | Toggle a task or details, follow a link, enter a table, inspect code or browse images |
| `y` | Copy it: the code, the link target, the table or the image source |
| `e` | Open the editor at its line |
| `Ctrl+z` | Undo the last edit |

Tables show row numbers and a filter bar directly in the document. Click
`/ Filter` to search, or click a cell to navigate the table.
Use `:table` to start in the expanded view. Both layouts share one selection,
filter and sort order. Tables in `<details>` appear when you expand the summary.

| Key | Action |
|-----|--------|
| `h` / `j` / `k` / `l` or arrows | Move between cells |
| `Enter` | Edit the cell |
| `H` | Edit the current column header |
| `/` | Filter across all columns. Press `Enter` to return to the grid |
| `s` | Cycle through ascending, descending and source order |
| `z` or `f` | Switch between inline and expanded layouts |
| `Home` / `End` | First / last column |
| `PgUp` / `PgDn` | Previous / next table |
| `y` or `Ctrl+Y` | Copy the full cell |
| `Y` | Copy the source row with tabs between fields |
| `r` | Copy the whole table as Markdown in source order |
| `Esc` | Return to reading |

Click a header to sort by that column. The gutter shows source row numbers.
The header stays visible and the first column stays pinned when two columns
fit. While filtering, `Ctrl+U` clears the query. Sorting and filtering leave
the file unchanged.

Click a selected cell again to edit it. Use ← and → to move the cursor,
`Home` and `End` to jump,
and `Ctrl+U` to clear the draft. `Enter` applies the change in memory. `Esc`
cancels the draft. The explorer keeps its filter and sort order. If the edited
row still matches, the cursor follows it. Leave the explorer and use `:diff`
to review pending changes or `:w` to save them.

In the full-screen image viewer, `Space` plays or pauses a GIF and `h` / `l`
pause playback and step one frame at a time. During playback, treemd can skip
late frames to keep up with the GIF’s timing. Inline images show the first frame.
The viewer starts with the first frame and prepares one ahead, including on
iTerm2. The frame total appears when the background timing scan finishes.
You can pause or close the viewer while it loads.

</details>

<details>
<summary><strong>View, clipboard and the rest</strong></summary>

| Key | Action |
|-----|--------|
| `:` | Command palette |
| `t` | Choose a theme, previewed live |
| `r` | Show the markdown source |
| `M` | Release the mouse, so it selects text |
| `e` | Open the file in `$VISUAL` or `$EDITOR` |
| `y` / `Y` | Copy the section / a link to its heading |
| `Ctrl+l` | Redraw |
| `Ctrl+z` | Suspend to the shell (`fg` returns) |
| `?` | Help |
| `q` / `Ctrl+c` | Quit, asking first if there are unsaved edits |

In a tall enough terminal, the palette shows an example command and its
normal-mode shortcut when available. Try typing `:open` to see the binding
for the file picker.

`Esc` backs out of a search or mode. In help and the pickers, `q` closes them
instead of quitting.

</details>

### Document minimap

Type `:map` and press `Enter`. Each row starts with a source line number.
On wider terminals a bar shows the number of lines from that heading to
the next heading of any level, relative to the longest section. The symbols
mark code blocks (`{}`), tables (▦), Markdown images (▧) and tasks (✓).
A dot (●) marks the reading position as you move the cursor through the map.
The bottom row gives counts for the selected section.

Type to filter headings. Use the arrow keys or mouse wheel to move and
`Enter` to jump. A click selects a row and a second click opens it. Jumping
clears outline filters and reveals folded ancestors. `Esc` closes the map
without moving.

### Query playground

Type `:query` and press `Enter` for examples, or type `:query .h2 | text`
directly. The playground uses the same tql engine as `treemd -q` on the
entire open document, including unsaved edits. Pause briefly to see plain
text results or a diagnostic. Use ↑ and ↓ to move through the results.

- `Enter` copies the displayed POSIX shell command. It reads the saved file,
  fetches a remote source again or expects piped input for `-` when you
  run it. The playground itself never runs the command.
- `Tab` copies the preview text, including the ends of lines clipped to fit
  the screen. Control characters are replaced with spaces. If output exceeds
  500 lines or 64 KiB of line content, narrow the query or use the CLI to
  get the full output. Partial previews cannot be copied with `Tab`.
- `Esc` closes the playground. Both copy actions use treemd’s clipboard
  support and leave the playground open.

### Section tools

Enter a command with `:` and press `Enter`. These tools use the content pane,
so choose a parent heading to include its subsections. In popup outline mode
the pane shows the whole document. Type to filter, use ↑ and ↓ or the mouse
wheel to move, and press `Esc` to close. Click a row to select it, then
click the selection again to activate it.

| Command | Controls |
| --- | --- |
| `:code` | Drag across text to copy part of a line or a multiline snippet. Drag the line numbers to copy whole lines. Use `PgUp` and `PgDn` to switch blocks and ← / → to pan. |
| `:table` | Open the expanded [table explorer](#the-tui). Use `/` to filter, `s` to sort and `z` to return inline. Numeric columns sort by value. |
| `:gallery` | Choose a thumbnail and use ← and → to zoom the center of the preview from 1× to 8×. `Enter` opens the full image viewer and `Tab` copies the source. Thumbnails use the first frame and respect [image settings](#images). |
| `:tasks` | See completion totals for the section. `Tab` switches between open and all tasks. **Enter toggles and immediately saves the selected task.** Pending table edits stay in memory. Use `:todo` for the outline filter. |
| `:inspect` | Preview an anchor and its opening text, or check the path or URL. Use ← and → to pan, `Tab` to copy the target and `Enter` to follow. Previewing a link makes no request to its destination. |

### Reading history and pending edits

Click a heading in the status bar breadcrumb to return to that ancestor.
Use `:history` to filter up to 64 recently visited headings in the current
document. Press `Enter` to jump. File history remains available with `b` and
`F`.

Use `:diff` to compare pending table edits with the last saved Markdown.
Each pair shows a source line before (−) and after (+) editing. Multiple
changes to the same line appear together. Type to find text in either
version and use ← and → to pan. **Ctrl+S saves all pending edits**, including
lines hidden by a filter. `Esc` leaves edits pending so you can use `:u` to
undo the last one or `:w` to save. A changed file on disk blocks saving.

### Selecting code

Click a code block or open `:code`. Drag in either direction and release to
copy. The highlight stays visible. Selection uses the original code, including
indentation, tabs, blank lines and any intervening lines hidden by the filter.
Line numbers stay out of the clipboard.

Use `Shift+↑` or `Shift+↓` to extend the selection by line. Use `Shift+←`
or `Shift+→` for characters and `Shift+Home` or `Shift+End` to reach a line
boundary. You can also press `Tab` to mark a line and move with the arrows.
Press `Enter` to copy or `Tab` again to clear a selection.

### The mouse

Click code to inspect the block or drag across it to copy text. Click an
animated GIF to play it full screen. Click a still image to open the gallery.
Click the large preview or press `Enter` to see it full screen.

Click a link to preview its destination in the status bar. Click again or
press `Enter` to follow it. `Ctrl`+click and `Alt`+click follow it directly.
Click a table cell to select it and click again to edit it in place.

Click outside a table to return to reading in one step. This cancels the
current cell draft. Press `Enter` first to keep the edit. Previously applied
changes stay in memory.

Controls act on the first click. A task's box ticks it. The arrow beside a
heading, or a `<details>` summary, folds it. A key in the footer does what the
key does, and an answer in a dialog gives it. A click beside a popup closes it.

The wheel scrolls the pane under the pointer. Drag across text to select and
copy it on release; the selection is clamped to the content pane and scrolls
when the pointer goes past its top or bottom. Drag a scrollbar to scroll, and
the border between the panes to resize them (`:sw` saves the width). Hold the
pointer over a link and the status bar shows where it goes.

Because treemd captures the mouse for this, your terminal's own click-and-drag
selection needs a modifier: most terminals (iTerm2, kitty, GNOME Terminal,
Konsole, Windows Terminal) select natively while `Shift` is held. Or press `M`
to release the mouse entirely, and again to take it back. To copy a whole
section, `y` is quicker.

### Mathematical expressions

The reader renders [GitHub math](https://docs.github.com/en/get-started/writing-on-github/working-with-advanced-formatting/writing-mathematical-expressions)
locally with Unicode. Use either inline form, or put a display equation on
its own line between double dollar signs or in a `math` fence.

````markdown
Compare $x^2$ with $`\sqrt{x_1 * x_2}`$.

$$x = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}$$

```math
\begin{bmatrix}a & b \\ c & d\end{bmatrix}
```

Split <span>$</span>100 using $100/2$. Inside math, write $\$50$.
````

Press `r` to see the original Markdown. Focus a display equation with
`Tab` and press `y` to copy its LaTeX. Queries still read the source.

Display equations stack fractions and sum limits, draw bars over square
roots, and align matrix columns. When the pane is too narrow, the reader
switches to compact notation such as `1/2`. Widen it to restore the layout.
The reader does not run MathJax or expand custom macros. Large or
complex formulas may appear as LaTeX. If equations disappear, check for
`hide_latex = true` under `[content]` in an older configuration.

### Images

Images render with the terminal's graphics protocol (kitty, iTerm2 or Sixel),
and as half blocks where there isn't one. Press `Enter` on a focused animated GIF
to play it full screen. A still image opens the gallery. Use `:gallery` to
browse either kind, watch animated previews and zoom into the original image.
On Linux and macOS with the default features, Mermaid diagrams render as images too, in the theme's light or dark colors, and
scroll with the text. `--no-images` or `images.enabled = false` turns
images off. An image that isn't drawn is named by its alt text where it stands,
and a Mermaid diagram that isn't drawn shows its source.

For example, this Mermaid flowchart shows how treemd displays a diagram.

```mermaid
flowchart LR
    A[Mermaid block] --> B{Rendering enabled?}
    B -->|Yes| C[Diagram]
    B -->|No| D[Source code]
```

treemd also recognizes inline HTML `<img src="…" alt="…">` tags and images
in simple containers such as `<p align="center">`. On Unix builds with the
`mermaid` feature, treemd renders self-contained SVG files up to 2 MiB.
The renderer ignores nested image references.

**Remote images are off by default.** To load absolute HTTP and HTTPS image
URLs, set `fetch_remote = true` under `[images]` in your configuration.
This allows documents you view, including local and piped Markdown, to
contact image hosts when you open a section. Use `--no-images` to disable
all image loading for a run. CLI queries never fetch embedded images.

The TUI attempts each URL once, up to 64 distinct URLs per session. It
downloads at most two images at a time, limits each response to 20 MiB,
and keeps up to 64 MiB in temporary files until exit. Unavailable images
keep their alt text. Relative image paths in remote documents stay disabled.

## Themes

![Nine of treemd's themes, six dark and three light](../assets/themes.png)

Press `t` to preview every theme on the open document; `Enter` keeps one. Or
set one by name in the config or with `--theme`:

| Dark | Light | Other |
|------|-------|-------|
| `OceanDark` (default), `Nord`, `Dracula`, `Solarized`, `Monokai`, `Gruvbox`, `TokyoNight`, `CatppuccinMocha`, `OneDark`, `RosePine`, `Kanagawa`, `Everforest`, `GitHubDark` | `CatppuccinLatte`, `SolarizedLight`, `GitHubLight` | `Terminal`: your terminal's own background and 16 colors |

Code blocks follow the UI theme unless `code_theme` names one.

### Following the terminal's background

Set `theme = "auto"` (or run with `--theme auto`) and treemd asks the terminal
for its background color at startup, then uses `theme_light` on a light
background and `theme_dark` on a dark one. The defaults are `GitHubLight` and
`OceanDark`:

```toml
[ui]
theme = "auto"
theme_light = "SolarizedLight"
theme_dark = "Nord"
```

It is off unless you set it. When the terminal does not answer, treemd uses
`theme_dark`: that happens when output is not a terminal, with `TERM=dumb`, in
GNU screen, and over a slow connection (the question is dropped after half a
second, so a terminal that never replies delays startup by that much). Most
terminals answer, and a piped document (`cat doc.md | treemd`) works. Whether
tmux does depends on its version. The answer is read once at startup, so
changing your terminal's light or dark mode while treemd runs does not change
its theme.

Choosing a theme with `t` saves that theme in place of `auto`. Set it back to
`auto` to follow the terminal again.

With [`NO_COLOR`](https://no-color.org) set, or `--color-mode none`, treemd
draws without color: the selection, chips and current match in reverse video,
other matches underlined.

Any color can be overridden, see [Custom colors](#custom-colors).

## The CLI

Any of these flags prints and exits instead of opening the TUI:

```bash
treemd -l README.md                 # every heading
treemd -l --filter install README.md  # headings containing "install", any case
treemd -l -L 2 README.md            # only ## headings
treemd --tree README.md             # the headings as a tree
treemd -l -n README.md              # each with its [start-end] line range
treemd -s "Install" README.md       # one section, heading included
treemd --at-line 120 README.md      # the heading that line 120 is under
treemd --count README.md            # headings per level
treemd -l -o json README.md         # the whole document as JSON
```

`-s` takes a heading's full text, in any case. When several headings share
it, `-s` prints the first and names the others' lines on stderr. The line ranges from `-n` make
treemd a good first step for an LLM or a script reading a large file: list the
headings, then read only the lines of the section that matters.

For AI coding agents, [`skills/treemd`](../skills/treemd/SKILL.md) is a ready-made
skill that teaches an agent to survey a document with treemd before reading it.

## Queries

`-q` runs a query in a [jq](https://jqlang.github.io/jq/)-like language over
the document's elements. [docs/QUERY_LANGUAGE.md](QUERY_LANGUAGE.md) is
the full reference, and `treemd --query-help` the short one.

```bash
treemd -q '.h2' doc.md                          # every level-2 heading
treemd -q '.h2[Install]' doc.md                 # whose text contains "Install"
treemd -q '.h2["Installation"]' doc.md          # whose whole text is "Installation"
treemd -q '.h2[-1]' doc.md                      # the last one
treemd -q '.code[rust]' doc.md                  # Rust code blocks
treemd -q '.h2[Install] | .code' doc.md         # code inside one section
treemd -q '.h1 > .h2' doc.md                    # direct children
treemd -q '.link | url' doc.md                  # every link target
treemd -q '.h[/Chapter \d+/]' doc.md            # headings matching a regex
treemd -q '.h1[0] | children | text' doc.md     # the headings directly under one
treemd -q '.fm.title' doc.md                    # a front matter field, YAML or TOML
treemd -q '.h | select(contains("API")) | text' doc.md
treemd -q '. | stats' doc.md                    # counts of everything
```

Selectors are `.h`, `.h1` to `.h6`, `.code`, `.link`, `.img`, `.table`,
`.list`, `.blockquote` and more. Functions like `count`, `first`, `sort_by` and
`join` see everything a selector returns at once, and a selector piped from a
heading looks only inside that heading's section. A filter between slashes is
a regex, and `parent`, `children`, `siblings`, `next`, `prev` and
`descendants` walk the outline from a heading.

`--query-output` picks `plain` (the default), `json`, `json-pretty`, `jsonl`,
`json-v1`, `md` or `tree`. Both `json` and `json-pretty` return an array,
including `[]` for no matches. `jsonl` prints one value per line. Use
`json-v1` for a versioned envelope and `--query-report` for statistics and
query errors on stderr. See the [automation contract](operations.md#automation).

Body selectors skip leading YAML and TOML metadata. Query it with
`.frontmatter`.

A query that matches nothing exits 0, as in jq; add `-e` to exit 1 instead. A
query that doesn't parse exits 3, and one that fails while running, such as
`"a" - 1`, exits 5.

## Remote and piped documents

To lower the input limit, set `TREEMD_MAX_INPUT_BYTES` to a positive number
of bytes up to 104857600. Remote documents also have a 10 MiB ceiling.

```sh
treemd https://example.com/guide.md   # any markdown URL
treemd github:owner/repo              # a repository's README
curl -s https://example.com/doc.md | treemd -q '.h2'
cat notes.md | treemd                 # the TUI reads a pipe too
treemd - < notes.md                   # so does `-`
```

A piped document could come from anywhere, so its links and images stay inside
the working directory, and it loads no image by absolute path. A document opened
by URL reaches nothing on this machine at all. To treat piped documents like
local files:

```toml
[security]
trust_piped_documents = true
```

## Configuration

treemd reads a TOML file, and writes it when you change the theme or the outline
width in the TUI, keeping your comments:

| Platform | Location |
|----------|----------|
| Linux | `~/.config/treemd/config.toml` |
| macOS | `~/.config/treemd/config.toml` if it exists, otherwise `~/Library/Application Support/treemd/config.toml` |
| Windows | `%APPDATA%\treemd\config.toml` |

Example configuration with the default settings and an optional editor override

```toml
[session]
remember_position = false     # restore heading, scroll, folds and bookmark
recovery = false              # keep a local Markdown draft during table edits

[ui]
theme = "OceanDark"             # see Themes; "auto" follows the terminal's background
theme_light = "GitHubLight"     # the theme "auto" picks on a light background
theme_dark = "OceanDark"        # ... on a dark one, or when the terminal does not say
code_theme = "auto"             # follows the theme; or a syntect theme name
outline_width = 30              # percent of the screen, 10 to 80
outline_heading_markers = true  # the # markers in the outline
outline_popup = false           # the outline as a popup over the whole document
tree_style = "compact"          # "compact" or "spaced", for --tree

[terminal]
color_mode = "auto"             # "auto", "rgb", "256" or "none"

[content]
hide_frontmatter = true         # hide YAML (or TOML) frontmatter
hide_latex = false              # true enables the legacy LaTeX stripping filter
latex_aggressive = true         # also drop each line starting with \, outside code
code_fences = "full"            # "full", "label" or "none"
slug_style = "treemd"           # "treemd" or "github"

[images]
enabled = true
fetch_remote = false

[editor]
# editor = "nvim"                 # instead of $VISUAL / $EDITOR
# editor_kind = "VsCode"        # or name the editor's kind, to find it on PATH
# args = ["--noplugin"]         # extra arguments, after the file and line

[security]
trust_piped_documents = false
```

A value treemd can't read, or a keybinding that names an unknown key, action or
mode, is skipped and reported in the status bar; the rest of the file still
applies.

To override any of these for one run:

```bash
treemd --theme Dracula README.md
treemd --color-mode 256 README.md
treemd --no-images README.md
```

### Code blocks

treemd 0.14 adds [two-face](https://crates.io/crates/two-face) grammars,
including Verilog (`verilog`, `v`) and SystemVerilog (`systemverilog`, `sv`).
Unknown languages fall back to plain text.

`code_fences` sets how a fenced block is marked: `full` shows both fence rows as
written, `label` a dim language name above the block, and `none` nothing. The
rows are removed, not blanked, so they take no space.

The block background comes from the code theme, so it agrees with the syntax
colors. To set your own or turn it off:

```toml
[theme]
code_block_bg = { rgb = [40, 40, 50] }
# code_block_bg = "none"
```

`code_theme` takes `auto` or a built-in syntect theme: `base16-ocean.dark`,
`base16-ocean.light`, `base16-eighties.dark`, `base16-mocha.dark`,
`InspiredGitHub`, `Solarized (dark)` or `Solarized (light)`. For any other, put
its `.tmTheme` file in a `code-themes` directory next to `config.toml` and use
the file name without the extension.

### Narrow tables

Tables use the explorer layout at every width. When columns extend past the
right edge, select a cell and move with ← and →. The first column stays
pinned when space permits. Press `z` to use the full terminal width.
Existing `narrow_tables` settings are accepted and have no effect.

### Heading anchors

`slug_style` decides how a heading becomes an anchor: the one `Y` copies, the
`id` and `slug` in `-l -o json`, and `.slug` and `slugify` in queries. `treemd`,
the default, drops `_` and gives repeated headings the same anchor. `github`
makes them the way github.com does: `snake_case` keeps its `_`, and the second
`## Setup` is `#setup-1`. Following a link finds the heading by either kind of
anchor.

### Custom colors

Override any color of the theme you're using. A color is a name (`"Cyan"`,
`"DarkGray"`), a hex color (`"#ff8800"`, or `"#f80"`), `{ rgb = [255, 128, 0] }`,
or `{ indexed = 235 }` from the 256 palette. A value that is none of these is
reported when treemd starts, and the theme's own color is used.

```toml
[ui]
theme = "Nord"

[theme]
background = "#19192d"
heading_1 = { rgb = [120, 200, 255] }
heading_2 = "LightBlue"
border_focused = "Cyan"
search_match_bg = { rgb = [100, 100, 50] }
```

<details>
<summary><strong>Every color field</strong></summary>

| Area | Fields |
|------|--------|
| Text | `background`, `foreground`, `bold_fg`, `italic_fg`, `list_bullet` |
| Headings | `heading_1` to `heading_5` |
| Borders and selection | `border_focused`, `border_unfocused`, `selection_bg`, `selection_fg`, `selection_indicator_fg`, `selection_indicator_bg`, `scrollbar_fg` |
| Bars | `title_bar_fg`, `status_bar_bg`, `status_bar_fg`, `footer_bg` |
| Code | `inline_code_fg`, `inline_code_bg`, `code_fence`, `code_block_bg` |
| Quotes, callouts and tables | `blockquote_border`, `blockquote_fg`, `warning_fg`, `table_border` |
| Links | `link_fg`, `link_selected_bg`, `link_selected_fg` |
| Search | `search_match_bg`, `search_match_fg`, `search_current_bg`, `search_current_fg` |
| Help and popups | `help_key_bg`, `help_key_fg`, `help_desc_fg` |

</details>

### Keybindings

Bind keys to actions by mode. Sequences like `g g` work. Table navigation
uses `InteractiveTable` in both layouts. Filtering and the other section tools
use `CommandPalette` bindings for movement, confirmation, completion (`Tab`)
and closing. Their horizontal arrows, block switching with `PgUp` and
`PgDn`, and the diff viewer’s `Ctrl+S` shortcut are fixed.

```toml
[keybindings.Normal]
"Ctrl+n" = "Next"
"Ctrl+p" = "Previous"
"g g" = "First"

[keybindings.Interactive]
"x" = "InteractiveActivate"

[keybindings.Search]
"Ctrl+n" = "NextMatch"
```

Widget focus keeps the `Interactive` and `InteractiveTable` configuration names.
The modes are `Normal`, `Help`, `ThemePicker`, `Interactive`, `TextSelection`,
`InteractiveTable`, `LinkFollow`, `LinkSearch`, `Search`, `DocSearch`,
`CommandPalette`, `ConfirmDialog`, `CellEdit`, `FilePicker`, `FileSearch` and
`ImageViewer`. The defaults in
[`src/keybindings/defaults.rs`](../src/keybindings/defaults.rs) name every action.

## Release binaries

| Platform | Archive |
|----------|---------|
| Linux x86_64 | `treemd-x86_64-unknown-linux-gnu.tar.gz` |
| Linux x86_64, static (musl, Alpine) | `treemd-x86_64-unknown-linux-musl.tar.gz` |
| Linux ARM64 | `treemd-aarch64-unknown-linux-gnu.tar.gz` |
| Linux ARM64, static (musl, Alpine) | `treemd-aarch64-unknown-linux-musl.tar.gz` |
| macOS x86_64 | `treemd-x86_64-apple-darwin.tar.gz` |
| macOS ARM64 (Apple Silicon) | `treemd-aarch64-apple-darwin.tar.gz` |
| Windows x86_64 | `treemd-x86_64-pc-windows-msvc.exe.zip` |

Each archive holds the binary and `LICENSE`, and the `.tar.gz` archives the man
page too. The glibc builds need glibc 2.28 or newer (RHEL 8, Debian 10, Ubuntu
18.10); the musl builds need no glibc. The macOS binaries are signed with a
Developer ID and notarized by Apple.

`SHA256SUMS` lists every archive's hash, and each archive has a signed build
provenance attestation showing it was built by this repository's release
workflow from the tagged commit:

```bash
sha256sum --check --ignore-missing SHA256SUMS
gh attestation verify treemd-x86_64-unknown-linux-gnu.tar.gz --repo Epistates/treemd
```

The archives are reproducible: the same binaries packaged by
[`scripts/package-release.sh`](../scripts/package-release.sh) with the same tar,
gzip and zip give byte-identical archives.
[`.github/workflows/release.yml`](../.github/workflows/release.yml) shows how each
target is built.
