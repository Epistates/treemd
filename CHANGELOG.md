# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.16.0] - 2027-01-01

### Changed

- Building treemd from source now requires Rust 1.95 or newer. Updated `turbovault-parser` to 6 and `notify` to 9.
- Ordered lists display their starting numbers. The `--list -o json` output now includes list `start` values, task markers in `task_status`, and structured footnote references and definitions.

### Added

- Render GitHub inline and display math offline, including `math` fences ([#134](https://github.com/Epistates/treemd/issues/134)). Display equations stack fractions and sum limits, align matrices, and switch to compact notation in narrow panes. Focus an equation and press `y` to copy its LaTeX. The older `hide_latex` filter now defaults to false.
- Copy through the terminal with OSC 52 over SSH or when the system clipboard is unavailable. Thanks to Kito Cheng ([#136](https://github.com/Epistates/treemd/pull/136)).

## [0.15.0] - 2026-12-21

### Changed

- Use `Tab` and `Shift+Tab` to move between document widgets, `Enter` to activate one and `Esc` to return to reading. Pane switching moves to `F6`. Existing `Interactive` and `InteractiveTable` keybinding sections still load.
- Tables open in the explorer layout directly in the document. Narrow panes scroll across columns and keep the first column visible when space permits. The legacy `narrow_tables` setting is ignored.
- Click code to inspect it, a still image to browse the gallery or an animated GIF to play it full screen. Press `y` on a focused code block to copy it directly.
- The Rust TUI API replaces `AppMode::Interactive` with `AppMode::Focused` and removes the separate table cursor and navigation methods on `InteractiveState`. Use `App::activate_interactive_element` and `App::execute_action` to operate the explorer.
- Mermaid diagrams use resvg 0.51 and preserve the original color of translucent pixels.

### Added

- Click a header to sort, use `/` to filter and press `z` to switch between inline and expanded tables with the same selection. Edit cells with `Enter` and headers with `H`. The `:table` command opens the expanded layout.
- Drag in the code inspector to copy a snippet or drag down the line numbers for whole lines. Extend selections with Shift and the arrow keys. Open the inspector with `:code`.
- Review pending table edits with `:diff` before saving. Clicking outside a table cancels only the current draft and leaves applied changes pending.
- Browse thumbnails with `:gallery`, preview links with `:inspect` and revisit headings with clickable breadcrumbs or `:history`.
- Track completion with `:tasks`. Pressing `Enter` toggles and immediately saves the selected task. Pending table edits stay in memory. Use `:todo` to filter the outline.
- Open `:map` to compare section lengths, filter headings and jump through folds. Preview tql expressions with `:query` and copy the output or a shell command.
- Click the filename to open the file picker. Preview headings and source line numbers or browse a folder’s contents before opening it.
- Find search matches on the section scrollbar and see command examples and configured shortcuts in the palette.
- The reader recognizes inline HTML images and images in simple HTML containers. Unix builds with default features can also display self-contained SVGs.
- Set `fetch_remote = true` under `[images]` to load absolute HTTP and HTTPS image URLs. Downloads are off by default. See the [image settings and limits](docs/reference.md#images).

Thanks to [Kito Cheng](https://github.com/kito-cheng) for contributing remote image loading and HTML `<img>` support in [#127](https://github.com/Epistates/treemd/pull/127).

### Fixed

- Linked image badges show their label once. The image icon and the link text remain separate click targets.
- The gallery plays animated previews and zooms the source image. GIF playback starts while treemd reads the timing headers. All terminals, including iTerm2, receive one frame at a time. You can pause or close the viewer during loading.
- Tables in expanded `<details>` sections support navigation, copying and edits to the correct source rows.

## [0.14.0] - 2026-12-20

### Added

- Fenced code blocks now use the extended two-face syntax set, including SystemVerilog (`systemverilog`, `sv`) and Verilog (`verilog`, `v`). [#126](https://github.com/Epistates/treemd/issues/126)
- The README now includes a terminal walkthrough and links to a [reference guide](docs/reference.md) for keyboard shortcuts, queries, and configuration.

### Changed

- **Narrow tables stack automatically.** When the pane is too narrow for a readable grid, each row becomes a block of `Header: value` lines. Click a cell to select it, or use `j` and `k` to move between rows and `h` and `l` to move between cells in table mode. To keep the grid at every width, set `narrow_tables = "grid"` under `[content]`.

### Fixed

- If a syntax grammar fails to parse a line, treemd displays the original line as plain text.

## [0.13.0] - 2026-12-12

Text can now be selected and copied with the mouse or the keyboard, edits are safer when another program changes the file, and scripts get a versioned JSON contract. Two opt-in settings keep your place in a document and a recovery copy of unsaved table edits. Query selectors no longer see links in front matter, which is under Changed.

### Added

- **Text can be selected and copied.** Drag across the content: the selection is clipped to the pane, scrolls while the pointer is held past its top or bottom, and is copied when the button is released. `v` and `V` do the same from the keyboard, character by character or whole line at a time, with `h`/`j`/`k`/`l` or the arrows, `0`/`$`, `g`/`G`, `Ctrl+d`/`Ctrl+u`, `o` to swap the ends, `y` or `Enter` to copy, and `Esc` to clear. In interactive mode the selection starts on the current element, and neither a code block's fences nor the `→` marking the element are copied. It stays highlighted after copying, to adjust and copy again; `y` in Normal or Interactive mode copies it before the section or element. Wrapped rows are joined without a newline, and a code block's background padding is never copied
- **`:saveas PATH` writes the document as it is in treemd to a new file**, and refuses one that exists. When a save is refused because the file changed on disk, this keeps your edits: save them aside, undo them with `:u`, and `:reload` to read the other change
- **`:reload` reads the file again** when no edits are pending
- **Your place in a document can be kept between runs.** With `remember_position = true` under `[session]`, treemd reopens a file at the heading, scroll position, folds and bookmark you left, as long as the file has not changed since. Off by default
- **Unsaved table edits can be kept in a recovery copy.** With `recovery = true` under `[session]`, each accepted table edit is written to a plain Markdown draft in treemd's state directory, removed once the edits are saved, undone or discarded. treemd never replays a draft by itself. Off by default. [Storage and recovery](docs/operations.md) says where the files go
- **`--query-output json-v1`** prints `{"version":1,"results":[...]}`, a shape that will not change without a new version number. **`--query-report`** prints one JSON line on stderr with the exit code, input size, time taken and result count, or the error. A missing file and `-e` with no match both exit 1; the report says which it was. The [automation contract](docs/operations.md#automation) describes both
- **`TREEMD_MAX_INPUT_BYTES` lowers the 100 MiB document limit**, for files, stdin, remote documents and saves. A value that is 0, too large or not a number is an error rather than ignored
- **A bare `treemd` starts on the document you mean.** With one markdown file in the directory it opens it directly, as its real path, so links, images, reloads and saves work as they do for `treemd notes.md`; with output piped, it prints that file. With several, the picker opens with README selected, in any case and with any markdown extension, rather than whichever name sorts first
- **`0` goes to the first item**, in Normal and Interactive modes, as in vim. After a count it is another digit, so `10j` still works

### Changed

- **Query selectors skip front matter.** A link written in YAML or TOML front matter was returned by `.link` and counted by `stats`. Selectors now read only the body; query the metadata with `.frontmatter`
- **Saving takes a lock and checks that the file is the one treemd read.** treemd already refused to save over a file changed on disk. It now also refuses when the file was replaced by another (an editor that saves by renaming), or while another program holds a lock on it, and it checks the file in bounded memory instead of reading it whole. On a filesystem without locks the checks still run. A refused save says to use `:saveas`
- **The todo filter ends with its document.** Another file opens unfiltered, as it opens unfolded, and a reload that leaves no open task turns the filter off rather than show an empty outline

### Fixed

- **A checkbox save writes only the checkbox.** With table edits buffered, ticking a task saved them too, without being asked, and cleared their undo. The file now gets only the checkbox; the table edits stay pending, and the in-memory document keeps both. Ticking a section's last open task no longer restores the old section's scroll or element index into whatever section took its row
- **A document that opens with a rule is not front matter.** A `---` line, a blank line and a later `---`, as a Marp slide deck starts, hid everything between the two rules. As in CommonMark's front matter extension, a block whose first line is blank, or is its end, is two rules
- **A save keeps the file's extended attributes, group and owner.** Finder tags, a quarantine flag or a Linux ACL were lost on every checkbox tick or `:w`, and a document owned by someone else changed hands. When the new file cannot carry them, the save writes in place, as it already did for a hard-linked file
- **A setting treemd does not know is named.** A misspelled key or section in the config file was skipped without a word, so the setting it meant kept its default. Each one is now a config warning, on stderr and in the TUI
- **Following a link to a file that does not exist yet cannot overwrite one created meanwhile.** The new file is written whole and only if the name is still free
- **The todo filter sees the tasks the parser sees.** A headingless task list had no overview row; a `#` inside a fence ended the preamble early; and task-looking lines in code or a `<details>` block counted. When no open task remains, the filter turns itself off. Finding tasks and their ancestors is linear, rather than rescanning every ancestor's section
- **The file picker's selection is a row of the filtered list.** With a query retained, the current file's index in the full list was used as the filtered row, so Enter opened a different file
- **A half-entered key sequence does not survive a mode change.** A custom `x g` binding begun in one mode and finished in another acted in the new mode; the mouse can change modes between keys too
- **A finished mermaid diagram from an old theme cannot satisfy the new theme's request.** A theme change keeps the source and width; the old result removed the new pending marker and was cached in its place, so the diagram kept the old colors
- **A narrow outline keeps room for the heading text.** Deep indentation is capped and the `#` markers are dropped before the text is, and a heading too long for the pane ends in `…` rather than being cut off. The status bar shortens the section path from the left, and the command palette leaves out an alias that would be cut off

### Performance

- **Large documents use less memory and time.** Section bodies share the document's text instead of copying it, query indexes are built only when a query needs them, the parser reuses the file's buffer, and an edit that leaves the headings as they were refreshes the outline in place
- **The outline draws only its visible rows**, rather than building a row for every heading on each frame

### Documentation

- **The README covers text selection, bare `treemd`, `:saveas`, `:reload` and the `[session]` settings**, and lists `TextSelection` among the keybinding modes
- **[Storage and recovery](docs/operations.md)** explains how saves are checked, what recovery keeps and where, and the automation contract for `json-v1` and `--query-report`

### Rust API changes

- Custom query functions now use `ctx.links()` and `ctx.frontmatter()`. Document text uses `Arc<str>` in query values. Heading content and Markdown are shared ranges that dereference to `str`; use `.to_string()` for an owned copy. Exhaustive matches on `OutputFormat` need the new `JsonV1` variant
- The TUI checks watcher events against the saved revision. The `App::suppress_file_watch` flag was removed

### Internal

- **The render caches no longer depend on hash iteration order.** `Pictures::key` sorted references to hash; it now combines per-entry hashes commutatively. `InteractiveState::render_state_key` replaces formatting a `HashMap` with `Debug`, which allocated and could change with iteration order. Content identity is separate from the selected element's marker, so entering interactive mode does not invalidate a selection
- **Heading identities are cached with the document**, rebuilt only when it is replaced, and the todo filter propagates ancestors over disjoint body ranges
- **CI drives the built program in a pseudo-terminal and holds a memory budget**, and a weekly job fuzzes the parser, measures branch coverage and records benchmarks. `just runtime-check`, `just fuzz`, `just coverage` and `just bench` run them locally
- **Dependencies:** ratatui-image 12, turbovault-parser 4.2.1, serde_json 1.0.157 for RUSTSEC-2026-0649, serde 1.0.228 in place of the yanked 1.0.229, and a refreshed lockfile

## [0.12.0] - 2026-11-29

The mouse now reaches everything the keys do, the query language gains what its guide listed as not yet there, and an audit of the whole program fixed what it found. The fixes that change what is written to a file are first under Fixed. Some change behavior, queries among them, and are under Changed.

### Added

- **Everything the keys act on can be clicked.** A click selects what is under it, and a second click is Enter: a link is followed, an image opens, a code block is copied, a table cell is edited, a row of the link picker, the file picker, the command palette or the theme picker is opened. A click on a table cell selects that cell, where the keys have to walk to it. `Ctrl`+click, or `Alt`+click, selects and opens at once. Because the first click only selects, a stray one changes nothing, including the click that focuses a tmux pane, which tmux passes on
- **Controls act on the first click.** A task's box ticks it, from reading mode and without leaving it. The arrow beside a heading folds it, and a `<details>` summary opens it. A key hint in the footer does what its key does, and an answer in a dialog gives it. A click beside a popup closes it; a dialog and the cell editor stay until they are answered
- **Scrollbars and the border between the panes can be dragged.** The border resizes the outline to any width, for the session; `:sw` saves it
- **The status bar shows where a link goes** while the pointer is over it, and for a selected link in interactive mode, which showed only its text
- **Colors can be written as hex** in `[theme]`: `"#ff8800"`, or `"#f80"`. Written so, a color was taken for a name nobody knew and dropped without a word
- **TOML front matter**, between two `+++` lines as Hugo and Zola write it, is front matter. Each `# comment` in it was listed as a heading of the document, and the block was shown as text where YAML's is hidden
- **Regex filters in brackets.** `.h[/Chapter \d+/]` and `.code[/^(js|ts)$/]` select by pattern. A regex minds case, as `matches` does, and is tried on a code block's language and on any other element's text. An invalid pattern is a parse error
- **Outline functions: `parent`, `children`, `siblings`, `next`, `prev` and `descendants`.** Each walks the outline from a heading and yields headings as a stream, so `.h1[0] | children | count` counts them and `.h3 | parent | text` needs no null check. On the document, `children` are the top-level headings. The `.children` and `.parent` properties are unchanged
- **`{level, text}` is short for `{level: .level, text: .text}`**, as in jq. It failed with `Expected ':', found ','`
- **A comma inside parentheses yields each side in turn**: `(.h1, .h2) | text`, and `(.h1, .h2) > .code`. It failed with `Expected ')', found ','`
- **A property can be read by its bare name after a pipe**: `.img | alt`, `.h | level`, `.fm | title`. A function of the same name still comes first, and a name that is neither is still `Unknown function`
- **Queries read TOML front matter.** `.fm.title` on a Hugo or Zola post was nothing; dates read as they are written
- **`-l -o json` has what comes before the first heading**, under `document.preamble`, and names the file it read in `metadata.source`, which was always null. The output is called the whole document and was built from the headings alone, so an introduction appeared nowhere in it and a document of no headings came out empty. Nothing else in the output changes, and `preamble` is left out when there is nothing before the first heading

### Changed

- **`treemd -` is a piped document.** It reads stdin, but was known by the path `-`, a file like any other, so `curl ... | treemd -` could load an image by absolute path and follow links across the git repository, neither of which a piped document may do. `security.trust_piped_documents = true` allows both, as it does for `curl ... | treemd`
- **A link with any scheme is external.** Only lower-case `http://` and `https://` were. `HTTP://example.com`, `ftp:`, `mailto:` and `//host/file` were relative files, so `.link[external]` missed them and following one looked for a file of that name. Only web links are opened, as before; the rest are copied
- **`treemd` with no file opens the picker on a directory of folders.** It looked only for files named `.md` or `.markdown`, in that case, so a project whose documents are all under `docs/` was "no markdown files", as was a directory holding `README.MD`, though `treemd .` opened the picker on both
- **`--query-output` needs `-q`.** Without one it printed the document and exited 0
- **Operators, `if` and `not` use every value of an operand**, as in jq: one result for each combination of values. `.h2.text + "!"` printed one line however many h2s there were, and `select(.children[].text == "Usage")` tested only the first child. A script that relied on the first value should ask for it: `.h2[0].text`. `a // b` over several values is every truthy value of `a`, or failing any, the values of `b`
- **A bare filter that starts and ends with a slash is a regex.** `.h[/api/]` matched headings containing the text `/api/`, and now matches the regex `api`. Use `.h | select(contains("/api/"))` for the old meaning
- **Bare filters that failed to parse now run as text filters.** `.h[Tips, Tricks]`, `.h[What's New]`, `.h[FAQ (new)]` and `.h[Array[T]]` were parse errors, exit 3, and so was anything else with `,`, `(`, `'`, `|` or `"` in it
- **Runtime errors are several lines on stderr.** They show the query with the failing part underlined, as parse errors do, on the right line of a multi-line query. The first line and the exit code are unchanged
- **Queries have two limits.** A chain of more than about 4000 operators or `elif` branches is refused with `Expression nesting too deep`, and a value nested more than 256 arrays or objects deep is an error
- **Arrays compare item by item**, so numbers inside them get the rounding tolerance `==` gives two numbers: `[0.1 + 0.2] == [0.3]` is `true`. On an object, a key named `fm`, `frontmatter`, `meta` or `yaml` that holds an array gives `null` for an index past its end, as every other key does
- **An unknown `tree_style` draws the compact tree, the default.** It drew the spaced one. `outline_width` is held between 10 and 80; past 100 it took more than the screen
- **The wheel scrolls the text in interactive mode.** It moved the selection from element to element, as the arrow keys do there, so there was no way to read on with the mouse
- **Going back to a file reads it again.** The history held each document as it was when it was left, so edits made since were missing and a save from there was refused as a change made on disk. A piped or fetched document, which cannot be read again, is kept. Folds, the bookmark and the place links may lead belong to the document, and no longer follow to the next one, where they folded and marked any heading of the same name
- **A cancelled dialog goes back to the mode it was opened over.** Every dialog closed to reading mode, so cancelling the quit prompt from a table left the table's cursor set under a mode that could not move it, and cancelling over the link picker threw the picker away
- **The command palette no longer binds `j` and `k`.** Letters are typed into its query before any binding is looked up, so they never moved the selection

### Fixed

- **Ticking a task ticks that task.** It was found in the file by its text, among every line that looked like a task, so one with the same words in a nested item or a `<details>` block was ticked in its place, and the status said saved. A task whose text the match could not reproduce (a wikilink, inline HTML, bare asterisks) was "not found". A task is found by its place, as the parser reads the section, and nothing is written unless both readings of the section agree
- **A cell edit goes to the table that was selected.** A table inside a `<details>` block was counted as a table of the section, so an edit to the table after it was written into the one inside
- **A cell that changed while it was being edited is not overwritten.** A reload under the cell editor moved the edit to whatever cell had taken its row and column. A change on disk now waits for the editor to close
- **Undo always undoes.** It found a cell again by its table, row and column, which failed once the edit itself had changed what the parser made of the table. The edit was dropped from the list with its text still in the document, where the next save wrote it
- **A heading keeps a trailing `{...}` that is text.** `## GET /users/{id}` was listed as `GET /users/` and `-s 'GET /users/{id}'` found nothing; `## JSON {"a": 1}` was `JSON`. The parser reads any such block as heading attributes. It is attributes only when it is `#id`, `.class` and `key=value`
- **`select` no longer keeps everything whose condition yields two or more values.** `.h | select(.code | .lang == "python")` kept every heading with two code blocks under it, whatever their languages. The input is kept when any value of the condition is truthy, and `any` and `all` read a condition the same way
- **`>` before a property is a comparison wherever it stands.** `select(3 > .level and .level > 1)` matched every heading, and `select(.level > 1 and 3 > .level)` and `select(not 2 > .level)` matched none, because `>` before a `.` bound looser than `and`, `or`, `==` and `not`
- **A second index applies to the result of the first.** `.h2[1:][0]` was `.h2[0]`
- **A stage that starts with a collection function takes the whole stream, whatever follows the function.** `.h | first.text` and `.h | sort_by(.level)[0]` printed every heading, and `.h | if count > 3 then "big" else "small" end` answered once per heading
- **A very long query ends in an error, not a crash.** 60,000 `elif` branches, or a pipeline that nested a value 50,000 levels deep, overflowed the stack and aborted. A sum of 300 terms failed with `Expression nesting too deep`; chains of about 4000 operators now work
- **A section finds an image written by reference.** `.h2[Tips] | .img` found nothing where `.img` found `![logo][logo-ref]`, when the definition of `logo-ref` sat under another heading
- **Objects are equal whatever order their keys were written in.** `{a: 1, b: 2} == {b: 2, a: 1}` was `false`, and `unique` kept both
- **`and`, `or` and `//` skip a right side that cannot matter.** `false and (1 / 0)` failed with `Division by zero`
- **`[]` runs through the values of an object.** `{a: 1, b: 2} | .[]` and `.fm[]` handed the object back whole
- **Array subtraction and `matches` are fast.** `[.h] - [.h2]` took 7 seconds at 2,500 headings and 25 at 5,000, and `select(matches(...))` over 20,000 headings took 7; each takes a tenth of a second or less
- **A function registered over `any`, `all`, `sort_by` or `group_by` is called**, and the alias `group` works. It failed with `Property 'level' not found on array`
- **One bad value in the config costs that value.** The file was read all at once, so `slug_style = "GitHub"`, or a number where a name belongs, lost every setting in it and every keybinding to the defaults. A theme, a tree style, a color mode or a color that names nothing is reported, where it was silently taken for a default. Values that are one of a few words are read in any case
- **Code keeps its lines in a document with LaTeX.** With `latex_aggressive`, which is on by default, every line of a fenced block that started with a backslash and a letter was deleted: a Windows path, a regex, LaTeX shown as code. The README and the option's own comment said its default was off; they now say on
- **The link picker no longer panics on going up to a parent section.** It kept the child's list of links over the parent's: a parent with fewer links indexed past the end, and one with more listed only the first few
- **With the outline as a popup, the text on screen is the whole document's.** A heading left selected once the popup closed, by the todo filter, a link or a bookmark, put tasks outside it "not found", counted tables from the wrong line and brought front matter out of hiding
- **A link to a heading and a bookmark work with the outline as a popup.** They selected the heading, which with the popup closed moved nothing. Filtering the outline opens the popup, where it filtered a list nobody could see
- **The outline popup goes to the right heading past one in a quote.** The headings drawn were counted off against the document's, but a heading in a quote is not drawn as one, so every later heading was taken for the one before. In the raw view every jump went to the top
- **An applied outline filter stays applied.** Folding a match, the todo filter or a reload put the whole outline back under a search bar that still said filtered, where `n` cycled every heading and `q` cleared the search instead of quitting
- **A reload keeps the view where it was.** The scroll was restored against the number of lines in the source, so in a section of long paragraphs the view jumped up, to the top when the paragraphs were few. The same after an edit and on going back to a file
- **A search follows the section on screen.** The matches were found once, as the query was typed. After the selection moved to another heading, a reload, or a new width that wrapped a table differently, `n` went to where a match had been before and the count was the old one
- **A terminal too narrow for the outline gives the keys to the text.** Under 60 columns they still moved through the outline, unseen, changing section where the text should scroll
- **Creating a file a link named, with edits unsaved, still asks about them.** The question was closed unanswered and the status said the file was opened
- **A search no longer ends in an interactive mode left long before.** One opened from interactive mode goes back to it on `Esc`, and that was remembered after the search had moved on to the outline's filter
- **`-s` says when several headings share the name**, with their lines; it reaches only the first. A heading in a quote came out with every line quoted but the first
- **A picture that is not drawn takes no room.** Rows were reserved for every image and every mermaid block, drawn or not. A badge fetched from the web, or any image with `--no-images` or in a terminal without graphics, left thirteen blank rows under its paragraph and nothing to say what it was; a mermaid block left its header and up to a hundred and twenty, with its source nowhere to be read. An image that is not drawn is named by its alt text on the line it is written in, and a mermaid block that is not drawn, or could not be, is shown as its source. A diagram that fails says why in the status bar
- **An image is drawn under its paragraph, not over it.** It was placed from the first row of the paragraph's text, so under a paragraph that wrapped it covered every row but the first
- **A mermaid block in a list item or a `<details>` block is no longer painted over the text after it.** It is drawn as code there, but was measured as a diagram, twenty-five rows and more where four were drawn
- **A quote inside a list item, a `<details>` block or another quote is drawn once.** Its text showed twice, and what followed sat a row low
- **A table's widest code cell is not wrapped.** The backticks around inline code are not drawn, and wrapping counted them, so in every column the widest code cell broke: `--verbose` came out as `--verbos` and `e`, neither styled as code
- **The view follows the cursor down a table.** In a table taller than the screen the cursor walked off the bottom, the view having followed the table as a whole
- **A 256-color terminal is sent only its 256 colors.** The text on a chip, on the pointer beside a selection and on the current search match was chosen in 24-bit color whatever the terminal
- **Half-width katakana wraps where the pane ends.** Its sound marks take a cell each on screen and were counted as none, so its rows ran to twice the pane's width and lost their right half
- **The mermaid status lines and the pointer beside a table's row follow the theme.** The first were a fixed yellow and gray, with `NO_COLOR` too, and the pointer was all but invisible on a dark theme
- **A warning callout's title can be read.** `[!WARNING]` was drawn in the background color of a search match, between 1.3:1 and 2.5:1 against the page in every theme, and `[!CAUTION]` in a yellow under 3:1 in Catppuccin Latte and Solarized Light. Both take a new theme color, `warning_fg`, held to the 3:1 a heading is, and `[theme]` can set it
- **Dialogs show their last answer.** Every confirmation was one row too short, so the save and create dialogs never showed `Cancel`
- **Moving the mouse no longer redraws the screen.** Every cell the pointer crossed drew a full frame
- **Quitting with the mouse moving leaves nothing on the command line.** The terminal goes on reporting the pointer until it has read the request to stop, and what it sent meanwhile was left for the shell, which printed it: `35;104;23M` after `q`. An editor opened with `e` and the shell after Ctrl+Z were given the same. It is read and thrown away before the terminal is handed back
- **Scrolling a large document costs less.** The section shown was copied out of the document and hashed three times for every frame
- **A status message that has run out goes while an image is decoding.** It stayed, and the loop polled every millisecond until the image was done
- **A followed web link stays on the clipboard on X11.** It was copied through a clipboard made for the copy and dropped at once
- **The hint after resizing the outline names the right command.** It said `:w`, which saves edits to the file; the width is saved by `:sw`. The hint before opening the editor named `u` for undo, which is `:u`
- **A long cell is edited where its end is.** The cell editor, and the search boxes of the pickers, showed a text longer than the box from its start, so what was typed went off its edge
- **The cell editor's title counts columns from 1**, as the status bar does. It read `column 1` for the second column
- **The README's own `-s` example works**, and `[editor]`'s `editor_kind` and `args` are in it

### Documentation

- **The README covers this release**, with a new screenshot, and says how to turn on PowerShell and elvish completions, which already worked

### Internal

- **`just release-preflight` checks how old each new dependency version is.** No crate version published in the last seven days goes into a release, which gives a compromised release of a dependency time to be found and yanked. `scripts/dependency-cooldown.sh` looks up every version that is new since the last tag. A version taken before its seven days, once its changes have been read, is listed in the script, as `toml_parser` 1.1.7 is for this release

## [0.11.0] - 2026-11-16

Two opt-in additions and a Mermaid fix. `theme = "auto"` follows the terminal's light or dark background, and `ui.outline_popup = true` swaps the sidebar for a popup over the full-width document. Neither is on by default, so nothing changes until you turn it on. Mermaid diagrams now scroll with the text and stay visible in tmux.

### Added

- **The outline as a popup** (`ui.outline_popup = true`). The content takes the full width and shows the whole document; `Tab` or `w` opens the outline centered over it. Moving through the outline scrolls the document to each heading, a quarter of the screen below the top so what leads to it stays in view, and highlights its section. `Enter` stays there, the highlight lasting a moment longer; `Tab` or `Esc` goes back to where the document was. The sidebar is unchanged and stays the default
- **Mermaid diagrams follow the theme**, drawn in dark colors on a dark theme and light on a light one, and redrawn when the theme changes between them
- **`theme = "auto"` picks the light or dark theme from the terminal's background** (#99). treemd asks the terminal for its colors at startup, with an OSC 11 query through the `terminal-colorsaurus` crate, and uses `ui.theme_light` (default `GitHubLight`) on a light background and `ui.theme_dark` (default `OceanDark`) on a dark one. `--theme auto` does the same for one run. It is off by default, so nothing changes for anyone who does not set it. When the terminal does not answer within half a second (output not a terminal, `TERM=dumb`, GNU screen, a slow link) the dark theme is used, as before. The answer is read once at startup. Choosing a theme with `t` saves that theme in place of `auto`.

### Fixed

- **Mermaid diagrams scroll with the text.** A diagram vanished as soon as its top scrolled off, and every scroll step that changed how much of it was visible resized, re-encoded and sent it to the terminal again. A diagram is now encoded once, on the diagram thread, and placed by row: through kitty's Unicode placeholders it is sent once and moves as text, with the rows above the pane cut off
- **Diagrams are sent compressed and no larger than the screen.** Through tmux a full-width diagram was tens of megabytes of raw pixels, which held up the UI while it was written and sometimes never appeared. Kitty's `o=z` compression is used where the terminal answers for it, and a diagram is fitted to the pane's height: a diagram that took 10.5 MB takes 0.34 MB
- **Images stay visible inside tmux.** A diagram could stay blank, or lose most of itself while scrolling, until something made tmux redraw. tmux drops the combining characters that tell the terminal which image row a kitty placeholder cell is when it passes cells on one by one, though it keeps them in its copy of the screen. Each frame is now one synchronized update (mode 2026), at the end of which tmux redraws the pane in full, marks included; in the same setup, scrolling text also sends a quarter of the bytes it did

### Changed

- **Dependencies are updated** to their latest compatible versions, including resvg 0.49. `unicode-width` stays at 0.2.2: 0.2.3 counts the half-width katakana sound marks as one column, and the layout then counts them twice

## [0.10.0] - 2026-10-18

The TUI is redesigned: seventeen themes held to WCAG contrast, nine of them new and three light, a footer that shows the keys for whatever is open, a mouse that works on the pane under it, and a no-color mode for `NO_COLOR`.

The query language now behaves like jq: query errors exit 3 or 5, arithmetic follows jq's rules, `--query-output json` always prints an array, and more. Scripts that use `-q` should check the Changed section before upgrading.

### Fixed

- **Tables take their natural widths.** A column was sized at 70% of its average cell and 30% of its widest, so `Previous` wrapped in a column beside `Next` with the pane half empty. A cell holding inline code also lost the space every other cell has and sat against the border
- **The footer shows the keys of what is open.** It knew five modes and showed the main view's keys over help, the pickers, link search and the outline filter, where those keys type or drive the popup. At 60 columns it was cut off before `? help`; hints now drop from the end and help stays
- **Keys that do nothing say why**: `f` in a section with no links, which opened an empty list; `'` with no bookmark; `b` and `F` with no history; `n` and `N` with no search; Enter on a palette that matches nothing. The todo filter says when nothing has an open todo instead of leaving an empty outline, and `Esc` clears it
- **Text in popups is readable in every theme.** Hints were 1.4:1 in Nord, and help text was the terminal's default gray on light popups, since popups set a background but no text color. A light theme no longer has a dark title bar either: the frame is painted with the theme first
- **An unknown `--theme` is an error naming the themes**, not a silent fallback to Ocean Dark
- **The 256-color fallback picks the nearest color.** It rounded each channel to a multiple of 51, but the xterm cube's levels are 0, 95, 135, 175, 215 and 255
- **A paste into a search or the command palette is held to the field's length**, as typing already was, so a long paste could not become a query that is re-run on every key
- **CLI misuse is reported instead of answered.** `-L 9` was accepted though there is no level 9; `-q` with `-l` or `-s` silently ignored the other flag; `-l docs/` printed a made-up `# Select a file` heading; extra files were silently ignored; and with no input at all, treemd printed its usage and exited 0. These are errors now (exit 2 for usage, 1 for a directory), and extra files get a warning that only the first is read, in the TUI too. The same goes for any two of `-l`, `--tree`, `-s`, `--count`, `--at-line` and `-q`, where all but one used to be ignored, and for `--filter`, `-L`, `-n` and `-o` without `-l` or `--tree`, which were ignored while the TUI opened. `-l -o tree` prints the tree, as `-o` always listed it could. A file that cannot be read is named in the error
- **A fetched document stays remote even if the working directory has a directory named `http:`**, and an uppercase `HTTP://` URL is fetched rather than read as a file name. The URL was resolved as a path first, which could make the page count as a local file, its links and images included
- **Bidirectional override characters in a heading are shown, not applied, when the CLI prints to a terminal.** They reorder how a line is drawn, so a heading could display as something other than what it says
- **`--setup-completions` finds the right file and checks for treemd's own line.** It took any `COMPLETE=` line and any mention of treemd for completions already set up, ignored `$ZDOTDIR` for zsh and `$XDG_CONFIG_HOME` for fish, and failed when fish's config directory did not exist yet. On macOS, `$XDG_CONFIG_HOME` is also honored for treemd's own config
- **`treemd doc.md > out` prints the document.** With no terminal to draw on, the TUI wrote its escape sequences into the file or pipe. It now prints the document, as `bat` and `less` do
- **`github:owner/repo` finds the README whatever it is named.** It fetched `README.md` at the root, so a repository with `readme.md`, `README.markdown` or `docs/README.md` failed to open. GitHub is asked for the repository's README, falling back to `README.md` past its rate limit
- **Input is held to 100 MB however it arrives.** A file over the limit is refused rather than read whole. Stdin had the limit but read a line whole before checking it, so a stream without newlines was never stopped, and a file was checked by its reported size, which is 0 for `/dev/zero`, a FIFO or `<(command)`: `treemd -l /dev/zero` used gigabytes in a fraction of a second. Every read now stops one byte past the limit, including the files the TUI opens later through a link, the file picker or a reload
- **Scrolling and moving through a long section no longer re-renders it every frame.** Each frame parsed, highlighted, filtered and wrapped the whole section again, so on a large document every keypress and every scroll step took about a second. The section is now laid out once and kept until something it depends on changes, and a frame draws only the rows on screen: on a 21,000-line document a scroll frame takes about a millisecond
- **A selected element below wrapped text is scrolled into view.** Interactive mode placed elements by counting each paragraph as one line, so anything below a paragraph that wrapped onto several rows was thought to be on screen when it was not, and selecting it left it out of sight. Elements are now placed by where they were drawn
- **With frontmatter hidden, the pointer marks the link Enter follows.** The interactive index read the section with its frontmatter while the pane showed it without, so their block numbering differed and the pointer sat on one link while Enter opened another
- **Search scrolls to the match.** Matches were found in a plain-text conversion of the source and scrolled to by that line's number, which was not where the match was drawn, so a match late in a long paragraph stayed off screen. Search now runs over what the pane draws, so the match count and the highlighted current match also agree
- **Content past row 65,535 can be reached.** The scroll offset was 16-bit, so the end of a very long section could not be scrolled to
- **Piping a document into treemd works on macOS.** `cat notes.md | treemd` drew the first screen and then exited with "Failed to initialize input reader". With stdin taken by the pipe, keys are read from `/dev/tty`, which macOS's kqueue cannot watch. crossterm's `use-dev-tty` feature reads it with `poll` instead
- **Keys are no longer swallowed in a terminal that does not answer the image probe.** ratatui-image asks the terminal which image protocols it supports and reads the answer on a separate thread. When none came, the thread was left reading the keyboard, so every key from then on went to it, `q` included, and treemd could not be quit. treemd now checks that the terminal answers queries at all before probing, and uses halfblocks when it does not. Inside tmux, where tmux answers for itself, the probe is also skipped when no terminal is attached to the session
- **treemd no longer leaves tmux passthrough on.** In tmux, the image library turns the pane's `allow-passthrough` on, which lets any program in the pane write escape sequences straight to the outer terminal, and left it on after treemd exited. The pane's own setting is put back on exit
- **Closing the terminal or sending SIGTERM restores it.** treemd was killed with raw mode, the alternate screen and mouse reporting still on, so the shell it returned to received mouse movements as typed input. It now exits through its own cleanup, including during startup, and within two seconds when it is busy with a large document
- **Ctrl+C in the editor is the editor's.** While `e` had an editor open, Ctrl+C reached treemd as well and killed it, losing unsaved table edits and leaving the cursor hidden. treemd now ignores it, as `git` does
- **Ctrl+L, resuming after Ctrl+Z, and returning from the editor no longer end the session in a terminal that does not answer queries.** The drawing library's screen clear started asking the terminal for the cursor position in a recent release, and treemd exited when no answer came
- **The command palette and the link picker keep the selection in view.** The palette drew every command in one block, so on a small terminal the selection moved off the bottom after a few steps. The link picker worked out its scroll in lines while drawing them wrapped, so below a few long links it scrolled the selection out of view. The palette footer also said Tab navigates; it completes the command name
- **Keys act on the screen they are pressed in.** In interactive mode `g`, `G`, Home and End moved the outline behind it, switching section, after which Enter acted on an element from the old one; they now go to the first and last element. PageUp, PageDown, `d` and `u` did nothing there and now page through the section. In help, `g` and `G` moved the outline instead of the help; with the outline focused, PageUp and PageDown did nothing
- **Ctrl+C works in every mode.** It quit only from the main view. It now quits wherever `q` does, and cancels wherever text is typed or a question asked, as Escape does
- **Reading a search's results works.** After Enter accepted a search, `j`, `k`, `d`, `u` and `q` did nothing, and the mouse wheel jumped between matches. They scroll and quit now, with the matches still highlighted and `n` and `N` still stepping through them
- **Saving respects how a file is kept.** A read-only file was saved over whenever its directory was writable, since the new contents were renamed into place; it is refused now. A hard-linked file was split from its other names, which kept the old contents, and a dangling symlink, such as a config pointing into a dotfiles checkout not yet set up, was replaced by a regular file. Both are written through now. A file in a directory that takes no new files, read-only or a single file mounted into a container, could not be saved at all; it is written in place
- **A file with bare CR line endings has its headings.** A lone `\r` ends a line in CommonMark, as in files saved with classic Mac line endings, but it was read as nothing, so every heading after the first ran into one line: `-l` listed `# Atext## B`. It is read as a line ending now. treemd does not save edits to such a file, since writing it back would change every line ending, and says so
- **Headings with the same name are kept apart in the outline.** Collapsing one `### Added` in a changelog collapsed every one, the open-todo filter kept all of them, and a bookmark marked all of them and went to the first. A link to `#added-1` now reaches the second `Added`, as on GitHub, and a link to a heading under a collapsed one opens it; outline search finds headings under collapsed ones too. A link written with GitHub's anchor, such as `#snake_case`, which keeps the `_` treemd's own anchors drop, finds its heading as well
- **`i` starts at the element on screen.** It compared the scroll position with line counts that ignore wrapping, so below a few wrapped paragraphs it picked an element pages further down and scrolled there
- **A table cursor or an opened `<details>` stays in its section.** That state was kept by an element's position in its section, so another section's element in the same position took it over
- **`y` in interactive mode copies the selected element**, a link's target, a code block, a table as markdown, an image's source, as the help and status line say. It copied the whole section
- **`p` in link mode lists the parent section's links.** It moved to the parent but kept listing the child's
- **Back and Forward keep the scroll position**, and **`e` from interactive mode opens the editor on the element's line**, not a line or more above it
- **A count applies only to the next command.** `3`, Enter, `j` moved three rows
- **The mouse wheel scrolls whatever is in front.** It was tied to moving through the outline, so with the help screen, the command palette or a picker open it moved the document behind them. It now acts as the arrow keys of the open screen
- **The FILTER chip shows while the outline is filtered.** It waited for a mode nothing ever entered, so it never appeared
- **A code block with a very long line no longer stalls the frame.** Highlighting ran over the whole line, and on minified code or a pasted blob of hundreds of kilobytes that took long enough to freeze the display. A line over 4 KB is drawn plain
- **A timed status message goes away on time.** It was only cleared when something else redrew the screen, so with no input it stayed until the next keypress
- **Tabs in ordinary text show as spacing.** The terminal buffer drops control characters, so a tab outside a code block vanished and joined the words on either side
- **Help scrolls to its end and no further.** Its scroll limit was the number of help lines before wrapping and its page size was the document pane's height, so it stopped short or overran depending on the terminal size and the keybindings
- **The cursor is shown again after a crash or a signal, and while suspended or in the editor.** Restoring the terminal relied on the drawing library showing it on a normal exit
- **Every image in a section with more than 32 is drawn.** The image cache held 32 and evicted the oldest each time it decoded another, so a gallery section evicted its own first images while decoding its last, and they stayed blank. Images the current section shows are never evicted now. A replaced image file is also decoded again instead of shown as it was, and one that fails to decode is not retried on every section change
- **A huge image is refused instead of freezing treemd.** A still image was decoded on the UI thread with only the image library's 512 MB memory limit, so a 470 KB PNG declaring 11000x11000 froze input for seconds and held 840 MB. Images over 64 megapixels, from the size in their header, are refused before decoding. Inline images are also decoded on a background thread now, so a section with large photos shows "Loading image…" in their place and keeps responding to keys, where every image was read before the section could be drawn; leaving the section skips the decodes that have not started
- **Stepping back in the GIF viewer no longer freezes it.** Every step other than the next frame decoded the GIF from its start on the UI thread, which on a long or large recording took tens of seconds, with every key waiting. That walk runs in the background now, and a newer step cancels an older one. Opening the viewer also no longer decompresses every frame just to read their timing
- **Resizing no longer queues a mermaid render per width.** Each width the pane passed through rendered every diagram in full before the final width's turn; renders for an old width are now skipped. Rendered diagrams are also held to 32, rather than kept for the whole session
- **iTerm2 plays a GIF over 16 MB through treemd's own decoder.** Native playback writes the whole file to the terminal on the UI thread, and again whenever the image moves, which froze the session for large files, over ssh especially
- **An image no longer covers the text after it.** An image whose top had scrolled out of view was pinned to the top of the pane at full height, over the text below, and images were drawn taller than the rows reserved for them. They now scroll out of view and stay within their rows
- **A nested list draws each item on its own row, with its own marker.** Three shapes were wrong before: a nested ordered list drew bullets instead of numbers, a paragraph under a nested item was appended to its parent's row (`• abpara under a`), and a nested list inside a blockquote was folded into its parent's text (`│ • qqi`). A nested task keeps its checkbox
- **A list item's indented continuation inside a blockquote keeps its own block.** `> - step` followed by an indented `text` reported `steptext` as the item. The item is `step` now and `text` is its paragraph, the same as outside a quote ([turbovault#77](https://github.com/Epistates/turbovault/issues/77))
- **The pointer on a selected link in a nested list sits on that link's row.** Following a table of contents in interactive mode put the pointer on the top-level entry, whichever of its children was selected
- **`.list` reports lists in document order.** A nested list is reported right after the list that holds it rather than before
- **Piped input is read again without `-`.** `cat doc.md | treemd -q '.h'`, `curl … | treemd` and `tree | treemd` ignored stdin whenever no file was named: from a directory holding any markdown file they opened the file picker, so a query ran against its placeholder and reported a `Select a file` heading, and from any other directory treemd printed its usage and exited. Only `treemd -` worked. This came in with the startup file picker in 0.5.5, which checked the directory before checking stdin
- **Queries and `-o json` are linear in the number of headings.** Each heading's line number was counted from the start of the document, so a 900 KB file with 16,000 headings took 20 seconds to query and a few hundred thousand headings did not finish. The same file now takes a fifth of a second
- **Piping into `head` no longer panics.** `treemd -l big.md | head -1` printed "failed printing to stdout: Broken pipe" and exited 101 once the reader went away; it now ends quietly, as any filter does
- **Fetching a remote document times out.** A server that accepted the connection and never answered hung treemd indefinitely. The connection now has 10 seconds and the whole request 30, and an `https://` request no longer follows a redirect down to plain `http://`. The 10 MB limit on a fetched document now applies after decompression: counted on the bytes received, a 40 KB gzip response that expanded to gigabytes got through
- **A document with no headings reports none.** The CLI gave it a made-up `# Input` heading, the one the TUI uses so its outline has something to select, which also pushed every line number down by two
- **A byte order mark no longer hides the first heading.** A file starting with a UTF-8 BOM lost its first heading from `-l`, `--tree`, `-q` and `-s`. The BOM is kept in the content, so a checkbox toggled in the TUI still writes it back
- **Heading line numbers agree everywhere.** `.line` in a query counted one too many for a heading that does not start its line, such as `> # quoted`, so it disagreed with `-n`. The `-o json` section position is the line its body starts on, which for a setext heading is two lines down, not one
- **Code blocks under a heading keep their document line numbers.** `.h2[Install] > .code | .start_line` numbered blocks from the section's first line, so it disagreed with `.code | .start_line` for the same block
- **`-L` and `--filter` apply together.** `-l -L 2 --filter api` listed every level-2 heading. `-o json` is the whole document and ignores both, and now says so on stderr instead of silently printing everything
- **`--query-output jsonp` is accepted**, as the help says
- **`langs` and `types` list their keys in sorted order** rather than a different order on every run
- **Terminal escape sequences in a document are shown, not sent, when the CLI prints to a terminal.** A heading or code block carrying `ESC ]0;…` or `ESC [2J` retitled the window or cleared the screen when listed with `-l`, `--tree`, `-s` or `-q`. They now print the way `cat -v` shows them, `^[]0;…`. Piped output is unchanged, byte for byte
- **Whole numbers print as integers in JSON.** A count was `1.0` where an element's own fields print `1`. A large number in plain output printed as `9223372036854775807` rather than itself
- **A panic in image or diagram rendering no longer breaks the terminal.** The image encoder and the mermaid renderer were each wrapped to turn a panic into an error, but the panic hook ran first and restored the terminal, so the TUI carried on in cooked mode on the main screen with the panic text printed over it. A panic in that work is now an error for that one image or diagram and nothing else
- **An image path naming a FIFO, a terminal or a device no longer freezes treemd.** Opening one blocked until something wrote to it, on the UI thread with raw mode on, so Ctrl-C could not end the session. Only a regular file under 128 MB is opened
- **A GIF declaring a huge canvas is refused before it is allocated.** The canvas size comes from the header, so a 62-byte file could take gigabytes the moment the document opened. A canvas over 16 megapixels is not drawn
- **The image viewer streams a GIF instead of decoding every frame up front.** A screen recording used to expand into every frame at full size before the viewer opened, around 1.7 GB for a 1200x800, 450-frame README recording. The viewer now holds one frame and decodes the next as playback reaches it; stepping back reopens the stream
- **A slow mermaid diagram no longer freezes treemd.** Diagrams were laid out inside the frame, on the UI thread, and layout cannot be interrupted: a few kilobytes of densely connected nodes took a minute and a half, during which treemd took no input at all, Ctrl-C included, from a single block in a README. Diagrams are now laid out on a worker thread, with a placeholder in their place until they are ready, and a source over 32 KB is not laid out
- **Inline images take far less memory.** Each was kept at full resolution, tens of megabytes for a photo, for a pane that shows a few hundred pixels of it, and the cache holds up to 32. An inline image is kept at most 2048 pixels on its longest side; the image viewer still decodes its own copy at full resolution. An inline GIF also no longer holds an open decoder and a frame canvas for playback that never happened, since inline GIFs show their first frame
- **Large mermaid diagrams are drawn within a fixed budget.** A diagram was rasterized at the pane's full width however tall it was, so a fifty-node chain at a wide pane took over a gigabyte and several seconds, and again on every width change. It is now held to 16 megapixels and drawn narrower if it would exceed that
- **Saving no longer resets a file's permissions.** A checkbox toggle or a table edit replaced the file with one readable only by its owner, so a `0644` note became `0600` after one save. The original permissions are kept, and the write is synced to disk before it replaces the file
- **A save no longer overwrites a change made outside treemd.** The in-memory copy was written back whatever had happened to the file since it was loaded, so an edit made in another editor, while a table edit was pending, was silently undone. treemd now refuses the save and says the file changed on disk
- **One bad keybinding no longer discards the whole config.** A misspelled action name failed the parse of the entire file, so the theme and every other setting fell back to defaults, and a key that did not parse dropped every custom binding. Each bad entry is now skipped and reported, and the rest applies. The warnings appear in the status bar at startup; they used to be printed just before the alternate screen opened, where they could not be seen
- **Saving a setting keeps the rest of the config file as written.** Changing the theme or outline width rewrote the whole file from scratch, which dropped comments, keys treemd did not recognize, and any keybinding it could not read, and filled in every default. Only the value that changed is written now, in place, including in a section written inline (`ui = { theme = "Nord" }`), which used to be replaced and lose its other keys. Changing a setting and then changing it back is saved too, and with no config file yet the first save writes only what differs from the defaults
- **A config file with a typo, or one treemd cannot read, is no longer replaced with defaults.** It failed to parse, treemd ran on defaults, and the first theme or width change saved those defaults over it, losing every setting in the file. The same happened to a file that could not be read at all, such as one with a Latin-1 comment, saved as UTF-16, or without read permission. Such a config is now left alone for the session, and the warning says so
- **The config file is written atomically, through a symlink.** It was written in place, so a crash mid-write left it truncated, and a config symlinked from a dotfiles repository is now updated where it lives rather than replaced by a copy
- **Searching text with characters whose case changes their length no longer crashes.** Typing `İ` in outline or content search over a document containing `İstanbul` panicked, and with other queries the highlight landed on the wrong letters. Matching now reports positions in the original text
- **A document read from stdin or a URL is not saved to a file named `<stdin>`.** Toggling a checkbox in one wrote that file into the working directory. It now says there is nowhere to save
- **Editing a table cell changes that cell, not one in another table.** The table was picked by its position among the section's tables as the parser counts them, then found in the file by a separate line-based check that disagreed: it skipped tables written without outer pipes and counted tables inside list items. With either before it, an edit landed in a different table and was saved there. The cell is now located with the same parser, and an edit whose cell in the file does not match the one on screen is refused
- **A table cell edit no longer crashes treemd or garbles the sections after it.** The edit changed the text but kept the old positions of the headings after it, which every section is cut out by. Shortening a cell crashed treemd on the next screen update and lost the edit; lengthening one cut the next section short, or crashed when the cut fell inside a multibyte character, and showed text from the table above in it. The document is now re-read after every edit and undo
- **Ordinary documents are no longer rewritten by the LaTeX filter.** `hide_latex` is on by default and ran on every document, LaTeX or not. It collapsed every run of spaces, so nested lists and indented code showed flat, and since the list on screen no longer matched the file, toggling a nested checkbox toggled a different one. It also read `$5 and $10` and `$HOME and $PATH` as math and dropped their dollar signs, and stripped backslashed words such as `C:\Users\name\docs`. The filter now runs only on documents with LaTeX in them (environments, document commands, or `$$` display math), leaves indentation and hard line breaks alone, and treats `$` as math only the way pandoc does. The LaTeX hint now also shows for the first file opened, not only later ones
- **A section that opens with a `---` rule shows its text.** Frontmatter was stripped from every section, so a section starting with a horizontal rule was taken for frontmatter and hidden up to the next rule. Only the start of the document is checked now, the closing line has to be exactly `---` or `...`, and a byte order mark no longer hides real frontmatter
- **Unsaved table edits are no longer lost or misapplied.** `e` opened the editor and then reloaded the file, discarding buffered edits even when the editor changed nothing; it now asks for a save or undo first. Opening another file from the file picker skipped the unsaved-changes prompt that following a link shows, so the edits stayed pending against the new file. Discarding edits left them in the text, where the next checkbox toggle saved them anyway. And a change made on disk while edits were pending was skipped and never loaded, after which every save was refused; it now loads once the edits are saved or undone
- **A checkbox toggle stays in its section when another section has the same name.** After the save, the selection was restored by heading text, so in a document with two `## Tasks` it jumped to the first, and the next toggle changed that one
- **`e` no longer hands a piped or fetched document's placeholder to the editor**, which created a file named `<stdin>` or fetched the URL again outside treemd's limits
- **A file without headings, or starting with a byte order mark, can be edited.** The TUI put an `Input` heading on top of a document with no headings, and the check missed headings after a byte order mark, so the real heading stopped being one. The text then differed from the file, and every checkbox toggle was refused as a change made on disk. Files are shown as they are; only piped text without headings gets the heading
- **Undoing a table edit restores the cell exactly.** Undo wrote back the parser's text of the cell, which has escapes resolved, so `x \| y` came back as `x | y` and split into two cells. Undoing an edit to the first header cell of a table written without outer pipes also put the cell back one space to the right
- **Editing a cell keeps its formatting.** The edit started from the parser's text, with `**bold**` and `*italic*` already stripped, so saving any change dropped them. It now starts from the cell as written
- **`.name` reads a key when the input has one, even if it is also an element name.** Element selectors took priority everywhere, so `{p: 1} | .p` printed every paragraph, `.h | {a: .text} | .a` printed every link, and `.fm | .image` printed the document's images rather than the front matter's `image`. A key or property on the input now wins; on the document the selector still does, so `.h2` and `. | .code` are unchanged. The document's `heading_count` is no longer also reachable as `.headings`, which was always the heading selector
- **A selector piped from a heading selects within that heading's section.** `.h2[0] | .code` returned every code block in the document, not the ones under that h2. It now means the same as `.h2[0] >> .code`, so `.h | {title: .text, code: [.code]}` lists each section's own blocks. `.frontmatter` belongs to the document and is the same from anywhere
- **`>` and `>>` scope tables, lists, images, paragraphs and blockquotes.** `.h2[Install] > .table` returned nothing whatever the section held, because those elements carry no source position. The section is now parsed on its own to find them
- **`.` can be followed by an operator or brackets.** `select(. == "x")`, `. + 1` and `.[]` were parse errors, since only the end of the query and a few closing tokens were accepted after a bare dot
- **Collection functions see a piped stream whole.** `.h | count` printed `1` once per heading, and `sort_by`, `group_by`, `join`, `unique`, `first`, `last`, `nth`, `limit`, `skip`, `reverse`, `min`, `max`, `add`, `any`, `all` and `levels` all ran once per item, although the docs use exactly these forms. After a selector or anything else that yields a stream they now run once on all of it, including an empty one, so `.h[Missing] | count` is `0`. Ordering functions hand back a stream, so `.h | sort_by(.level) | .text` works. `levels`, `langs` and `types` count what they are given rather than the whole document, so `.h2 | levels` is `{"h2": 3}`. A single value is unaffected: `.h1[0].text | count` still counts characters, and `[.h] | count` still works, but `.h1.text | count` now counts the h1s
- **`group_by("level")` and `sort_by("level")` use the named property.** The string was evaluated as a value, the same for every element, so `group_by` put everything in one group and `sort_by` changed nothing. A string argument now names a property, the same as `.level`
- **An element looks the same in an object as in JSON output.** `{a: .h1[0]} | text` printed the heading with its byte offset and its whole section body and no `type`, from a second serializer that `--query-output json` did not use. Both now print the tagged form, and a number over 2^63 in plain text prints as itself
- **`[external]`, `[anchor]`, `[relative]` and `[wikilink]` filter text on anything but a link.** They were link-type filters everywhere, so `.h[external]` matched nothing rather than "External APIs". A keyword in brackets, as in `.h[end]`, was a parse error; it is a word to search for like any other
- **`sort` orders numbers as numbers, and `unique` keeps distinct values.** Both compared values as text, so `[10, 9, 1] | sort` gave `1 10 9` and `[.h] | unique` merged two headings that shared a title. `sort` and `sort_by` now use jq's order (null, booleans, numbers, strings, arrays, objects), and `unique` drops only values that are the same, type included
- **An index after a stream of arrays applies to each array.** `.table[0].rows[][0]` returned the first row's cells, not the first cell of every row as the docs promise, because the index picked from the stream of rows. It now indexes each row, as jq does. An index after a stream of anything else still picks from the stream, so `(.h | select(.level == 2))[0]` is the first match
- **A query error's caret points at the right column after non-ASCII text.** It was placed by byte count, so in `.h["日本"] !` it landed several columns past the `!`
- **Arity errors say how many arguments a function takes.** `count(1)` reported "expects 0..=0 arguments"; it now says "takes no arguments, got 1"
- **A query error no longer ends in a blank line**
- **`_pipe` and `_index` are no longer callable.** They are the parser's internal names for `|` and `[n]`, and typing them worked as undocumented functions. They now report "Unknown function"
- **`<`, `<=`, `>` and `>=` follow jq's order across types.** Values of different types compared as equal, so for the same pair `<` and `>` were false while `<=` and `>=` were true, and `select(.text >= 5)` kept every heading. They now use the order `sort` already used, null, booleans, numbers, strings, arrays, objects, so `1 < "a"` is true as in jq
- **`-l -o json` reports the lines blocks are on.** Block lines were counted from the line right after the heading, while the body had its leading blank lines trimmed, so nearly every block's `start_line` and `end_line` was one short, and more after a setext heading or several blank lines. `-q` was already right
- **A lone carriage return no longer crashes `-l -o json` or `-q`.** A setext underline ended by a lone `\r` sent the section body past the next heading, and slicing it panicked
- **A section no longer ends with the next heading's `>` or `-`.** When the next heading sat in a quote or a list item, the section was cut at its `#`, keeping the markers before it on that line, in `-s`, `.content`, `md` and the JSON `raw`
- **`.fm` is only the frontmatter that opens the document.** A `key: value` block between two `---` rules further down was reported as frontmatter, over the real one if there was one, and a byte order mark hid the real frontmatter and any table, quote or list right after it
- **Section-scoped `.code` and `.link` are linear.** Each heading counted lines from the top of the document and scanned every block, so `.h1 >> .code` took 38 seconds on 20,000 headings; it takes a tenth of one
- **Frontmatter with more than 64 YAML aliases is not parsed.** Aliases repeat what they point at, and a 225 KB block expanded to 5 GB of memory and 8 seconds on every query, whether or not the query read the frontmatter
- **`==` no longer treats different types as equal.** Values of different types were compared by their text, so `1 == "1"` and `null == ""` were true. As in jq they are now false, and arrays, objects and elements are equal when they hold the same values
- **An `if` without `else` passes its input through.** It returned null when the condition was false, so `.h | .text | if . == "A" then "first" end` printed a blank line for every other heading. It now returns the input unchanged, as jq does
- **`nth` with an index out of range returns nothing.** An index further back than the start gave the first element, and `nth(-1e300)` overflowed, which crashed a debug build
- **`not` works as a pipe stage.** `.draft | not` was a parse error, because `not` always expected something after it to negate. It now negates its input, as in jq, and `not .draft` still works

### Security

- **rustls 0.23.46**, for four advisories published on 2026-10-14, [RUSTSEC-2026-0346](https://rustsec.org/advisories/RUSTSEC-2026-0346) to [-0349](https://rustsec.org/advisories/RUSTSEC-2026-0349). treemd uses rustls only to fetch a document by URL or `github:`
- **A document fetched from the web reaches nothing on this machine.** Its relative links and image paths were resolved against the local filesystem, so a page could display a local image by its absolute path, or open, or offer to create, a file in the working directory when a link was followed. Those links and images name places on its own site; they are not followed or loaded now
- **A piped document stays in the working directory.** `curl ... | treemd` could show any image on disk by its absolute path, and its links reached anywhere in the working directory's git repository. Its images and links now resolve inside the working directory only. `security.trust_piped_documents = true` in the config restores the old behavior
- **A link to a non-markdown file is held to the same boundary as any other link.** A markdown link refused absolute paths and `..`, but a link to an existing file without a markdown extension skipped those checks and opened in `$EDITOR`, so `[x](/etc/hosts)` or `[x](../secret.txt)` in a document opened that file. Every file link now resolves through one check
- **Creating a linked file cannot escape through a symlinked directory.** The boundary was only checked once the file existed, so following `[x](docs/new.md)` with `docs` a symlink out of the repository, and confirming the create prompt, wrote the file wherever `docs` pointed. The deepest existing part of the path is now resolved and checked before the prompt, for markdown links and wikilinks alike
- **Only web links are handed to the system opener in link-follow mode.** Interactive mode already refused other schemes; link-follow mode passed any external link on, including a `mailto:` carrying `attach=`. Other schemes are copied to the clipboard instead

### Added

- **Nine themes, light ones included**: One Dark, Rose Pine, Kanagawa, Everforest, GitHub Dark, Catppuccin Latte, Solarized Light, GitHub Light, and Terminal, which uses the terminal's own background and 16 colors. Every theme's text is held to WCAG contrast against what it is drawn on, in 24-bit and 256 colors, by a test. The theme picker shows a swatch of each
- **A monochrome mode for `NO_COLOR`.** With [`NO_COLOR`](https://no-color.org) set, or `--color-mode none`, treemd draws in the terminal's own colors and marks the selection, chips and the current match in reverse video and other matches with underline. An explicit color mode still wins
- **The mouse works on the pane under it.** The wheel scrolls the text or moves through the outline, whichever the pointer is over, rather than whichever has the focus; a click selects a heading, a second click folds it, and a click on the text focuses it
- **`Ctrl+d`, `Ctrl+u`, `Ctrl+f` and `Ctrl+b` page**, as in vim and less
- **`Ctrl+e` / `Ctrl+y` scroll the content a line** without moving the outline selection, as in vim. The actions existed with no key bound to them
- **`-e` / `--exit-status`** makes a query that matches nothing exit 1, so a script can tell an empty result from a match. Without it an empty result still exits 0, as jq does
- **`Ctrl+c` quits**, asking first when there are unsaved edits. Raw mode made it an ordinary key, bound to nothing
- **`Ctrl+z` suspends to the shell**, and `fg` brings treemd back as it was. Raw mode made it an ordinary key as well. In interactive mode it is still undo
- **The image viewer's keys can be rebound**, under `[keybindings.ImageViewer]`, with the actions `PreviousFrame`, `NextFrame` and `TogglePlayback`. They were wired into the event loop past the keymap, which is also why `Ctrl+c` did nothing in the viewer; it closes it now, as `Esc` and `q` do
- **GitHub's heading anchors, as an option.** `slug_style = "github"` under `[content]` makes the anchor `Y` copies, the `id` and `slug` in `-l -o json`, and `.slug` and `slugify` in queries the way github.com does: `_` is kept, and a repeated heading is numbered, so the second `## Setup` is `setup-1`. treemd's own anchors stay the default, under which repeated headings share an `id`
- **Keys with a dash or a space can be read**: `.fm["draft-of"]`, `.fm."draft-of"` and `.["key"]`. `.fm["key"]` matched nothing, and the other two were parse errors
- **A bare bracket filter runs to the `]`**, so `.code[c++]`, `.code[c#]`, `.code[objective-c]` and `.h[Getting Started]` work unquoted. The first was a parse error, `#` an unexpected character, and in `.h[-d]` the `-` was dropped
- **`.children` and `.parent` on a heading.** Both were documented and reported "Property not found". `.children` is the array of headings directly under it, the same as `.h1 > .h`, and `.parent` is the nearest heading above it at a shallower level, or `null`

### Changed

- **A cleaner screen.** The title bar is one row. Panes are rounded, the focused pane's title is a chip, so focus shows in shape as well as color, and the text has a column of space each side. Scrollbars are a thumb on the border and only appear when something overflows. The search bar is one row. The status bar shows the mode, a breadcrumb of the selected heading, unsaved edits, the todo filter and the position, and no longer the theme and outline width. Popups share one rounded frame, the pickers are lists that keep the selection in view, and the link and file pickers are sized to what they hold
- **`q` closes help, the theme picker and the file picker**, as it closes a pager, instead of quitting. `Ctrl+c` does what `q` does
- **Code blocks follow the theme.** `code_theme` defaults to `auto`, so a light theme gets light code blocks; naming a code theme still pins it
- **The file picker opens in the open file's folder**, not the working directory. The help lists every key, two per action, and the palette lists reading commands before editing ones
- **Image protocol detection is left to ratatui-image.** When the terminal did not answer the capability probe, treemd guessed a protocol from environment variables, Kitty from `KITTY_WINDOW_ID` included, which stays set in a tmux session started inside Kitty and was taken without the font size an image needs to be placed in its cells, so images could be drawn outside them. ratatui-image already falls back from the environment where it is safe to. The iTerm2 override, which exists because iTerm2 answers the Kitty probe it cannot fully render, is no longer applied inside tmux, zellij or screen, and neither is native iTerm2 GIF playback
- **Links can lead anywhere in the document's repository.** A link containing `..` was refused, so `docs/guide.md` could not follow `../README.md` back, and following a link into a subdirectory moved the boundary down with it. Links now resolve within the git work tree the document is in, or the directory treemd was opened on when there is none. A link starting with `/` is relative to that root, the way GitHub reads it, and a symlink is followed if it points inside it. Opening a file from the file picker sets the root anew
- **A nested list is its own `.list` entry.** It used to be text in its parent item's `.content`, so `- outer` holding `- inner` reported one list whose item read `outer` plus the inner line. It now reports two lists of one item each. Anything reading `.content` for nested items needs updating
- **turbovault-parser 2.1.0 to 4.0.1.** The 3.0.0 and 4.0.0 majors are the MCP server's tool surface and do not change the parser API treemd uses. Nested lists are real blocks since 2.2.0 ([turbovault#79](https://github.com/Epistates/turbovault/issues/79)), with the quoted continuation fix above. Since 3.3.0 a heading's image is no longer part of its text, so `# Title ![a](a.png)` is `Title` in the outline, `--list`, `.h1` and its anchor, where it read `Title a` ([turbovault#78](https://github.com/Epistates/turbovault/issues/78)); 3.3.0 also makes deeply nested lists linear to parse. 4.0.1 ([turbovault#120](https://github.com/Epistates/turbovault/pull/120)) takes a code block's language from the first word of its info string, so a rustdoc ` ```rust,no_run ` block is highlighted as Rust and found by `.code[rust]`; closes an empty fenced block, which swallowed the paragraph after it; and keeps a table's cells inside a blockquote, where they came out empty
- **ratatui-image 11.0.8 to 11.1.0**, and every other dependency to its latest compatible release. That moves wayland-scanner off quick-xml 0.39, so [RUSTSEC-2026-0194](https://rustsec.org/advisories/RUSTSEC-2026-0194) and [RUSTSEC-2026-0195](https://rustsec.org/advisories/RUSTSEC-2026-0195) no longer apply and the audit runs with no ignores
- **GIFs in the Kitty graphics protocol are animated by treemd rather than by the terminal.** The native path sent every frame to replace frame one rather than add a frame, and sized the image from its screen position, so it only ever showed a stretched last frame; it also needed every frame decoded in memory up front. Playback now goes through ratatui-image like every other terminal. iTerm2 still animates the original file natively
- **A small mermaid diagram is enlarged at most 2x** instead of being stretched to fill the pane, so a two-node diagram no longer takes up dozens of rows
- **Query errors exit 3 or 5, as in jq.** A query that does not parse exits 3, and one that fails while running exits 5. Both exited 1, which `-e` also uses for no results, so a script could not tell a typo from an empty match. An unknown `--query-output` format is a usage error, exit 2
- **Arithmetic follows jq.** An operator its operands do not support is an error: `"a" - 1`, `{} + 1` and `-"a"` gave `null`, or for `+` the two values' text run together (`.text + 1` was `Intro1`), so a typo passed as a result. `+` now also merges objects and treats `null` as nothing to add, `-` removes items from an array, `/` splits a string, and `%` works on whole numbers (`5.9 % 3` is `2`). `tostring` turns a number into text for joining: `.text + " " + (.level | tostring)`
- **A slice of an array is an array, and a missing key is `null`, as in jq.** `.fm.tags[1:]` was a stream of the tags, so `| count` counted 1; an index past the end of an array gave nothing rather than `null`; and a key the front matter does not have was an error, so `.fm.draft // false` failed on a page without `draft`. An element's properties are fixed, so `.h | .txt` is still an error. A slice of selector results, such as `.h2[0:3]`, is still a stream, and a string now slices by character
- **`not .level == 2` means `not (.level == 2)`.** The prefix `not` bound tightest, so it read as `(not .level) == 2`, which is never true
- **`.h | count > 3` gives one answer.** A stage that starts with a collection function works on the whole stream, as the bare function does; it ran once per value and printed `false` for each heading. `null | length` is 0, as in jq, not 1
- **`--query-output json` and `json-pretty` always print an array.** One result printed as a bare value and several as an array, so `.link` and `.link[0]` produced different shapes and a script had to guess which it would get. Every result set is now an array, `[]` when there are no results. Anything that read a single result as a bare object needs to take the first element. `jsonl` is unchanged, one value per line

### Documentation

- **The README is rewritten.** It opens with a screenshot of the current UI and a gallery of themes, both rendered by the test suite, in place of a 4.3 MB recording of the old one. It lists every key the TUI binds, `Ctrl+l`, `Ctrl+z` undo, link search and the file picker's keys among those it missed, and every config setting with its default. Callouts were listed as planned though they ship, `/` searches the current section rather than the whole document, `tree_style` defaults to `compact` and only affects `--tree`, and on macOS `~/.config/treemd/config.toml` is used when it exists. The roadmap and the comparison table, both out of date, are gone
- **`--help` keeps its lists as written.** clap joined the example lines and value lists into one run-on line. `--color-mode` lists `none`, `--query-output` names `json-pretty`, and `-o` describes its values once
- **`--query-help` covers the whole language.** It listed `any` and `all` as taking no argument, called `.h2["Installation"]` an exact match when it ignores case, and left out `.para`, `.frontmatter`, `keys`, `values`, `has`, `type`, `empty`, the operators, `//`, conditionals and object construction
- **The query guide describes the language that ships.** It claimed to be verified against 0.7.0, listed a REPL and shell completion for query syntax as done, documented `.content` as both including and excluding subsections (it includes them), and gave a grammar in which a comma bound tighter than a pipe and a `regex` production that does not exist. The grammar now matches the parser, and the guide covers streams and collection functions, selectors after a pipe, operators and the JSON array output
- **`docs/QUERY_IMPLEMENTATION.md` is removed.** It was the design written before the query engine existed and described a different one, built on pulldown-cmark, logos and rustyline with a `--repl` flag. Nothing linked to it. The query guide and `src/query` are the reference
- **The agent skill describes `-s`, `--filter` and `position.line` correctly.** It said `-s` needs an exact match (it ignores case), called `--filter` fuzzy (it is a case-insensitive substring), and said `-o json`'s `position.line` carries the same information as `-n` (it is the line the section body starts on, below the heading). Its `jq` examples read JSON query output as a bare object; they take the first element of the array now, and its tql reference matches `--query-help`. It also listed eight of the themes, promised a multi-file picker for `treemd *.md`, and said `-o` is ignored beside `-s` or `-q`, where it is a usage error
- **The library docs show only the parser and the query language.** The `config`, `input`, `keybindings` and `tui` modules, and the `App` and `Config` re-exports, exist for the `treemd` binary but were documented as library API. They remain public, so nothing that uses them breaks, but are hidden from docs.rs and may change in any release

### Internal

- **`app.rs` is split by concern, and what has the keyboard is decided in one place.** The 7,800-line file is now `src/tui/app/`, with key dispatch, the outline, search, the palette, link navigation, the file picker, editing, interactive mode and images each in a module of their own. Help and the theme picker are one `overlay`, the outline search is one `OutlineSearch` state instead of two flags, and typing, pasting and Backspace all ask the keybinding mode which field they go to, rather than each checking the flags again
- **Property tests over generated input.** `tests/properties.rs` parses generated documents built from the constructs that have broken before and runs generated queries against them, neither of which may panic. The content pane's wrapping is held to never exceeding the pane or losing text, and a table edit to changing one line and undoing exactly. That last one found the pipe-less header bug above. `PROPTEST_CASES` sets how long they search
- **The integration tests clean up after themselves.** Each run left a temporary directory per test behind
- **Screenshots of every screen in every theme.** `just screenshots` renders eight screens in each theme, in monochrome and in a 60-column terminal as SVGs, to review a UI change across all of them. `just readme-images` makes the README's images from them
- **The Linux glibc binaries run on glibc 2.28 and newer.** They were built on the newest Ubuntu runner and needed its glibc, 2.39, so the 0.9.1 downloads failed with "GLIBC_2.39 not found" on Debian 12, Ubuntu 22.04 and RHEL 9. Both are now built with cargo-zigbuild against glibc 2.28, a release fails if either uses a newer glibc symbol, and the x86_64 one is run in Debian 10 before it ships
- **A release cannot ship with a target missing.** Packaging checks that all seven binaries are there, and build artifacts are kept for a week rather than a day, so one target can be rebuilt later without the others expiring. Every job has a time limit, and the release packaging also runs on every pull request, twice, to show it works and gives the same bytes
- **`just release-preflight` checks that the commit being tagged is `origin/main`**, so a tag cannot carry unpushed local commits, and `just release-tag` says when to publish to crates.io: after the release workflow passes
- **Every GitHub Action is pinned to a commit SHA.** A tag such as `@v7` can be moved to different code after the fact, and the release workflow runs with write access and the signing secrets. Dependabot keeps the pins and their version comments current. `cross` is installed with `--locked` too
- **cargo-deny replaces cargo-audit in CI.** It reads the same RustSec advisories, with no ignores, and also holds dependencies to an allow-list of licenses, to crates.io as the only source, and to no `*` version requirements. `deny.toml` has the rules and `just deny` runs them locally
- **Every pull request builds the musl binary and runs it on Alpine.** It was only built at release time, after the tag was pushed, so a musl breakage like [#42](https://github.com/Epistates/treemd/issues/42) could only be found in a release. `scripts/smoke-test.sh` checks that a binary starts, reports its version and lists a document's headings exactly
- **A release builds nothing until CI passes on the tagged commit.** A tag push used to build and publish straight away, whatever state the commit was in, and a tag cannot be re-cut. The release workflow now runs the full CI suite on that commit first, and its preflight and `just release-preflight` both run `cargo publish --dry-run --locked`
- **A tagged release refuses to ship an unsigned or unnotarized macOS binary.** A failed certificate import used to fall back to ad-hoc signing and publish anyway, and a notarization Apple rejected still passed because `notarytool` exits 0 either way. On a tag both now fail the run; ad-hoc signing is left for manual runs without the secrets. The secrets reach the script through `env:` rather than being pasted into it
- **Each release binary is run before it ships.** `--version` and a heading listing run on Linux x86_64, macOS (x86_64 under Rosetta when the runner has it), Windows, and for x86_64 musl inside an Alpine container. The aarch64 Linux builds are cross-compiled on x86_64 runners and are not run
- **Release archives are reproducible and include the man page and license.** Every archive is now assembled in one job by `scripts/package-release.sh`, with timestamps from the release commit, fixed owners, order and modes, and `gzip -n`, rather than by each runner's own `tar` or `Compress-Archive`. The `.tar.gz` archives gain `treemd.1` and every archive gains `LICENSE`; the binary keeps its name and place. `SHA256SUMS` is generated with errors failing the run, where `|| true` used to hide them. treemd only has dynamic shell completions, which call the installed binary at completion time, so there are no static completion files to ship
- **Release archives carry signed build provenance.** Each archive in `SHA256SUMS` gets a GitHub artifact attestation naming the workflow, commit and tag it was built from, checkable with `gh attestation verify`. Only the packaging job can request the signing token
- **`scripts/build-all.sh` is removed.** It had drifted from the release workflow, never built the musl targets, could not build the macOS and Windows targets from a single host, and piped every build through `head -20`, which hid failures. The release workflow is the one reference for building each target

## [0.9.1] - 2026-09-14

### Fixed

- **Images inside a list item are drawn.** `- item ![a](a.png)` rendered the text and nothing else, and the image was not selectable. The list renderer drops images from its inline run on the grounds that they are drawn separately, which was true while the parser hoisted a list item's image out to a top-level block; since 2.0.0 it correctly keeps the image in the item, so nothing picked it up. The item now reserves the same placeholder rows a paragraph does, registers the image in the element index, and the existing image pass draws into them ([#87](https://github.com/Epistates/treemd/issues/87))
- **A nested paragraph or list is no longer measured as if it reserved image rows.** Only a top-level block reserves them, so counting a nested one that way overstated its height by thirteen rows and pushed everything below it out of position

### Internal

- **The renderer is checked against the line count that production actually uses.** The check previously compared against `count_block_lines`, which the live path does not call for a top-level list, paragraph or image, so those three were being validated against a function that never measures them. `index_elements` now records the rows it walked and the test compares that

## [0.9.0] - 2026-09-14

turbovault-parser 2.1.0, which closes every parser defect reported from here since 0.7.0.

### Fixed

- **Images and links inside a blockquote keep their destination.** `> ![a](a.png)` was not reported by `.img` at all, and `> [t](url)` kept its text but lost its URL. A blockquote was rebuilt from raw text and re-parsed in a pass that flattened inline elements, so both were gone before treemd saw the block
- **A fenced block following a list inside a blockquote is reported again.** It was dropped and its text merged into the quote, so on ratatui's changelog `.code` lost five real blocks and gained three whose content was prose. This was the one content regression in the 0.8.0 upgrade
- **Code blocks report real line numbers.** `.start_line` and `.end_line` are now the opening and closing fence rows of the document, counting from 1. A block inside a blockquote reported `0` for both, and a block inside a list item reported a position relative to the item rather than the document, so `select(.start_line > N)` and any jump-to-line were wrong for both
- **A heading image keeps its alt text.** `# Title ![a](a.png)` gave the image an empty `alt`
- **A list item inside a blockquote keeps its own text.** It came back empty

### Changed

- **`.img` reports more images than before** on documents with quoted images, and **`.code` line numbers differ from 0.8.x**, where they were relative or zero. Anything pinning those values needs regenerating
- **turbovault-parser 2.0.0 to 2.1.0**, which also drops the `windows-core` dependency chain
- **rustls 0.23.42 to 0.23.45**, clearing [RUSTSEC-2026-0285](https://rustsec.org/advisories/RUSTSEC-2026-0285), where TLS 1.3 handshake messages were accepted across encryption level boundaries. Reached through `ureq`, so it affects fetching a document over HTTPS

### Known issues

- **A heading image's alt is also copied into the heading text**, so `# Title ![a](a.png)` reports `.h1` as `Title a` and generates the anchor `title-a`. The image itself is correct. Tracked at [turbovault#78](https://github.com/Epistates/turbovault/issues/78)
- **A list item's indented continuation inside a blockquote is joined without a separator**, so `> - step` followed by an indented `text` reports `steptext`. The same list outside a quote is correct. Tracked at [turbovault#77](https://github.com/Epistates/turbovault/issues/77)

## [0.8.2] - 2026-09-13

### Fixed

- **A list nested inside a blockquote or a `<details>` no longer mispositions what follows it.** Its height was measured as one row per item, ignoring both the extra lines a nested item adds to an item's content and the nested blocks the renderer draws underneath it. `1. step` holding a fenced block draws four rows and was counted as one, so selecting anything below the list scrolled to the wrong offset, and the error accumulated down the document. A top-level list was already measured correctly by `index_elements`, which is why this only showed up nested ([#88](https://github.com/Epistates/treemd/issues/88))

### Internal

- **The line counter is now checked against the renderer for every construct.** Element line ranges come from the counter and the viewport scrolls to them, so the two disagreeing is what mispositioning is. Two bugs of that shape have shipped, a callout holding a fenced block and now a list holding one, both invisible because nothing compared the numbers. The test measures the same document both ways across twenty constructs and prints any that differ

## [0.8.1] - 2026-09-12

No behaviour changes. Documents a regression found after 0.8.0 shipped, and adds the test that would have caught it.

### Documentation

- **A fenced block that follows a list inside a blockquote is dropped**, and its text is merged into the quote's content. Found by building 0.7.0 and 0.8.0 and comparing their output across 82 documents, which is the only content-level regression in that upgrade. The failure is worse than a gap, because the text resurfaces as another block's content: on ratatui's changelog, `.code` loses five real blocks and gains three holding prose. A paragraph between the list and the fence avoids it. Tracked at [turbovault#71](https://github.com/Epistates/turbovault/issues/71) and recorded in the query guide

### Internal

- **A contract test pins what treemd extracts from every construct that has broken here**, as one snapshot rather than a set of properties. Three bugs shipped from this repo while the suite was green, each time because the assertions were narrower than the failure. The snapshot fails on any change to what the parser reports, including changes nobody thought to assert, and prints the changed lines. An upstream fix fails it too, which is the intended signal to update the docs that describe the old behaviour

## [0.8.0] - 2026-09-10

### Fixed

- **Multi-line callouts no longer collapse into their title.** `> [!NOTE] Heads up` followed by more quoted lines rendered as `▌ ℹ Heads upSome text.More text.`, because the parser joined a blockquote's body lines with no separator and the callout renderer takes the first line as its marker. Every callout longer than one line was affected
- **Code blocks inside a callout render inside it.** A fenced block in a blockquote was emitted as a top-level sibling ahead of the quote, so it appeared above the `▌ ℹ` header instead of within the callout
- **Images wrapped in a link reach `.img` and `stats`.** `[![badge](b.png)](https://ci.example)` was dropped outright, so a README badge row reported zero images
- **Image titles are their own field.** `![a](x.png "Title")` put `x.png "Title"` into `.src` and left `.title` empty, rather than splitting the two. A destination containing spaces keeps both
- **List item images are reported the same tight or loose.** A list item's images now come from its inline run, so whether a blank line sits between items no longer changes what `.img` returns, and the item keeps its own text
- **A callout holding a fenced block scrolls to the right offset.** A callout is drawn from the blockquote's raw content, one row per line, but its height was measured from its nested blocks, which counts a fenced block as three rows rather than the five it draws. Reachable only once the parser stopped hoisting that block out of the quote, so it arrived with the upgrade
- **An image in a multi-block list item is reported once, not twice.** A list item's inline run already carries every image in the item, including those inside its nested blocks, so collecting from both reported each one twice. `- item` followed by an indented `![a](a.png)` returned two entries from `.img` and counted two in `stats`

### Changed

- **turbovault-parser 1.6.0 to 2.0.0**, which is where all five fixes above come from. See its [2.0.0 notes](https://github.com/Epistates/turbovault/blob/main/CHANGELOG.md) for the full list
- **An image in a list item no longer draws in the TUI.** Until now the parser hoisted it out to the top level, where it drew as a full image detached from the list it belonged to. It stays in the item now, and the list renderer has no inline image support, so nothing draws it and it is no longer selectable. `.img`, `stats` and every other query report it correctly. Tracked at [#87](https://github.com/Epistates/treemd/issues/87)
- **A fenced block inside a callout renders as verbatim text rather than highlighted code**, and is no longer selectable in interactive mode. It used to escape the quote and render as a real code block above the callout header. Inside the quote it is drawn from the callout's raw content, with the fence rows kept intact rather than being read as inline-code delimiters

### Known issues

All in the parser rather than here:

- **A fenced block that follows a list inside a blockquote is dropped**, and its text is merged into the quote's content with no separator. Worse than a gap, because the text resurfaces as another block's content: on ratatui's changelog, `.code` loses five real blocks and gains three whose content is prose. A paragraph between the list and the fence avoids it, and the fence is fine in any other position. This is a regression against 0.7.0, found comparing the two builds across 82 documents, and it is the only content-level difference in the upgrade that is not a fix. Tracked at [turbovault#71](https://github.com/Epistates/turbovault/issues/71)

The rest are tracked at [turbovault#68](https://github.com/Epistates/turbovault/issues/68):

- **Images and links inside a blockquote lose their destination.** `> ![a](a.png)` is not reported by `.img`. A blockquote is rebuilt from its raw text and re-parsed, and that pass flattens inline elements to plain text. 1.6.0 masked this by also hoisting a copy of the image out of the quote, which 2.0.0 correctly stopped doing
- **A fenced block inside a blockquote reports `start_line` and `end_line` as `0`**, because the quote fragment is re-parsed from line zero. Any `.code | select(.start_line > N)` filter treats it as sitting before the document starts
- **An image in a heading loses its alt text**, and that text is appended to the heading instead: `# Title ![a](a.png)` reports `.h1` as `Title a` and gives the image an empty `alt`. The `src` is correct. This one predates 2.0.0

## [0.7.0] - 2026-08-26

### Added

- **`-n` / `--line-numbers`** - `--list` and `--tree` can now append each heading's `[start-end]` line range in plain output, so a section can be fetched by line range instead of loaded in full, which keeps LLM context small
- **Code block fence and background options** - `[content] code_fences` takes `full` (unchanged), `label` (a dim language name above the block, no closing row), or `none`. Fence rows are dropped rather than hidden, so they cost no vertical space. `[theme] code_block_bg` overrides the block background, or `"none"` disables it
- **Terminal-native GIF playback** - Kitty and iTerm2 now animate GIFs themselves. iTerm2 receives the original file over a chunked multipart OSC transfer, so playback stays smooth and the TUI cursor is left undisturbed
- **Bracketed paste** - Pasted text arrives as a single event and is sanitized before reaching an input field, so escape sequences in a paste can never trigger keybindings
- **Agent skill definition** - `skills/treemd/` documents the CLI and tql for coding agents, so they can survey and extract from large markdown files without loading them whole

### Changed

- **Code blocks are painted with the code theme's background** - Only syntect token foregrounds were used before, so a code theme's background was discarded and blocks had no way to stand out from surrounding prose. The background now covers the full block width, padding included, and can be overridden or turned off with `[theme] code_block_bg`
- **Image encoding moved off the render path** - A single shared background worker prepares resize/encode work while rendering continues with the last completed frame; a generation counter discards results that a newer image or terminal size has superseded
- **Inline GIFs stream instead of buffering every frame** - Inline playback retains one compositing canvas and decoder rather than expanding long recordings into hundreds of full-size RGBA frames, and the decoded-protocol cache is now a bounded LRU
- **Release builds unwind on panic** - The release profile no longer aborts, so panic isolation around third-party image and render work can report an error instead of terminating the TUI
- **ratatui is built without default features** - Only `crossterm_0_29`, `layout-cache`, and `unstable-rendered-line-info` are enabled
- **The query-language guide now marks what is unimplemented** - `docs/QUERY_LANGUAGE.md` was a design spec presented as a reference; every construct in it was checked against the engine, and the navigation functions, regex filters, parenthesized commas, and property-projection shorthand are now labelled with the working alternative. Its error-message and output-format examples were replaced with real output, including the fact that `-o` is silently ignored alongside `-q`

### Fixed

- **Code block rows rendered a cell narrower than the fence rows around them** - Syntect's line iterator keeps the trailing newline, and it was going into the span verbatim. `unicode-width` counts `\n` as a cell, so every code row measured one wider than it drew and the background padding came up one short, leaving a ragged right edge visible whenever the block background was on ([#75](https://github.com/Epistates/treemd/issues/75))
- **Wide tables crushed every column instead of the ones with surplus** - Columns were scaled by a shared ratio, which takes the same fraction from each and so drove narrow columns to the floor while a dominant column kept most of its width. A two-character `ID` header ended up stacked vertically beside a description column still 64 cells wide. Space is now taken from the widest columns first, so narrow ones are untouched until every wider column has come down to their size ([#78](https://github.com/Epistates/treemd/issues/78))
- **Stripping table padding took space from cell text rather than from decoration** - `render_table_row` always reserves one space either side when wrapping, so removing padding from the column width silently cost two cells of content per column. Padding now stays inside the width throughout fitting
- **Code was the only part of the UI still emitting truecolor on 256-color terminals** - Syntect themes are always 24-bit, and neither the token foregrounds nor the code block background went through `rgb_to_256`, so `color_mode = "256"` quantized everything except code. Both are now quantized in one place in the highlighter, rather than the config-supplied background being converted separately in `App::new`
- **`.code[lang]` selected by body text instead of language** - `.code[rust]` matched any block whose body mentioned "rust" while missing blocks actually tagged `rust`; language filters are now whole-string and case-insensitive, and block bodies remain searchable through `select(contains(...))`
- **`.img` reported almost no images** - Only images in tight list items were found, because a standalone `![alt](src)` is a paragraph containing an inline image and only top-level image blocks were collected. Images written standalone, inline in a sentence, in a heading, and in a blockquote now reach `.img` and `stats`
- **Front matter was invisible to map builtins** - `keys`, `values`, `has`, `count`, and `empty` matched only object literals, so `.frontmatter | keys` returned nothing and `has("draft")` was `false` for a key that existed
- **Animated GIFs flickered in the image viewer** - The still image now stays in Ratatui's buffer once a terminal takes over animation, so a title redraw no longer paints clearing cells across the native animation, and native playback waits for the first encoded frame
- **Terminal state could leak on exit** - Shutdown and the panic hook now disable bracketed paste alongside mouse capture and the alternate screen

## [0.6.0] - 2026-07-22

### Added

- **Remote Markdown documents** - Open `https://` URLs directly or use `github:owner/repo` shorthand to browse a repository's README
- **GFM and Obsidian callouts** - Render blockquote callouts such as `> [!NOTE]` with dedicated labels and styling
- **Generated man pages** - `treemd --man-page` prints a complete manual page suitable for installation with `man`
- **Query-language documentation and integration coverage** - Added user and implementation guides plus end-to-end fixtures for selectors, pipelines, expressions, and section extraction

### Changed

- **Query evaluation and section extraction were unified** - Chained selectors and pipelines now preserve their input context, while all heading-based extraction uses the parser's byte offsets and code-block-aware structure
- **Interactive editing is transactional** - Checkbox and table edits are computed by pure, fence-aware transforms and recorded only after a successful edit; live reload refuses to overwrite buffered changes
- **TUI interaction was modernized** - `Esc` consistently backs out, `q` quits, text-entry fields share editing shortcuts, status messages have a unified lifecycle, and help/footer/palette content follows the active keybindings and theme
- **Dependencies were refreshed** - Updated the full lockfile, including `turbovault-parser` 1.6, `clap_mangen` 0.3, `mermaid-rs-renderer` 0.3, `regex` 1.13, and `open` 5.4
- **Release automation was hardened** - CI now covers Rust 1.90, default/all/minimal feature sets, strict Clippy and formatting, package validation, dependency auditing, and locked release builds across Linux, macOS, and Windows; weekly Cargo and GitHub Actions updates are enabled

### Fixed

- **Query-language correctness** - Fixed chained selectors, object-expression context, subtraction lexing, malformed-number errors, `elif` parsing, array indexing, per-element `any`/`all`/`sort_by`/`group_by`, Unicode string lengths, oversized repetition, invalid regular expressions, and recursion-depth handling
- **Missing and incorrectly scoped selectors** - Implemented paragraph, blockquote, and frontmatter selectors, and constrained code/link descendant queries to their parent section
- **Markdown section edge cases** - CRLF input, setext headings, tilde fences, indented heading-like text in code, headings at EOF, and documents without ATX headings no longer panic or produce incorrect sections
- **Buffered edits could be lost** - External file changes can no longer silently discard unsaved table edits
- **Checkbox and table edits could target or rewrite the wrong content** - Checkbox toggles now respect the current section, list marker, occurrence, state, and fenced code; table edits preserve escaped pipes, CRLF, trailing newlines, and table boundaries
- **Unicode and very wide terminals could panic** - Display truncation is now Unicode-width-aware and popup/modal sizing avoids `u16` overflow
- **TUI correctness regressions** - Fixed wikilink subdirectory creation, editor mouse-capture handoff, table line counting, outline filter counts, and modifier chords inserting literal characters
- **Markdown fixtures were unintentionally ignored** - Narrowed the repository's Markdown ignore rules so documentation and regression fixtures are tracked

## [0.5.12] - 2026-06-06

### Added

- **Toggle mouse capture for text selection** - New `M` shortcut and `:toggle mouse capture` palette command release the mouse so the terminal's native click-drag selection works for copying arbitrary text; toggle back to restore scroll-wheel navigation. The README also documents the `Shift`+drag bypass supported by most terminals
- **Toggle heading markers in outline** - New `outline_heading_markers` config option, `#` keyboard shortcut, and `:toggle heading markers` palette command to show/hide `#`/`##`/`###` level prefixes in the outline sidebar (default: true) ([#57](https://github.com/Epistates/treemd/pull/57)), thanks to [@alisaifee](https://github.com/alisaifee)

### Fixed

- **Table copy keys did nothing useful** - In interactive table mode `y`/`Y`/`r` had been silently rebound to generic copy/raw-source actions during the action-dispatch refactor, so cell, row, and copy-as-markdown copy were inoperative. Restored via dedicated `CopyTableCell`/`CopyTableRow`/`CopyTableMarkdown` actions wired to the existing handlers, with a regression test
- **Inline backticks render as plain text** - Inline code in table cells/headers, headings, and blockquotes now renders as styled inline code via `format_inline_markdown()` instead of literal backticks ([#51](https://github.com/Epistates/treemd/issues/51), [#53](https://github.com/Epistates/treemd/pull/53)). Resolves the known issue carried in 0.5.11; requires `turbovault-parser` 1.5.0
- **Navigation to duplicate headings** - Selecting an outline entry whose text appears multiple times always jumped to the first occurrence. `HeadingNode`/`OutlineItem` now carry a position index, and all content-extraction, selection-restore, and rendering paths resolve by index. `extract_section(text)` is preserved for the CLI `--section` flag, delegating to a new `extract_section_at_index()` ([#56](https://github.com/Epistates/treemd/pull/56)), thanks to [@alisaifee](https://github.com/alisaifee)
- **snake_case corruption in subscript rendering** - Terms like `i_am_a_snake` were mangled because `_x` was always treated as a LaTeX subscript. Subscript conversion now applies to `_{x}` unconditionally and to bare `_x` only when not mid-identifier ([#58](https://github.com/Epistates/treemd/pull/58)), thanks to [@alisaifee](https://github.com/alisaifee)
- **Mermaid image sizing and scrolling** - Mermaid diagrams now expand to fit terminal width and scroll correctly ([#53](https://github.com/Epistates/treemd/pull/53))

### Changed

- **Trimmed image format dependencies** - `ratatui-image` 10 → 11 (dropped `image-defaults`) and `image` now opts into only the needed decoders (`png`, `jpeg`, `gif`, `webp`, `bmp`, `ico`, `tiff`), substantially shrinking the dependency tree
- **Upgraded parser dependencies** - `turbovault-parser` 1.4.1 → 1.5.0 and `turbovault-core` 1.4.1 → 1.5.0, plus transitive refreshes
- **Removed outline auto-hide** - Dropped the logic that auto-hid the outline when a directory contained few files; outline visibility is now driven solely by user toggle/config
- **Hardened rendering and TTY handling** - Tightened audit findings surfaced during PR #53 review across the CLI, table, and TUI rendering paths

## [0.5.11] - 2026-04-28

### Fixed

- **Toggle details no-op after section navigation** - In interactive mode, pressing Enter on certain `<details>` blocks reported "✓ Toggled details" but produced no visible change. `InteractiveState::element_states` is keyed only by `ElementId { block_idx, sub_idx }`, so a previous section's `Table` state at a given `block_idx` silently blocked a fresh `Details` from initializing at the same key (the indexer used `HashMap::entry().or_insert()`, a no-op when present). `toggle_details` then matched no `Details` variant and silently failed. Indexer now overwrites stale wrong-variant entries while preserving same-section toggle state. Regression test added.
- **`--filter` and `--level` ignored in `--tree` mode** - CLI now honors both flags when rendering the tree output (c3c3fcd)
- **`--at-line` not wired up; `-s` mismatched formatted headings** - `--at-line` resolves to the enclosing heading; section selection (`-s`) now matches headings that contain inline formatting (36c4e60)

### Changed

- **Upgraded all dependencies to latest** - Refreshed `clap_complete` 4.6.2 → 4.6.3, `mermaid-rs-renderer` 0.2.1 → 0.2.2, `turbovault-parser` 1.4.0 → 1.4.1, `turbovault-core` 1.4.0 → 1.4.1, `open` 5.3.3 → 5.3.4, plus transitive refreshes (`plist`, `wasm-bindgen`, `tokio`, `libc`, `js-sys`, `cc`, etc.)

### Tests

- Added end-to-end CLI integration suite covering `--tree`, `--list`, `--filter`, `--level`, `--at-line`, and `-s` (471d9d5)
- Added coverage for JSON output builder and config loading (ef250da)
- Added coverage for document tree/search and palette command matching (f185c4b)

### Known Issues

- Inline backticks render as plain text instead of styled inline code in tables, headings, and blockquotes ([#51](https://github.com/Epistates/treemd/issues/51)). Fix in flight via [#53](https://github.com/Epistates/treemd/pull/53), pending companion changes in `turbovault-parser`.

## [0.5.10] - 2026-04-16

### Added

- **Toggle hidden files and directories in file picker** - Press `h` in the file picker to toggle visibility of dot-prefixed files and directories (e.g. `.obsidian/`, `.notes.md`); rebindable via the keybindings config ([#52](https://github.com/Epistates/treemd/pull/52)), thanks to [@ktaka-ccmp](https://github.com/ktaka-ccmp) for the original directory-toggle implementation, extended in follow-up to cover hidden files as well

### Fixed

- **Content height u16 truncation** - Changed `content_height` from `u16` to `usize` to prevent silent overflow on documents with >65535 rendered lines; scroll clamped at ratatui's u16 boundary
- **Terminal restoration when stdin is piped** - `disable_raw_mode` now fully restores the original termios saved during `enable_raw_mode`, instead of only re-setting ICANON/ECHO/ISIG (which left IEXTEN, ICRNL, OPOST, etc. cleared by `cfmakeraw`)
- **Table cell edit index using unreliable string search** - `calculate_current_table_index` now uses the heading's byte offset from the document structure instead of `content.find()`, which could match the wrong occurrence in documents with repeated section text
- **Panic on stdin read during terminal warning** - Replaced `stdin().read().unwrap()` with non-panicking variant
- **Silent config parse failure** - Malformed `config.toml` now prints a warning instead of silently falling back to defaults

### Changed

- **Upgraded all dependencies to latest** - Major: `resvg` 0.44 → 0.47. Minor: `clap`/`clap_complete` 4.5 → 4.6, `indextree` 4.7 → 4.8, `indexmap` 2.13 → 2.14, `tempfile` 3.26 → 3.27, `toml` 1.0 → 1.1, `notify` 8.0 → 8.2. Plus refreshed transitive deps (`image`, `uuid`, `wayland-*`, `wasm-bindgen`, `zerocopy`, etc.)
- **Extracted `current_section_content()` helper** - Deduplicated 9 instances of the section-content-extraction pattern across `app.rs` (-70 lines)
- **Extracted `resolve_relative_file_link()` helper** - Deduplicated identical relative-file-link resolution logic between `follow_selected_link` and `follow_link_from_interactive` (-50 lines)
- **Extracted `with_tty_stdin()` helper in tty.rs** - Deduplicated fd-swap logic shared by `read_event` and `poll_event` (-40 lines)
- **Removed `debug_output.txt` from git tracking** - Added to `.gitignore`

## [0.5.9] - 2026-03-04

### Added

- **Dynamic help text** - Help popup now displays actual configured keybindings instead of hardcoded key strings ([#47](https://github.com/Epistates/treemd/pull/47))
  - User-customized keybindings are reflected in the help menu at render time
  - Structured `HelpLine` enum replaces raw string-based help entries

- **`Noop` action for keybinding customization** - Users can unbind keys by mapping them to `Noop` in their config ([#46](https://github.com/Epistates/treemd/pull/46))
  - `Noop` entries are automatically filtered from the help popup

- **Regression tests for keybinding system** - Added tests for user config override, `Noop` unbinding, clone preservation, and help entry filtering

### Fixed

- **Keybinding config merging** - User-defined keybindings now correctly override defaults ([#46](https://github.com/Epistates/treemd/pull/46))
  - Previously, defaults were inserted first in the dispatch `Vec` and matched before user overrides
  - New approach replaces matching default bindings in-place, preserving user precedence

- **`Clone` for `Keybindings` discarded user config** - `clone()` always returned default keybindings; now properly clones binding state

- **Wrong action in help for "Exit interactive mode"** - Help text used `Quit` (which exits the app) instead of `ExitMode` for table navigation exit

- **Duplicate `t` keybinding** - Both `ToggleTodoFilter` and `ToggleThemePicker` were bound to `t` in Normal mode; `ToggleTodoFilter` moved to `T` (Shift+t)

- **Phantom `S` key in status bar** - "S or :w to save" referenced an unbound key; updated to ":w to save"

- **Editor in interactive mode** - `OpenInEditor` now jumps to the interactive element's source line instead of the selected heading ([#45](https://github.com/Epistates/treemd/issues/45))

- **File picker missing from help menu** - Added file picker entry to help text

- **Potential `usize` underflow in help text** - Key column width calculation now uses `saturating_sub`

## [0.5.8] - 2026-03-01

### Added

- **Folder navigation in file picker** - Browse directories without leaving the TUI ([#43](https://github.com/Epistates/treemd/issues/43))
  - Subdirectories shown at bottom of file picker with `[DIR]` prefix and separator
  - Press Enter on a directory to navigate into it
  - Press Backspace to go to parent directory (works in both browse and search modes)
  - Search filter applies to both files and directories

- **Auto-hide outline for single files** - Outline panel hides when directory contains 0-1 markdown files ([#43](https://github.com/Epistates/treemd/issues/43))
  - Automatically detected at startup and when navigating directories
  - Can still be toggled manually with keybinding

### Fixed

- **Table crash at wide terminals** - Fixed panic when rendering tables at terminal width >= 146 ([#43](https://github.com/Epistates/treemd/issues/43))
  - `MIN_COL_WIDTH` clamping could push total column width over budget after proportional shrink
  - Added iterative trim loop to guarantee convergence
  - Fixed infinite loop in padding reduction when `needed_reduction < col_count`

- **EOF scroll accuracy** - Scroll now stops precisely when last line reaches viewport bottom ([#43](https://github.com/Epistates/treemd/issues/43))
  - Uses ratatui's `Paragraph::line_count()` for accurate visual line count after word-wrapping
  - Previously used raw line count, causing ~22% premature stop on wrapped content
  - Consistent behavior across Down, Page Down, End, and all scroll methods

- **Inline LaTeX command filtering** - Commands now stripped when appearing inline, not just on their own line ([#43](https://github.com/Epistates/treemd/issues/43))
  - Handles: `\begin{...}`, `\end{...}`, `\fontsize{...}{...}`, `\pagestyle{...}`, `\setlength{...}`, `\usepackage{...}`, `\renewcommand{...}`, `\newcommand{...}`, `\sethlcolor{...}`, `\titlespacing{...}`, `\pagenumbering{...}`, `\thispagestyle{...}`, and more
  - Strips bare commands like `\Box$`, `\no`, `\yes` that produce no visible content
  - Inline font size commands (`\small`, `\large`, etc.) now removed when not on their own line

- **Gapless cursor** - Command palette cursor uses reverse-video space instead of `█` for gap-free rendering ([#43](https://github.com/Epistates/treemd/issues/43))

- **Image position misalignment** - Block images and paragraphs with inline images now reserve the correct number of placeholder lines in the interactive element indexer, matching the renderer (17 for block images, 14 for inline image paragraphs)

- **Images not loading with non-standard extensions** - Added `with_guessed_format()` to all image loading paths so content-type detection no longer relies solely on file extension

- **LaTeX subscript mangling code spans** - Inline code containing underscores (e.g., `` `post_tweet` ``) was corrupted by the LaTeX subscript converter, turning `_t` → `ₜ`, `_r` → `ᵣ`, etc.
  - Code spans (`` ` ``), double-backtick spans, and fenced code blocks are now protected from all LaTeX transformations
  - Fixes rendering of tables with code identifiers like `post_tweet`, `my_variable`, `some_function`

### Changed

- **Dependencies updated**
  - `ratatui` 0.30: added `unstable-rendered-line-info` feature for accurate line counting
  - `gif` 0.13 → 0.14
  - `strum` 0.27 → 0.28

### Technical

- **Performance: LaTeX regex caching** - All ~80 regex patterns in `strip_latex()` now compiled once via `OnceLock` (previously compiled every render frame)
- **Performance: Superscript/subscript lookup** - Replaced O(N) linear array scans with `match` jump tables
- **Performance: Directory scanning** - Single-pass classification using `entry.file_type()` instead of separate `is_file()`/`is_dir()` stat syscalls
- **Refactoring** - Extracted `max_content_scroll()`, `effective_picker_dir()`, `navigate_picker_to_dir()`, `is_markdown_extension()`, and `filter_by_name()` helpers to eliminate code duplication
- **Bug fix** - `scan_markdown_files()` now recognizes `.mdown` extension (was missing from file picker scan)
- **Performance: Image protocol caching** - Images are now decoded from disk once when elements are indexed, then cached as `StatefulProtocol` objects. Previously, every ~16ms render frame re-decoded and re-created protocols from disk.

## [0.5.7] - 2026-02-26

### Added

- **Home/End key bindings** - Navigate to first/last with Home/End keys ([#43](https://github.com/Epistates/treemd/issues/43))
  - Works in Normal, Interactive, Help, and FilePicker modes
  - Also added PageUp/PageDown bindings in Normal mode for consistency

- **Directory and multi-file support** - Open file picker with directory argument ([#43](https://github.com/Epistates/treemd/issues/43))
  - `treemd .` opens file picker in current directory
  - `treemd docs/` opens file picker in specified directory
  - Multiple file arguments supported (e.g., `treemd *.md`)

- **Compact tree style** - Gapless box-drawing characters for tree visualization ([#43](https://github.com/Epistates/treemd/issues/43))
  - Now uses `├──` instead of `├─ ` (connected, no gaps)
  - Config option `tree_style`: "compact" (default) or "spaced"
  - Works in both `--tree` CLI output and query tree output

- **Todo filter for outline** - Filter heading tree to show only headings with open todos ([#44](https://github.com/Epistates/treemd/issues/44))
  - Press `t` to toggle filtering by open todos (`- [ ]` or `* [ ]`)
  - Shows only headings that contain open todos (directly or in descendants)
  - Preserves hierarchy: parent headings shown if any child has todos
  - Status message shows count of headings with open todos

- **SOTA Content filtering** - Robust YAML frontmatter and LaTeX handling ([#43](https://github.com/Epistates/treemd/issues/43))
  - **Unicode Approximation**: LaTeX math symbols like `\alpha`, `\sum`, `\infty` are now rendered as readable Unicode (`α`, `∑`, `∞`) instead of being stripped.
  - **Superscript/Subscript support**: Common exponents and indices (like `x^2`, `n_i`) are converted to Unicode (`x²`, `nᵢ`).
  - **Environment Preservation**: Content inside LaTeX environments (like `equation` or `align`) is preserved while stripping the tags.
  - `hide_frontmatter` option strips `---\n...\n---` blocks at document start.
  - `hide_latex` option handles math and LaTeX commands robustly without "half measures".
  - Aggressive filtering remains available but the standard mode is now preferred.

- **Smart Responsive Tables** - Tables now wrap and collapse intelligently ([#43](https://github.com/Epistates/treemd/issues/43))
  - **Cell Wrapping**: Long content now wraps into multiple lines within columns, ensuring data remains readable even on narrow terminals.
  - **Content-weighted widths**: Uses 70% average + 30% max for fairer column distribution.
  - **Adaptive padding**: Dynamically reduces cell padding (2 → 1 → 0) to save space.
  - **Unicode ellipsis**: Optimized truncation using `…` for maximum information density.

- **File picker quit** - Press `q` to exit file picker dialog ([#43](https://github.com/Epistates/treemd/issues/43))

### Fixed

- **EOF scroll behavior** - Content no longer scrolls past the last line ([#43](https://github.com/Epistates/treemd/issues/43))
  - Now uses actual *rendered* line count (not raw markdown lines) for scroll limits
  - Scroll stops when last line is visible at bottom of viewport
  - Consistent behavior across all scroll methods (j/k, Page Up/Down, Home/End)

### Technical

- **Config additions** (`src/config.rs`)
  - Added `ContentConfig` struct with `hide_frontmatter`, `hide_latex`, `latex_aggressive` fields
  - Added `tree_style` field to `UiConfig` (defaults to "compact")
  - Added `is_compact_tree()` helper method to Config

- **Content filtering utilities** (`src/tui/ui/util.rs`)
  - Added `strip_frontmatter()` for YAML frontmatter removal
  - Added SOTA `strip_latex()` with Unicode symbol mapping and environment preservation
  - Added `wrap_text()` utility for Unicode-aware word wrapping
  - Added `filter_content()` combining all filters

- **Tree rendering** (`src/parser/document.rs`, `src/query/output.rs`)
  - Added `render_box_tree_styled()` method with compact parameter
  - Updated `format_tree_value()` to support compact mode

- **App state** (`src/tui/app.rs`)
  - Added `file_picker_dir` field for custom directory support
  - Added `should_hide_frontmatter()` and `should_hide_latex()` getters
  - Updated `scan_markdown_files()` to use custom directory

- **Table rendering** (`src/tui/ui/table.rs`, `src/tui/ui/mod.rs`)
  - Refactored `render_table_row` to return `Vec<Line>` for multi-line wrapping
  - Implemented smart wrapping logic using `util::wrap_text`
  - Propagated width adjustments through nested content structures
  - Comprehensive test updates for new wrapping behavior


## [0.5.6] - 2026-01-09

### Added

- **Image configuration** - Configure image rendering via `[image]` section in config
  - Specify preferred renderer: `renderer = "kitty"` or `renderer = "software"`
  - Add custom arguments: `args = ["--no-animations"]`
  - Example config:
    ```toml
    [image]
    renderer = "kitty"
    args = ["--no-animations"]
    ```

## [0.5.5] - 2026-01-02

### Added

- **Inline image rendering** - Full image support with Kitty graphics protocol ([#40](https://github.com/Epistates/treemd/issues/40))
  - Images render inline with markdown content using ratatui-image
  - Supports PNG, JPEG, GIF, WebP and other common formats
  - Image modal view - press Enter on an image in interactive mode for full-screen view
  - Press `q` to close image modal
  - Automatic image caching and lazy loading for performance
  - Works in Kitty, iTerm2, WezTerm, and other terminals with image protocol support
  - Fallback to halfblock Unicode rendering on unsupported terminals

- **GIF animation support** - Animated GIFs with playback controls
  - GIFs animate automatically in image modal view
  - Press `Space` to play/pause animation
  - Press `n` for next frame, `p` for previous frame (manual stepping)
  - First frame extraction with proper transparency handling
  - Software rendering mode for flicker-free animation

- **File picker on startup** - Interactive file picker when no file is specified
  - Fuzzy search through markdown files in current directory
  - Navigate with `j`/`k` or arrow keys
  - Press `Enter` to open selected file
  - Shows file list with real-time filtering

- **macOS XDG config path support** - `~/.config/treemd` now supported on macOS ([#41](https://github.com/Epistates/treemd/issues/41))
  - Checks `~/.config/treemd/config.toml` first on macOS
  - Falls back to `~/Library/Application Support/treemd/config.toml`
  - Enables easier dotfiles management and cross-platform config sharing

- **Alpine Linux support** - musl builds for Alpine and other musl-based distributions ([#42](https://github.com/Epistates/treemd/issues/42))
  - Added `x86_64-unknown-linux-musl` binary to releases
  - Added `aarch64-unknown-linux-musl` binary to releases
  - Statically-linked binaries work without glibc dependency

### Fixed

- **GIF animation flicker** - Eliminated flicker by pre-creating protocols and optimizing background clearing
- **Image rendering in normal mode** - Images now render correctly outside of interactive mode
- **Inline images in paragraphs** - Fixed detection of images within paragraph text
- **Theme preservation** - Theme colors maintained correctly during image rendering

### Technical

- **New modules**
  - `src/tui/kitty_animation.rs` - GIF animation state machine and frame management
  - `src/tui/image_cache.rs` - Image caching and lazy loading system

- **Dependencies**
  - Added `ratatui-image 10` for terminal image rendering
  - Added `image 0.25` for image processing
  - Added `gif 0.13` for GIF parsing and frame extraction

- **Release workflow**
  - Added musl targets (`x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`) to CI

## [0.5.4] - 2025-12-15

### Added

- **Navigation save confirmation** - Prompts before navigating away with unsaved changes
  - Triggered when pressing backspace to go back in file history
  - Also triggered when following links to other files
  - Dialog options:
    - `[y/Enter]` Save & Navigate - saves changes then navigates
    - `[d]` Discard & Navigate - discards changes and proceeds
    - `[q]` Discard & Quit - discards changes and exits
    - `[Esc]` Cancel - stays on current file

- **Quit without saving option** - Added to save before quit dialog
  - Press `[q]` to quit immediately without saving changes
  - Press `[y/Enter]` to save and quit (existing behavior)
  - Press `[Esc]` to cancel and stay (existing behavior)

- **Editor configuration** - Configure external editor via `[editor]` section in config
  - Specify preferred editor: `editor = "nvim"` or `editor_kind = "NeoVim"`
  - Add custom arguments: `args = ["--noplugin"]`
  - Uses [opensesame](https://crates.io/crates/opensesame) EditorConfig
  - Example config:
    ```toml
    [editor]
    editor = "nvim"
    args = ["--noplugin"]
    ```

### Changed

- **opensesame dependency** - Updated to use serde feature for config serialization

## [0.5.3] - 2025-12-13

### Added

- **Styled keybinding hints footer** - New context-aware footer bar showing relevant keybindings
  - Styled key badges with theme colors (`help_key_bg`, `help_key_fg`, `help_desc_fg`, `footer_bg`)
  - Hints update based on current mode (Normal, Interactive, LinkFollow, DocSearch, etc.)
  - Element-specific hints in interactive mode (Checkbox, Table, Link, Details, CodeBlock, Image)
  - Table mode shows cell navigation hints (j/k Row, h/l Col, e Edit, y Copy)

- **Vim-style count prefixes** - Repeat motions with numeric prefixes like vim
  - `5j` moves down 5 items, `10k` moves up 10 items
  - Works in Normal mode (outline/content navigation) and Interactive mode
  - Supports: j/k navigation, h/l table columns, content scrolling
  - `0` without count goes to first item (vim behavior preserved)
  - Link follow mode still uses `1-9` for direct link jumping

- **Collapse/Expand commands** - New command palette commands for outline management
  - `:collapse` / `:ca` - Collapse all headings with children
  - `:expand` / `:ea` - Expand all headings
  - `:collapse N` - Collapse all headings at level N (e.g., `:collapse 2` for h2)
  - `:expand N` - Expand all headings at level N
  - Status messages show count of affected headings

- **Inline HTML tag rendering** - Parse HTML tags in details block summaries
  - `<strong>`, `<b>` render as bold
  - `<em>`, `<i>` render as italic
  - `<code>` renders as inline code
  - No longer shows literal `<strong>` tags in rendered view

- **Nested interactive elements in details blocks** - Select elements inside expanded details
  - Tables, links, code blocks, images inside details are now selectable
  - Hierarchical status display: `▸Navigation > Table: 5×3`
  - Expansion state persists after exiting interactive mode

- **Safe edit buffer system** - Table cell edits are now buffered in memory instead of immediately written to file
  - Changes are applied to in-memory document for immediate display
  - Explicit save required with `:w` command to write changes to disk
  - Status shows "X unsaved change(s)" after edits
  - Prevents accidental data loss from unforeseen bugs

- **Save command (`:w`)** - New command to save pending edits
  - `:w`, `:write`, or `:save` writes all buffered edits to file atomically
  - Shows confirmation: "Saved X change(s) to filename.md"

- **Undo command (`:u` and `Ctrl+z`)** - Undo table cell edits before saving
  - `:u` or `:undo` in command palette undoes last edit
  - `Ctrl+z` keybinding in Interactive and InteractiveTable modes
  - Stack-based undo: each edit can be individually reverted
  - Shows remaining unsaved changes count after undo

- **Quit confirmation for unsaved changes** - Prompts before quitting with unsaved edits
  - Dialog shows number of unsaved changes
  - `Enter`/`y` saves changes and quits
  - `Escape` cancels and returns to normal mode

### Changed

- **Status bar shows context-aware position** - Position info based on focused pane
  - Outline focused: `[Outline] 3/15 (20%)` - heading position
  - Content focused: `[Content] Line 42 (35%)` - scroll position
  - Cleaner status bar without inline keybinding hints (moved to footer)

- **Esc key behavior in normal mode** - Shows helpful hint instead of doing nothing
  - Displays: "Press q to quit • : for commands • ? for help"
  - Guides new users on how to exit or access features

### Fixed

- **Table navigation in interactive mode** - j/k now moves cells when in table mode
  - Previously j/k moved between elements instead of table rows
  - Esc now exits table mode before exiting interactive mode

- **Table row bounds** - Can now navigate to last row in tables
  - Fixed off-by-one error in `table_move_down()`

- **Table cell edit affecting all tables** - Fixed critical bug where editing one table cell modified all tables
  - Root cause: table index wasn't being tracked correctly across multiple tables
  - Now correctly identifies and modifies only the target table using table index calculation

- **Table cell edit mode not triggering** - Fixed Enter key not entering edit mode when in table navigation
  - `InteractiveActivate` now checks `is_in_table_mode()` before deciding behavior

### Technical

- **Theme footer colors** (`src/tui/theme.rs`)
  - Added `help_key_bg`, `help_key_fg`, `help_desc_fg`, `footer_bg` to all 16 theme variants
  - Added `help_key_style()`, `help_desc_style()`, `footer_style()` helper methods
  - Updated `with_custom_colors()` and `with_color_mode_custom()` for footer fields

- **Config footer colors** (`src/config.rs`)
  - Added footer color fields to `CustomThemeConfig` for user customization

- **Layout footer section** (`src/tui/ui/layout.rs`)
  - Added `Section::Footer` to layout system

- **Count prefix system** (`src/tui/app.rs`, `src/tui/mod.rs`)
  - Added `count_prefix: Option<usize>` to App state
  - `accumulate_count_digit()`, `take_count()`, `clear_count()`, `has_count()` methods
  - Event loop accumulates digits before motion commands

- **Collapse/expand methods** (`src/tui/app.rs`)
  - `collapse_all()`, `expand_all()`, `collapse_level(n)`, `expand_level(n)`
  - Added `CollapseAll`, `ExpandAll`, `CollapseLevel`, `ExpandLevel` to `CommandAction`

- **HTML parsing utility** (`src/parser/utils.rs`)
  - Added `parse_inline_html()` function for HTML tag to InlineElement conversion

- **Edit buffer system** (`src/tui/app.rs`)
  - Added `PendingEdit` struct with table_index, row, col, original_value, new_value fields
  - Added `pending_edits: Vec<PendingEdit>` stack for buffered edits
  - Added `has_unsaved_changes: bool` flag for quit confirmation
  - Added `cell_edit_original_value` field to track original value before editing
  - `save_edited_cell()` now buffers to memory instead of writing to file
  - `save_pending_edits_to_file()` performs atomic file write
  - `undo_last_edit()` pops from edit stack and reverts in-memory content
  - `calculate_current_table_index()` helper for accurate table identification

- **Edit buffer commands** (`src/tui/app.rs`)
  - Added `CommandAction::SaveFile` and `CommandAction::Undo` to command palette
  - Added `AppMode::ConfirmSaveBeforeQuit` for quit confirmation dialog
  - Updated `handle_confirm_action()` to return `Option<ActionResult>` for quit flow

- **Undo keybinding** (`src/keybindings/action.rs`, `src/keybindings/defaults.rs`)
  - Added `Action::UndoEdit` for undo functionality
  - Bound `Ctrl+z` to `UndoEdit` in Interactive and InteractiveTable modes

- **Save confirmation dialog** (`src/tui/ui/popups.rs`)
  - Added `render_save_before_quit_confirm()` for unsaved changes prompt

## [0.5.1] - 2025-12-12

### Fixed

- **Search navigation after locking in results** - Fixed `n`/`N` and `Tab`/`Shift+Tab` not cycling through matches after pressing Enter to accept search
  - Added missing keybindings in DocSearch mode for match navigation
  - Both outline search (`s`) and content search (`/`) now properly support cycling

- **Escape clears search instead of quitting** - When search is locked in (after pressing Enter), Escape now clears the search and returns to normal mode instead of exiting the application

- **Re-enter search input with `/`** - After locking in a search, pressing `/` re-enters input mode to edit the query (keeps existing query)

### Added

- `Shift+Tab` keybinding in Normal mode for `ToggleFocusBack` action

## [0.5.0] - 2025-12-11

### Added

- **Customizable keybindings system** - Full keybinding customization via config file
  - Configure any key for any action using intuitive TOML syntax
  - Multi-key sequences supported (e.g., `"g g" = "First"`)
  - 12 distinct modes: Normal, Help, ThemePicker, Interactive, InteractiveTable, LinkFollow, LinkSearch, Search, DocSearch, CommandPalette, ConfirmDialog, CellEdit
  - 70+ bindable actions covering all application functionality
  - Uses [keybinds-rs](https://crates.io/crates/keybinds) for robust key parsing
  - Built-in defaults following vim conventions
  - Example configuration:
    ```toml
    [keybindings.Normal]
    "j" = "Next"
    "k" = "Previous"
    "Ctrl+c" = "Quit"
    "g g" = "First"  # Multi-key sequences!

    [keybindings.Interactive]
    "Escape" = "ExitInteractiveMode"
    ```

- **Unified search system** - Consistent search experience across outline and content
  - Press `s` to search/filter the outline tree
  - Press `/` to search document content
  - Press `Tab` to toggle between outline and content search (preserving query)
  - Both modes highlight matches with themeable colors
  - `n`/`N` navigate matches in both modes after pressing Enter
  - Visual search bar with cursor and clear mode indicator

- **Open links from search** - Follow links directly from document search results
  - When search matches a link, press Enter to follow it
  - Works with anchor links, file links, wikilinks, and external URLs

- **Open editor at location** - Jump to specific line when editing
  - Press `e` to open current file at the selected heading's line number
  - Uses [opensesame](https://crates.io/crates/opensesame) for cross-editor line support
  - Works with VS Code, vim, neovim, emacs, and most editors

- **Themeable search highlighting** - Customize search match colors in config
  - `search_match_bg` / `search_match_fg` for matches
  - `search_current_bg` / `search_current_fg` for focused match
  - Works consistently in both outline and content views

### Changed

- **Parser rewrite using turbovault** - Switched to turbovault-parser for markdown parsing
  - More robust handling of complex nested structures
  - Better performance on large documents
  - Improved code block detection in list items
  - Proper handling of inline formatting in all contexts

### Fixed

- **Checkbox toggle with inline markdown** - Fixed toggling checkboxes when task items contain inline formatting ([PR #38](https://github.com/Epistates/treemd/pull/38) by @viniciussoares)
  - Checkboxes with bold, italic, code, or links now toggle correctly
  - Uses regex-based markdown stripping instead of brittle character parsing
  - Example: `- [x] **Important** task` now works properly

- **Query engine missing code blocks in list items** - Code blocks nested inside numbered/bulleted list items are now correctly extracted for queries
  - Queries like `.code` and `.code[pattern]` now find code blocks inside list items
  - Also extracts images and tables nested within list items
  - Recursively extracts from blockquotes and details blocks as well

- **Nested code blocks in lists** - Code blocks inside list items now render correctly
  - Fixed indentation detection for nested blocks
  - Proper syntax highlighting maintained

- **Interactive element parsing** - Fixed element detection after parser rewrite
  - All interactive elements (checkboxes, tables, code blocks, links) correctly indexed

- **Wikilink resolution** - Fixed wikilinks with path separators
  - `[[docs/guide]]` now correctly resolves to `docs/guide.md`

- **Search mode stability** - Fixed various search mode issues
  - Backspace, Escape, Enter all work correctly in search modes
  - Ctrl+U clears search query
  - Search state properly preserved when toggling between modes

### Technical

- **Keybindings module** (`src/keybindings/`)
  - `action.rs` - 70+ actions with descriptive names and categories
  - `defaults.rs` - Built-in vim-style defaults for all modes
  - `mod.rs` - `Keybindings` struct wrapping keybinds-rs with mode dispatch
  - Actions serializable for config file persistence

- **Parser refactoring** (`src/parser/`)
  - Migrated from pulldown-cmark to turbovault-parser 1.2.3
  - Simplified content.rs from ~1000 lines to focused wrapper
  - Better link extraction with improved anchor handling

- **Search infrastructure** (`src/tui/`)
  - `outline_search_active` and `doc_search_active` for input state tracking
  - `toggle_search_mode()` for seamless Tab switching
  - Shared highlighting utilities in `ui/util.rs`

- **Recursive block extraction** (`src/query/eval.rs`)
  - Added `extract_nested_blocks()` helper function
  - `extract_blocks()` now descends into List, Blockquote, and Details blocks

### Dependencies

- Added `keybinds = "0.2"` with crossterm and serde features
- Added `strum = "0.27"` for action enum iteration
- Added `opensesame = "0.1"` for editor line positioning
- Updated `turbovault-parser = "1.2.3"` (replaces direct pulldown-cmark usage)

## [0.4.8] - 2025-12-07

### Added

- **Live file watching and auto-reload** - Watch the current file for external changes
  - Automatically reload when file is modified externally (e.g., edited in another editor)
  - Scroll position and interactive elements preserved on reload
  - Status message shows "↻ File reloaded (external change)"
  - Gracefully handles file system watching across platforms (FSEvents/inotify/etc)
  - Smart debouncing prevents double-reload on internal saves

- **Document search from interactive mode** - Search while interacting with elements
  - Press `/` to start document search from interactive mode
  - Use `n`/`N` to navigate matches while in interactive mode
  - Returns to interactive mode when search is closed
  - Works alongside interactive element navigation

### Fixed

- **Document search from interactive mode** - Document search now accessible in interactive mode ([#30](https://github.com/Epistates/treemd/issues/30))
  - Can press `/` to search without leaving interactive mode
  - Search matches navigable with `n`/`N` from any mode
  - Returns to interactive mode after search closes

- **Interactive elements not re-indexed on external reload** - New interactive elements added externally now appear
  - Re-indexes interactive elements after external file reload
  - Restores element selection if still valid after reload
  - Maintains viewport position during reload

- **Viewport jumping on checkbox toggle** - No longer re-centers viewport when toggling checkboxes ([#31](https://github.com/Epistates/treemd/issues/31))
  - Fixed double-reload race condition (internal save + file watcher)
  - Suppresses file watcher after internal saves to prevent duplicate reload
  - Interactive state fully preserved during checkbox toggle

### Technical

- **File watcher module** (`src/tui/watcher.rs`)
  - `FileWatcher` struct using notify 8.0 crate
  - Cross-platform file system event monitoring
  - Debounced event detection (100ms)
  - Handles modification, write, and create events

- **Live reload integration** (`src/tui/mod.rs`)
  - File watcher created at TUI startup
  - Event loop checks for changes during idle periods (100ms poll timeout)
  - State preservation on external reload (scroll, selection, interactive elements)
  - File path change tracking for watcher updates

- **Interactive state preservation** (`src/tui/app.rs`)
  - `suppress_file_watch` flag prevents double-reload on internal saves
  - `sync_previous_selection()` prevents spurious scroll resets
  - `reindex_interactive_elements()` now public for external reload handling
  - Proper state restoration during concurrent operations

### Dependencies

- Added `notify = "8.0"` for cross-platform file system watching

## [0.4.7] - 2025-12-07

### Added

- **Command palette** - Press `:` to open a fuzzy-searchable command palette ([#32](https://github.com/Epistates/treemd/issues/32))
  - Type to filter commands with fuzzy matching
  - Navigate with `j`/`k` or arrow keys, execute with `Enter`
  - Commands include: Save width, Toggle outline, Toggle help, Toggle raw source, Jump to top/bottom, Quit
  - Each command has aliases (e.g., `w`/`write`/`save` for save width)

- **Save outline width with confirmation** - Press `S` to save current outline width to config with modal confirmation ([#32](https://github.com/Epistates/treemd/issues/32))
  - Shows confirmation dialog before saving
  - Respects power users: manual config values are session-only until explicitly saved
  - New users with default config get auto-save behavior

- **Document search with n/N navigation** - Full in-document search with match highlighting ([#30](https://github.com/Epistates/treemd/issues/30))
  - Press `/` in content pane to search within the document
  - Press `n` for next match, `N` for previous match
  - Matches highlighted in content view
  - Status bar shows match count and current position

### Fixed

- **Anchor links in interactive mode** - Following anchor links to headings in current file now works correctly ([#29](https://github.com/Epistates/treemd/issues/29))
  - Changed from `select_by_text()` to `jump_to_anchor()` for proper anchor handling
  - Anchor links like `#installation` now jump to correct heading

- **Wikilinks with path separators** - Wikilinks containing `/` now work correctly ([#28](https://github.com/Epistates/treemd/issues/28))
  - Removed overly restrictive check that blocked all paths with `/`
  - Still blocks `..` for security (prevents directory traversal)
  - `[[docs/guide]]` now resolves to `docs/guide.md`

- **Checkbox toggle scroll jump** - Toggling checkboxes no longer causes page to jump to top ([#31](https://github.com/Epistates/treemd/issues/31))
  - Saves and restores scroll position and element index on file reload
  - Interactive mode state preserved after checkbox toggle

- **Config value protection** - Outline width cycling no longer overwrites custom config values ([#32](https://github.com/Epistates/treemd/issues/32))
  - Tracks whether config has custom outline width at startup
  - Power users with custom values: cycling is session-only
  - New users with standard values: auto-save for convenience

### Technical

- **Command palette system** (`src/tui/app.rs`)
  - `CommandAction` enum for available actions
  - `PaletteCommand` struct with fuzzy matching and scoring
  - `PALETTE_COMMANDS` constant with all commands and aliases
  - Filter/navigation/execution methods for palette state

- **Save confirmation modal** (`src/tui/ui/popups.rs`)
  - `render_save_width_confirm()` for confirmation dialog
  - `render_command_palette()` for command palette UI

- **Config tracking** (`src/tui/app.rs`)
  - `config_has_custom_outline_width` flag to detect power user configs
  - Standard widths: 20%, 30%, 40% - anything else is custom

## [0.4.6] - 2025-12-04

### Fixed

- **File creation modal rendering** - Fixed the file creation confirmation dialog not displaying properly

## [0.4.5] - 2025-12-04

### Added

- **Document overview for headerless files** - Files without a top-level heading now show a "(Document)" entry in the outline ([#25](https://github.com/Epistates/treemd/issues/25))
  - Displays 📄 icon in outline for the document overview
  - Shows entire file content including tables and text before the first heading
  - Automatically added when there's preamble content or no headings at all

- **Wikilink rendering in content** - Wikilinks now render as clickable links in the content pane
  - `[[target]]` displays as link with target as text
  - `[[target|alias]]` displays alias text linking to target
  - Works in both interactive mode and link follow mode
  - Preprocessing converts wikilinks to standard markdown links for consistent parsing

- **Links with spaces in URLs** - Links like `[text](path/to/my file.md)` now work correctly
  - CommonMark doesn't support spaces in URLs, but many wikis use them
  - Preprocessing converts to angle bracket syntax for compatibility

- **File creation prompts** - Following links to non-existent files prompts to create them
  - Confirmation dialog with `[y]` to create, `[n/Esc]` to cancel
  - Creates file with default heading based on filename
  - Automatically opens the newly created file
  - Works for both relative links and wikilinks

- **Page navigation in interactive mode** - Scroll content while staying in interactive mode
  - Press `u` or `PgUp` to scroll up
  - Press `d` or `PgDn` to scroll down
  - Maintains element selection while scrolling

### Fixed

- **Screen artifacts when scrolling** - Fixed rendering artifacts caused by tab characters in code blocks ([#26](https://github.com/Epistates/treemd/issues/26))
  - Tabs are now converted to 4 spaces in code block syntax highlighting
  - Also applies to raw markdown view for consistency

- **Shift+Tab navigation** - Fixed Shift+Tab not working for backwards navigation ([#18](https://github.com/Epistates/treemd/issues/18))
  - Now uses `KeyCode::BackTab` instead of checking modifiers
  - Works correctly in both interactive mode and link follow mode

- **Interactive mode scroll preservation** - Entering interactive mode no longer jumps to first element
  - Now selects the element closest to current scroll position
  - Preserves user's view when toggling interactive mode

- **Wikilink anchor support** - Wikilinks now support section anchors
  - `[[filename#section]]` loads file and jumps to heading
  - `[[#section]]` jumps to heading in current document

- **Relative file link improvements** - Better handling of wiki-style links without extensions
  - Files without extension now try `.md` first before opening in editor
  - Improves compatibility with Obsidian and other wiki tools

### Changed

- **Interactive mode status bar** - Updated to show page navigation hints
  - Now displays: `[INTERACTIVE] Tab:Next Shift+Tab:Prev u/d:Page Esc:Exit`

- **Help text updated** - Interactive mode section includes new keybindings
  - Added `u/d` for page up/down navigation

### Technical

- **Wikilink preprocessing** (`src/parser/content.rs`)
  - `preprocess_wikilinks()` converts `[[target]]` to `[target](wikilink:target)` before parsing
  - `preprocess_links_with_spaces()` wraps URLs containing spaces in angle brackets
  - Both use compiled regex with `OnceLock` for performance

- **File creation flow** (`src/tui/app.rs`)
  - `AppMode::ConfirmFileCreate` for pending file creation state
  - `pending_file_create` and `pending_file_create_message` fields
  - `confirm_file_create()` and `cancel_file_create()` methods

- **Interactive mode improvements** (`src/tui/interactive.rs`)
  - `enter_at_scroll_position()` selects element closest to scroll position
  - Elements sorted by line position after indexing for proper navigation order
  - Wikilinks detected via `wikilink:` URL prefix from preprocessing

- **Page navigation** (`src/tui/app.rs`, `src/tui/mod.rs`)
  - `scroll_page_down_interactive()` and `scroll_page_up_interactive()` methods
  - Keybindings for `u`/`d`/`PgUp`/`PgDn` in interactive mode

- **File creation popup** (`src/tui/ui/popups.rs`)
  - `render_file_create_confirm()` renders themed confirmation dialog

## [0.4.4] - 2025-12-04

### Added

- **Raw source view toggle** - Press `r` to toggle between rendered markdown and raw source view ([#19](https://github.com/Epistates/treemd/issues/19))
  - Shows original markdown with line numbers for debugging rendering issues
  - `[RAW]` indicator in title bar and status bar when active
  - Maintains scroll position when toggling

- **Link search/filter in link navigator** - Press `/` in link follow mode to filter links by text or URL
  - Case-insensitive search across link text and targets
  - Selection stays within filtered results
  - Press `Esc` to clear filter or exit search mode

- **Links in list items** - Interactive mode now extracts and navigates to links within list item content
  - Previously only standalone links were indexed; now links embedded in list items are accessible
  - Links are indexed per-item with proper highlighting

- **Selection indicator backgrounds** - Added background colors to selection indicators for better visibility
  - `selection_indicator_bg` theme field for customizing the background color
  - Improves contrast in all themes, especially on light backgrounds

### Changed

- **Status messages auto-dismiss** - Temporary status messages now auto-clear after 1 second
  - Event loop uses polling with 100ms timeout for responsive UI updates
  - No more stale "Rendered view enabled" messages lingering

### Technical

- **Event polling for piped stdin** - Added `poll_event()` to `tty` module for non-blocking event handling
  - Supports the same stdin redirection logic as `read_event()` for piped input scenarios
  - Enables timed UI updates without user input

## [0.4.3] - 2025-12-03

### Added

- **Themeable UI colors** - Replaced hardcoded colors with theme-based colors for better customization
  - Added 6 new themeable color fields: `title_bar_fg`, `scrollbar_fg`, `selection_indicator_fg`, `link_fg`, `link_selected_bg`, `table_border`
  - All 8 themes now include appropriate colors for these new fields (both RGB and 256-color variants)
  - Users can now customize title bar, scrollbars, selection indicators, links, and table borders via config file
  - Consistent theming across all UI elements

### Fixed

- **Search bar overlapping filtered outline results** - Search bar no longer overlaps the outline when filtering headings ([PR #14](https://github.com/Epistates/treemd/pull/14))
- **Content panes overlapping status bar** - Fixed layout issue where content panes could overlap the status bar ([PR #13](https://github.com/Epistates/treemd/pull/13))

### Refactored

- **Layout builder** - Replaced string-based section IDs with `Section` enum for type-safe layout management

## [0.4.2] - 2025-12-02

### Fixed

- **Sub-headings not displayed in content pane** - Fixed regression where sub-headings within a section were not rendered in the content pane ([#10](https://github.com/Epistates/treemd/issues/10))
  - Added `Block::Heading` variant to the parser's block types
  - Sub-headings now render with proper styling (colored, bold, underlined) matching the screenshot in README
  - Content structure and hierarchy are preserved when viewing sections

- **Link selection visibility in interactive mode** - Selected links now have clear visual highlighting
  - Previously only a block-level arrow indicated selection, making it unclear which specific link was selected
  - Now selected links show a `▸` prefix indicator that moves with the selection
  - Plus cyan background highlight (matching table cell selection style)
  - Also applies to images in interactive mode

- **Help popup infinite scroll** - Prevented scrolling past the end of help content ([PR #11](https://github.com/Epistates/treemd/pull/11))

- **Numbered lists with nested code blocks** - Fixed markdown display issue where numbered list items containing code blocks would render incorrectly ([#8](https://github.com/Epistates/treemd/issues/8))
  - List items now properly contain their nested code blocks, blockquotes, and other block elements
  - Parser correctly associates indented blocks with their parent list items
  - Renderer handles nested block rendering within list item context

- **Interactive mode toggle** - Pressing `i` now correctly toggles out of interactive mode (previously only entered it)

### Changed

- **Link navigator layout stability** - Link targets now display inline to prevent layout shift when cycling through links ([PR #9](https://github.com/Epistates/treemd/pull/9))
  - Previously, selected links showed target on a separate line causing list to jump
  - Now all links show target inline (e.g., `[1] Link Text → target`) for stable navigation

### Refactored

- **Help text module** - Extracted help text content into dedicated `src/tui/help_text.rs` module ([PR #11](https://github.com/Epistates/treemd/pull/11))
  - Uses typed `HelpLine` enum for clean separation of data and rendering
  - Compile-time const construction with `const fn` builders
  - Makes help content easily maintainable and extensible

- **TUI UI module architecture** - Refactored monolithic `ui.rs` (~1700 lines) into modular components for better maintainability
  - `ui/mod.rs` (~940 lines) - Core rendering orchestration
  - `ui/util.rs` (~265 lines) - Utility functions: `centered_area`, `detect_checkbox_in_text`, `align_text`
  - `ui/popups.rs` (~460 lines) - Popup rendering: help, link picker, search, theme selector, cell edit
  - `ui/table.rs` (~460 lines) - Table rendering: `render_table`, `render_table_row`, `TableRenderContext`
  - Added comprehensive unit tests for extracted modules (29 new tests)
  - Zero regressions - all 90 tests pass

### Technical

- **Parser improvements** (`src/parser/content.rs`, `src/parser/output.rs`)
  - Added `Block::Heading` variant with level, content, and inline elements for sub-heading support
  - Added `Block::ListItemStart` variant to track list item context during parsing
  - `parse_content()` now parses headings within content and creates `Block::Heading` blocks
  - Nested blocks are properly associated with their parent list items instead of being siblings

- **UI module organization** (`src/tui/ui/`)
  - Clean separation of concerns: utilities, popups, tables, and core rendering
  - Each module has focused responsibility and comprehensive test coverage
  - Added `ContentBlock::Heading` rendering with level-appropriate colors and styling
  - `render_inline_elements()` now accepts optional selection index for inline element highlighting
  - Links and images in interactive mode get background highlight when selected
  - Improved code discoverability and maintainability

## [0.4.1] - 2025-12-01

### Fixed

- **Config file `color_mode` setting ignored** - The `color_mode` setting in `config.toml` is now properly respected ([#5](https://github.com/Epistates/treemd/issues/5))
  - Priority order: CLI flags > config file > auto-detection
  - Set `color_mode = "rgb"` or `color_mode = "256"` in config to override auto-detection
  - `color_mode = "auto"` (default) uses improved auto-detection

- **RGB auto-detection fails for truecolor terminals** - Improved terminal color detection for Kitty, Alacritty, WezTerm, and other RGB-capable terminals ([#5](https://github.com/Epistates/treemd/issues/5))
  - Now checks `COLORTERM` environment variable for `truecolor` or `24bit` (primary standard per [termstandard/colors](https://github.com/termstandard/colors))
  - Checks `TERM` for known truecolor terminals (`kitty`, `alacritty`, `wezterm`) and suffixes (`-truecolor`, `-direct`)
  - Checks `TERM_PROGRAM` for known apps (iTerm, Kitty, VS Code, Hyper, etc.)
  - Falls back to `supports_color` crate detection

### Technical

- **Enhanced color detection** (`src/tui/terminal_compat.rs`)
  - New `detect_truecolor_support()` method with multi-method detection
  - Environment variable checks before crate-based detection
  - Better compatibility with terminals that set `COLORTERM=truecolor`

- **Config priority in main** (`src/main.rs`)
  - Color mode selection now checks config file before auto-detection
  - Clear priority: CLI args (highest) > config file > auto-detection (lowest)

## [0.4.0] - 2025-11-30

### Added

- **Query Language (tql)** - A comprehensive jq-like query language for navigating and extracting markdown structure
  - Element selectors: `.h`, `.h1`-`.h6`, `.code`, `.link`, `.img`, `.table`, `.list`, `.blockquote`
  - Filters and indexing: `[Features]` (fuzzy), `["exact"]`, `[0]`, `[-1]`, `[1:3]`, `[:3]`
  - Hierarchy operators: `>` (direct child), `>>` (descendant)
  - Pipes for chaining: `.h2 | text | upper`
  - Multiple output formats: plain, json, json-pretty, jsonl, markdown, tree
  - 50+ built-in functions with extensive aliases for discoverability

- **CLI Query Flags**
  - `-q, --query <EXPR>` - Execute a query expression
  - `--query-help` - Display comprehensive query language documentation
  - `--query-output <FORMAT>` - Set output format (plain, json, jsonl, etc.)

- **Query Functions - Collections**
  - `count`, `length` (aliases: `len`, `size`) - Count elements
  - `first`, `last` (alias: `head`) - Get first/last element
  - `limit(n)`, `skip(n)` (aliases: `take`, `drop`) - Pagination
  - `nth(n)` - Get element at index (supports negative)
  - `reverse`, `sort`, `sort_by(key)` - Ordering
  - `unique`, `flatten` - Array operations
  - `group_by(key)` - Group elements by property
  - `keys`, `values` - Object access
  - `min`, `max`, `add` - Numeric/string aggregation
  - `any`, `all` - Boolean aggregation

- **Query Functions - Strings**
  - `text` - Get text representation
  - `upper`, `lower` (aliases: `ascii_upcase`, `ascii_downcase`) - Case conversion
  - `trim` - Strip whitespace
  - `split(sep)`, `join(sep)` - Split/join
  - `replace(from, to)` - Substring replacement
  - `slugify` - URL-friendly slug
  - `lines`, `words`, `chars` - Count lines/words/characters

- **Query Functions - Filtering**
  - `select(cond)` (aliases: `where`, `filter`) - Keep elements matching condition
  - `contains(s)` (alias: `includes`) - Check for substring
  - `startswith(s)`, `endswith(s)` (aliases: `starts_with`, `ends_with`) - Prefix/suffix check
  - `matches(regex)` - Regex matching
  - `has(key)` - Check for property
  - `not` - Negate boolean
  - `type` - Get value type

- **Query Functions - Content**
  - `content` - Section content (for headings)
  - `md` (alias: `markdown`) - Raw markdown
  - `url` (aliases: `href`, `src`) - Get URL/link/image source
  - `lang` (alias: `language`) - Code block language

- **Query Functions - Aggregation**
  - `stats` - Document statistics (headings, code blocks, links, etc.)
  - `levels` - Heading count by level
  - `langs` - Code block count by language
  - `types` - Link types count

- **Element Selector Aliases** - Multiple names for discoverability
  - `.heading`, `.headers` → `.h`
  - `.codeblock`, `.pre` → `.code`
  - `.a`, `.anchor` → `.link`
  - `.ul`, `.ol` → `.list`
  - `.bq`, `.quotes` → `.blockquote`
  - `.para`, `.paragraph`, `.p` → `.para`
  - `.fm`, `.meta`, `.yaml` → `.frontmatter`

- **Stdin/Pipe Support** - Read markdown from stdin for CLI workflows
  - `cat doc.md | treemd -q '.h2'` - Pipe markdown content
  - `tree | treemd` - Pipe tree output (auto-converted to markdown)
  - `treemd -` - Explicit stdin reading
  - Security limits: 100MB max input, 10MB max line length
  - UTF-8 validation with clear error messages

- **TTY Handling for Piped Input** - TUI mode works even when stdin is piped
  - Opens `/dev/tty` for keyboard input when stdin is piped
  - Enables raw mode on correct terminal device
  - Seamless `tree | treemd` workflow with full interactivity

### Technical

- **New Query Module** (`src/query/` - ~3000 lines)
  - `mod.rs` - Public API: `execute()`, `parse()`, `engine()`, `format_output()`
  - `lexer.rs` - Tokenizer with span tracking
  - `parser.rs` - Recursive descent parser with operator precedence
  - `ast.rs` - Complete AST types (Query, Expr, ElementKind, Filter, IndexOp, etc.)
  - `eval.rs` - Evaluator with pluggable function registry
  - `registry.rs` - Function and extractor registry with Levenshtein suggestions
  - `value.rs` - Runtime value types (Heading, Code, Link, Image, Table, etc.)
  - `builtins/mod.rs` - 50+ built-in functions
  - `output.rs` - Multi-format output rendering
  - `error.rs` - Rich error messages with source spans and suggestions
  - `extractors.rs` - Pluggable element extraction (reserved for future)

- **New Input Module** (`src/input.rs` - 195 lines)
  - `InputSource` enum for file vs stdin sources
  - `InputError` with descriptive messages
  - `determine_input_source()` - Smart source detection
  - `process_input()` - Content processing with format detection
  - Security limits to prevent DoS attacks

- **New TTY Module** (`src/tui/tty.rs` - 229 lines)
  - `enable_raw_mode()` / `disable_raw_mode()` - TTY-aware raw mode
  - `read_event()` - Event reading from correct source
  - Uses `MaybeUninit` for safer uninitialized memory handling
  - Cross-platform support (Unix with `/dev/tty`, Windows fallback)

- **New Dependencies**
  - `indexmap 2.7` - Ordered maps for predictable output
  - `regex 1.11` - Regex matching in queries

- **Architecture**
  - Pluggable function registry for custom extensions
  - Trait-based extractor system for future element types
  - Comprehensive test suite (35 query tests)

### Examples

```bash
# List all h2 headings
treemd -q '.h2' doc.md

# Get heading text only
treemd -q '.h2 | text' doc.md

# Count headings
treemd -q '[.h2] | count' doc.md

# First 5 headings
treemd -q '[.h] | limit(5)' doc.md

# Filter headings (three equivalent ways)
treemd -q '.h | select(contains("API"))' doc.md
treemd -q '.h | where(contains("API"))' doc.md
treemd -q '.h[API]' doc.md

# All Rust code blocks
treemd -q '.code[rust]' doc.md

# External link URLs
treemd -q '.link[external] | url' doc.md

# h2s under "Features" section
treemd -q '.h1[Features] > .h2' doc.md

# Group headings by level
treemd -q '[.h] | group_by("level")' --query-output json doc.md

# Document statistics
treemd -q '. | stats' doc.md

# Pipe from tree command
tree | treemd -q '.h'
```

## [0.3.2] - 2025-11-22

### Fixed

- **BSD and Unix Platform Support** - Fixed compilation error on NetBSD and other BSD systems
  - External URL opening now supports all Unix-like platforms (NetBSD, FreeBSD, OpenBSD, etc.)
  - Platform detection changed from explicit Linux-only to fallback for all non-macOS/Windows systems
  - All BSD variants now use `xdg-open` command for opening external links
  - Resolves compilation error: "cannot find value `open_cmd` in this scope"

### Technical

- **Platform Detection** (`src/tui/app.rs:1402-1407`)
  - Changed from OS-specific `#[cfg(target_os = "linux")]` to inclusive `#[cfg(not(any(target_os = "macos", target_os = "windows")))]`
  - macOS continues to use `open` command
  - Windows continues to use `start` command
  - All other Unix-like systems (Linux, *BSD, etc.) use `xdg-open`

### Platform-Specific Notes

- **BSD Systems (NetBSD, FreeBSD, OpenBSD)**
  - External links now open correctly in default browser
  - Full compilation support without errors
  - NetBSD tested by contributor @0323pin

- **All Platforms**
  - No functional changes for existing macOS, Windows, or Linux users
  - More robust platform detection for edge cases

## [0.3.1] - 2025-11-21

### Fixed

- **Theme Color Mode Application** - Improved theme initialization order for more consistent color rendering
  - Color mode now applied before custom colors for better accuracy
  - Theme-specific 256-color variants now correctly loaded based on color mode
  - Fixes color inconsistencies when using custom theme colors with 256-color fallback

### Changed

- **Code Formatting** - Applied consistent code formatting throughout codebase
- **Documentation** - Enhanced README with more detailed interactive mode instructions
  - Added comprehensive keyboard shortcuts for interactive mode
  - Clarified table navigation and editing workflow
  - Better organization of feature descriptions

### Technical

- **Theme Architecture** (`src/tui/theme.rs`)
  - Added `from_name_256()` method to load theme-specific 256-color variants
  - Reordered `with_color_mode()` to apply before `with_custom_colors()`
  - Each theme now has dedicated 256-color palette matching official theme colors
  - Better color accuracy in 256-color terminals

- **App State** (`src/tui/app.rs`)
  - Updated theme initialization: `from_name() → with_color_mode() → with_custom_colors()`
  - Custom colors now properly respect color mode constraints
  - Improved formatting consistency

## [0.3.0] - 2025-11-20

### Added

- **Interactive Element Navigation System** - Complete system for navigating and interacting with markdown elements
  - Press `i` to enter interactive mode and navigate all interactive elements
  - Interactive element types: Details blocks, Links, Checkboxes, Code blocks, Tables, and Images
  - Navigate with Tab/Shift+Tab, j/k, or Up/Down arrow keys
  - Auto-scroll to keep selected element in viewport
  - Element-specific actions (expand details, follow links, toggle checkboxes, copy code/images)
  - Visual selection indicator (→ arrow) for current element
  - Status bar guidance showing available actions for each element type

- **Details/Collapsible Blocks** - HTML `<details>` element support in markdown
  - `<details><summary>Title</summary>Content</details>` now renders as expandable sections
  - Collapsible blocks with expand/collapse indicators (▼/▶)
  - Nested content support within details blocks
  - Toggle expansion with Enter key in interactive mode
  - Automatic re-indexing when expansion state changes

- **Interactive Table Editing and Navigation**
  - Press Enter on a table in interactive mode to enter table navigation
  - Navigate cells with h/j/k/l or arrow keys
  - Copy individual cell with `y`, entire row with `Y`, full table with `r`
  - Edit cell values with Enter key - inline editor with Esc to cancel
  - Cell position shown in status bar: `[TABLE] Cell(row,col)`
  - Save edited cells directly to file with automatic reload

- **Enhanced Interactive Element Interactions**
  - Details blocks: Press Enter to toggle expand/collapse
  - Links: Press Enter to follow, works with all link types (anchors, relative files, wikilinks, external URLs)
  - Checkboxes: Press Space to toggle, saves to file automatically
  - Code blocks: Press y to copy code to clipboard
  - Images: Press y to copy image path, i to view image info
  - Full keyboard support for all interactive operations

### Technical

- **New Interactive Module** (`src/tui/interactive.rs` - 614 lines)
  - `InteractiveState` struct for managing interactive elements
  - `ElementId` and `ElementType` enums for element identification
  - `DetailMode` enum for fine-grained navigation (tables, lists)
  - Element indexing from parsed blocks
  - Navigation methods: next(), previous(), enter(), exit()
  - Table-specific navigation: table_move_up/down/left/right()
  - Cell and row retrieval: get_table_cell(), get_table_row()
  - Status text generation for UI feedback

- **Parser Enhancement** (`src/parser/content.rs`)
  - `extract_details_blocks()` for preprocessing `<details>` HTML
  - Recursive parsing of nested content within details blocks
  - Placeholder-based approach for proper block structure integration
  - `Block::Details` variant with summary and nested blocks

- **App State Integration** (`src/tui/app.rs`)
  - `interactive_state: InteractiveState` field
  - `AppMode::Interactive` and `AppMode::CellEdit` modes
  - `enter_interactive_mode()` - Index elements and begin navigation
  - `exit_interactive_mode()` - Return to normal mode
  - `activate_interactive_element()` - Dispatch to element-specific handlers
  - Cell edit state: `cell_edit_value`, `cell_edit_row`, `cell_edit_col`
  - `enter_cell_edit_mode()` and `save_edited_cell()` for table editing
  - `reindex_interactive_elements()` after state changes
  - `copy_table_cell()`, `copy_table_row()`, `copy_table_markdown()`
  - `scroll_to_interactive_element()` for auto-scroll to viewport

- **Event Handling** (`src/tui/mod.rs`)
  - Interactive mode key bindings: Tab, j/k, Up/Down, Enter, Space, y, Esc
  - Table navigation mode: h/j/k/l, y/Y/r for copying, Enter for edit
  - Cell edit mode: Character input, Backspace for delete, Enter to save, Esc to cancel
  - Mode-specific status message updates
  - Integration with existing help, search, and link follow modes

- **Rendering Enhancement** (`src/tui/ui.rs`)
  - `render_markdown_enhanced()` updated for interactive elements
  - Details block rendering with expand/collapse indicators
  - Interactive element selection highlighting
  - Table cell highlighting during edit mode
  - Cell edit overlay popup
  - Status text reflecting interactive mode state
  - Support for rendering nested blocks within details

- **File I/O for Table Editing**
  - `replace_table_cell_in_markdown()` - Find and update cells in markdown
  - `replace_table_cell_in_file()` - Locate target table in file
  - `replace_cell_in_row()` - Parse and modify individual cells
  - Automatic document reload after table edits
  - State preservation after interactive changes

### Changed

- **Keyboard Shortcuts** - New keybinding `i` for interactive mode
  - `i` - Enter interactive element navigation mode
  - In interactive mode: Tab, j/k, Up/Down to navigate
  - Element-specific actions: Enter, Space, y, r to interact

- **App Rendering** - Enhanced UI for interactive state
  - Title bar, outline, content, and status all reflect interactive mode
  - Selection indicators on all element types
  - Table cells highlight in edit mode
  - Status bar shows element-specific guidance

- **Documentation Updates**
  - Help screen includes new interactive mode section
  - Keybinding reference updated with interactive shortcuts
  - Cell editing workflow documented

### Platform-Specific Notes

- **All Platforms**
  - Interactive navigation works identically across OS
  - Table editing saves directly to file with cross-platform paths
  - Status messages provide consistent feedback

## [0.2.3] - 2025-11-17

### Added

- **Custom Theme Colors** - Full color customization support via configuration file
  - Override any color from built-in themes with your own RGB/named/indexed colors
  - Three color format options: Named ("Cyan"), RGB (`{ rgb = [r, g, b] }`), Indexed (`{ indexed = 235 }`)
  - All 22 theme colors are customizable: headings, borders, backgrounds, status bar, code blocks, etc.
  - Color overrides applied before color mode conversion (custom RGB → 256-color on incompatible terminals)
  - Example configs provided in README for dark blue theme and high contrast accessibility theme
  - Perfect for personalizing themes or adapting to terminal color schemes

### Fixed

- **Modal Rendering on macOS Terminal.app** - Fixed theme picker, help, and link navigator modals using hardcoded RGB colors
  - All modal popups now respect the configured color mode (256-color fallback on Terminal.app < macOS 26)
  - Replaced 69 hardcoded `Color::Rgb()`, `Color::Cyan`, `Color::Yellow`, etc. with theme-aware colors
  - Added modal color helper methods to Theme struct: `modal_bg()`, `modal_border()`, `modal_title()`, `modal_text()`, etc.
  - Modal colors automatically converted to 256-color palette on incompatible terminals
  - Fixes reported issue: "while the colors are better the theme modal isn't rendered right" on macOS Sequoia

### Technical

- **Config structure** (`src/config.rs`)
  - Added `CustomThemeConfig` struct with 22 optional color fields
  - Added `ColorValue` enum for flexible color parsing (Named/RGB/Indexed)
  - Implemented `to_color()` conversion supporting 17 named colors
  - TOML serialization with `skip_serializing_if` to keep config files clean

- **Theme enhancements** (`src/tui/theme.rs`)
  - Added `with_custom_colors()` method to apply overrides before color mode conversion
  - Uses macro for DRY override application across all 22 color fields
  - Custom colors automatically convert to 256-color mode when needed
  - Added 8 modal color helper methods that derive from existing theme colors
  - Modal colors automatically respect `with_color_mode()` transformation
  - No changes needed to theme definitions - works for all 8 themes

- **App integration** (`src/tui/app.rs`)
  - Updated initialization to apply custom colors: `Theme::from_name() → with_custom_colors() → with_color_mode()`
  - Theme switching preserves custom color overrides
  - Clean separation: base theme → custom → color mode

- **UI modal updates** (`src/tui/ui.rs`)
  - `render_theme_picker()` - All colors now use `theme.modal_*()` methods
  - `render_help_popup()` - All 40+ color references updated to use theme methods
  - `render_link_picker()` - All colors now theme-aware
  - Consistent modal appearance across all color modes

### Documentation

- **README Configuration section**
  - Complete guide to custom color configuration
  - Three example configs (basic, dark blue, high contrast)
  - All 22 color fields documented with descriptions
  - Color format examples for all three types
  - Explains color application order and graceful degradation

### Platform-Specific Notes

- **macOS Sequoia (Darwin 24) with Terminal.app**
  - Modals now render correctly in 256-color mode
  - No more RGB color artifacts or rendering glitches
  - Consistent appearance across all popups

- **All Platforms**
  - Modal colors automatically adapt to terminal capabilities
  - Theme switching works properly in modals
  - Better visual consistency
  - Custom colors work seamlessly with 256-color fallback

## [0.2.2] - 2025-11-17

### Added

- **Theme Persistence** - User theme preferences now persist across sessions
  - Theme choice automatically saved when changed (press `t` to select theme)
  - Config file at `~/.config/treemd/config.toml` (Linux/Unix) or `~/Library/Application Support/treemd/config.toml` (macOS)
  - No need to reset theme every launch - remembered indefinitely
  - Works for all 8 themes: OceanDark, Nord, Dracula, Solarized, Monokai, Gruvbox, TokyoNight, CatppuccinMocha

- **Outline Width Persistence** - Panel width settings now persist
  - Outline width (20%, 30%, or 40%) saved when cycling with `[` / `]`
  - Restored automatically on next launch
  - Seamless UX - interface remembers your preferred layout

- **Terminal Compatibility Detection** - Intelligent color mode selection for optimal rendering
  - Automatic detection of terminal RGB/true-color capabilities
  - Special handling for Apple Terminal.app on macOS < 26 (Sequoia and earlier)
  - Detects macOS version via Darwin kernel (e.g., Darwin 24 = Sequoia, 26 = Tahoe)
  - One-time warning for Terminal.app users with recommendations for better alternatives
  - Warning never shown again after first acknowledgment (saved in config)
  - macOS 26+ (Tahoe and later) uses RGB mode without warnings

- **256-Color Fallback Mode** - Graceful degradation for limited terminals
  - Automatic RGB → 256-color conversion when needed
  - Smart color quantization algorithm:
    - Grayscale detection with dedicated 24-shade ramp (palette 232-255)
    - RGB cube mapping for colors (palette 16-231)
    - Preserves theme appearance while ensuring compatibility
  - All 8 themes work beautifully in both RGB and 256-color modes
  - Applied automatically for Terminal.app on macOS < 26

- **CLI Theme Override** - Command-line theme selection
  - `--theme <THEME>` flag to override saved theme for single session
  - Example: `treemd --theme Nord README.md`
  - Available themes: OceanDark, Nord, Dracula, Solarized, Monokai, Gruvbox, TokyoNight, CatppuccinMocha
  - Useful for screenshots, demos, or quick theme testing

- **CLI Color Mode Override** - Force specific color mode
  - `--color-mode <MODE>` flag to override automatic detection
  - `auto` - Use automatic detection (default)
  - `rgb` - Force RGB/true-color mode (16M colors)
  - `256` - Force 256-color mode
  - Example: `treemd --color-mode 256 README.md`
  - Power user feature for debugging or preference

### Changed

- **App Initialization** - Enhanced to support configuration and terminal detection
  - `App::new()` now accepts `Config` and `ColorMode` parameters
  - Loads user preferences before launching TUI
  - Applies color mode to theme during initialization
  - Theme changes now trigger config save automatically

- **Terminal Warning Flow** - User-friendly compatibility notice
  - Shows one-time warning before TUI launch (not in alternate screen)
  - Waits for user acknowledgment before continuing
  - Warning includes:
    - Clear explanation of Terminal.app RGB limitations
    - Confirmation of 256-color fallback activation
    - Recommendations for iTerm2, Kitty, and Alacritty
    - macOS version information for context
  - Never blocks users on modern macOS (26+) or other terminals

### Technical

- **New Dependencies**
  - `dirs 6.0` - Cross-platform config directory paths
  - `toml 0.9` - Configuration file serialization
  - `supports-color 3.0` - Terminal color capability detection

- **New Modules**
  - `src/config.rs` - Configuration management and persistence
    - TOML-based config with `[ui]` and `[terminal]` sections
    - Auto-creates config directory if missing
    - Graceful fallback to defaults if config missing or corrupt
    - Theme name string ↔ enum conversion
  - `src/tui/terminal_compat.rs` - Terminal capability detection
    - `TerminalCapabilities::detect()` - Analyzes terminal and OS
    - `TERM_PROGRAM` environment variable detection
    - macOS version detection via `uname -r`
    - Smart warning logic (only macOS < 26 Terminal.app)
  - `src/tui/theme.rs` enhancements - Color mode conversion
    - `Theme::with_color_mode()` - Apply color mode to theme
    - `rgb_to_256()` - RGB to 256-color quantization
    - Preserves all theme definitions while adapting output

- **App State Enhancements** (`src/tui/app.rs`)
  - Added `config: Config` field for persistence
  - Added `color_mode: ColorMode` field to remember active mode
  - `apply_selected_theme()` now saves to config and applies color mode
  - `cycle_outline_width()` now saves to config automatically
  - Constructor signature updated: `new(doc, filename, path, config, color_mode)`

- **CLI Argument Additions** (`src/cli/commands.rs`)
  - `--theme` optional flag with theme name validation
  - `--color-mode` optional flag with enum: Auto, Rgb, Color256
  - `ColorModeArg` enum exported for use in main

- **Main Initialization Flow** (`src/main.rs`)
  - Config loaded before TUI initialization
  - CLI flag overrides applied to config
  - Terminal capabilities detected and evaluated
  - Color mode determined from CLI flag or auto-detection
  - Warning displayed if needed (before TUI init)
  - Config updated with warning acknowledgment

### Platform-Specific Notes

- **macOS Sequoia (Darwin 24) and earlier**
  - Terminal.app users see one-time compatibility notice
  - Automatic 256-color fallback for better rendering
  - Recommended to use iTerm2, Kitty, or Alacritty for RGB support

- **macOS Tahoe (Darwin 26) and later**
  - Terminal.app works well with RGB mode
  - No warnings or fallbacks needed
  - Full theme fidelity

- **Linux/Unix**
  - Config at `~/.config/treemd/config.toml` (XDG standard)
  - Terminal detection respects `supports-color` crate findings
  - Most modern terminals support RGB

- **All Platforms**
  - Theme persistence "just works"
  - CLI overrides respected for all flags
  - 256-color fallback available when needed

## [0.2.1] - 2025-11-16

### Fixed

- **Linux X11 Clipboard Support** - Resolved critical clipboard copy bug on Linux X11 environments (Arch, i3wm, etc.)
  - Clipboard instance now persists throughout app lifetime (required for X11 to serve paste requests)
  - Previously, clipboard was immediately dropped after copy, causing content to disappear on Linux
  - Fixes reported issue: "unable to copy the content of section using keybindings 'y/Y'" on Arch Linux + i3
  - macOS and Windows unaffected (different clipboard models)

- **Modal State Blocking** - Copy operations now work in all application modes
  - Added `y` (copy content) and `Y` (copy anchor) handlers to link follow mode
  - Added `y`/`Y` handlers to help mode (`?`)
  - Added `y`/`Y` handlers to theme picker mode (`t`)
  - Previously only worked in normal mode, causing confusion for users

### Added

- **Clipboard Status Feedback** - All copy operations now provide visual confirmation
  - Success: "✓ Section copied to clipboard"
  - Success: "✓ Anchor link copied: #heading-name"
  - Error: "✗ No heading selected"
  - Error: "✗ Could not extract section"
  - Error: "✗ Clipboard not available"
  - Error: "✗ Clipboard error: {details}"

- **Linux Clipboard Manager Recommendation** - Help screen now includes setup guidance
  - Recommends installing clipboard manager (clipit, parcellite, xclip) for best results on Linux
  - Helps users understand X11 clipboard behavior and workarounds

### Changed

- **Persistent Clipboard Architecture** - App struct now maintains clipboard instance
  - `clipboard: Option<arboard::Clipboard>` field added to App struct
  - Initialized once in `App::new()` and kept alive for entire session
  - Comprehensive error handling with Result pattern instead of silent failures
  - All clipboard errors now properly surfaced to user

- **Help Documentation** - Updated clipboard keybinding descriptions
  - Clarified that `y` and `Y` work in all modes (not just normal mode)
  - Added prominent note about Linux clipboard manager recommendation

### Technical

- **App State Enhancement** (`src/tui/app.rs`)
  - Added `clipboard: Option<arboard::Clipboard>` field (line 60)
  - Initialize clipboard in `App::new()` with `.ok()` fallback (line 134)
  - Rewrote `copy_content()` with comprehensive error handling (lines 608-631)
  - Rewrote `copy_anchor()` with comprehensive error handling (lines 633-657)

- **Event Handling Updates** (`src/tui/mod.rs`)
  - Added `y`/`Y` handlers to help mode (lines 61-62)
  - Added `y`/`Y` handlers to theme picker mode (lines 75-76)
  - Added `y`/`Y` handlers to link follow mode (lines 110-111)

- **UI Documentation** (`src/tui/ui.rs`)
  - Updated help text for copy operations (lines 504, 508)
  - Added Linux clipboard manager recommendation (lines 515-523)

- **Code Quality**
  - Zero clippy warnings
  - Clean compilation
  - Proper error propagation (no more silent `let _ =` failures)
  - Follows Rust best practices for Option and Result handling

### Platform-Specific Notes

- **Linux (X11)**: Persistent clipboard instance fixes paste failures. Clipboard manager recommended.
- **Linux (Wayland)**: Uses `wayland-data-control` feature, persistent instance recommended.
- **macOS**: Works as before (system manages clipboard, no persistence needed).
- **Windows**: Works as before (system manages clipboard, no persistence needed).

## [0.2.0] - 2025-11-13

### Added

- **Link Following System** - Complete markdown link navigation with visual feedback and multi-file support
  - Press `f` to enter link follow mode with interactive link picker popup
  - Navigate links with `Tab`/`Shift+Tab`, `j`/`k`, or arrow keys
  - Jump directly to links using number keys (`1-9`)
  - Visual popup shows all links in current section with highlighting
  - Selected link indicated with green arrow (▶), bold, and underline
  - Real-time status messages for all actions

- **Link Type Support** - Handles all markdown link formats
  - **Anchor links** - `[Go](#installation)` jumps to heading in current file
  - **Relative file links** - `[API](./docs/api.md)` loads markdown files
  - **File + anchor links** - `[Guide](./guide.md#usage)` loads file and jumps to section
  - **WikiLinks** - `[[README]]` and `[[README|docs]]` with Obsidian-style syntax
  - **External URLs** - `[GitHub](https://...)` opens in default browser + copies to clipboard

- **Navigation History** - Back/forward navigation between files
  - Press `b` or `Backspace` to go back to previous file
  - Press `Shift+F` to go forward in navigation history
  - Full state preservation (scroll position, selected heading)
  - Separate history stacks for back and forward navigation

- **Parent Jump** - Quick navigation to parent headings
  - Press `p` in normal mode to jump to parent heading in outline
  - Press `p` in link follow mode to jump to parent's links (stays in link mode)
  - Searches backwards for nearest heading with lower level
  - Status messages indicate when already at top-level

- **Cross-Platform Browser Integration** - Reliable URL opening
  - Uses `open` crate for macOS, Linux, Windows, and WSL support
  - Automatically opens external links in default browser
  - Fallback to clipboard if browser fails
  - User-friendly status messages for all outcomes

- **Live File Editing** - Edit files in default editor with auto-reload
  - Press `e` to open current file in editor (respects `$VISUAL` and `$EDITOR`)
  - Proper terminal suspension and restoration (follows ratatui best practices)
  - Auto-reloads file after editing with position preservation
  - Restores heading selection and scroll position when possible
  - Works with vim, nano, emacs, VS Code, or any configured editor
  - Uses `edit` crate for reliable cross-platform editor detection

### Changed

- **App State Enhancement** - Added comprehensive link following state management
  - New `AppMode` enum: `Normal`, `LinkFollow`, `Search`, `ThemePicker`, `Help`
  - `FileState` struct for navigation history with full document state
  - Link tracking: `links_in_view`, `selected_link_idx`, `file_history`, `file_future`
  - Temporary status message system with icons (✓, ⚠, ✗)

- **UI Enhancements** - Better visual feedback for all operations
  - Link navigator popup with styled content (80% width, 60% height)
  - Enhanced status bar shows current link details in link mode
  - Content title displays link count: `[Links: 3]`
  - Help screen updated with link following keybindings section

- **Event Handling** - New keyboard shortcuts for link navigation and editing
  - `f` - Enter link follow mode
  - `Tab`/`Shift+Tab` - Navigate links forward/backward
  - `j`/`k`/`↓`/`↑` - Navigate links (vim-style + arrows)
  - `1-9` - Jump directly to link by number
  - `Enter` - Follow selected link
  - `Esc` - Exit link follow mode
  - `p` - Jump to parent (context-aware)
  - `b`/`Backspace` - Go back
  - `Shift+F` - Go forward
  - `e` - Edit current file in default editor

### Technical

- **New Parser Module** - `src/parser/links.rs` (320 lines)
  - `Link` struct with text, target, and byte offset
  - `LinkTarget` enum for type-safe link representation
  - `extract_links()` function with two-pass parsing
  - 10 comprehensive tests covering all link types
  - Custom wikilink regex parser for `[[filename]]` syntax

- **Link Detection** - Robust parsing using pulldown-cmark
  - First pass: Standard markdown links via pulldown-cmark events
  - Second pass: Custom regex for wikilink syntax
  - Extracts link text, target, and byte offset for each link
  - Handles malformed links gracefully

- **File Resolution** - Smart path and wikilink handling
  - Resolves relative file paths from current file location
  - Wikilink search in current directory (`.md` extension added automatically)
  - Anchor normalization (lowercase, dash-separated)
  - Error handling with descriptive messages

- **Visual Rendering** - Popup overlay system
  - `render_link_picker()` function (130 lines)
  - Centered popup with styled spans for each link
  - Color-coded elements (green/yellow/white/gray)
  - Scrollable for many links
  - Footer with keybinding hints

- **State Management** - Clean separation of concerns
  - Link mode completely separate from normal navigation
  - History stacks preserve full document state
  - Status messages cleared on next keypress
  - Mode transitions preserve relevant state

- **Terminal Management** - Proper TUI suspension for external programs
  - `run_editor()` function handles terminal state transitions
  - Suspends TUI: LeaveAlternateScreen → disable_raw_mode
  - Spawns editor with full terminal control
  - Restores TUI: EnterAlternateScreen → enable_raw_mode → clear
  - Follows official ratatui best practices for external process spawning
  - Prevents rendering artifacts and ANSI escape code leakage

- **Dependencies Added**
  - `open = "5.3"` - Cross-platform URL/file opening
  - `edit = "0.1"` - Cross-platform editor detection and invocation

- **Code Quality**
  - Zero clippy warnings
  - All 21 tests passing (18 unit + 3 doc tests)
  - Comprehensive documentation
  - Clean error handling throughout

## [0.1.7] - 2025-01-10

### Fixed

- **Tab completion for current directory files** - Fixed bug where `treemd R<tab>` wouldn't complete to `README.md` in the current directory. Path::parent() returns empty string for simple filenames, which is now normalized to "." for proper completion matching.

### Added

- **Filename in title bar** - Title bar now displays the filename being viewed: "treemd - README.md - 15 headings"
- **Current heading in content pane** - Content pane header now shows the selected heading name instead of the generic "Content" label, providing better context while reading

### Changed

- **App struct enhancement** - Added `filename` field to track the source file for display purposes
- **Content pane title logic** - Title dynamically updates based on selected heading, falling back to "Content" when none selected

### Technical

- Normalized empty parent paths in file completer to fix `Path::new("R").parent()` returning `Some("")` instead of `Some(".")`
- Extracted filename from PathBuf when launching TUI mode using `file_name()` and `to_str()`

## [0.1.6] - 2025-01-09

### Fixed

- **TUI section extraction with inline markdown** - Fixed critical bug where selecting headings with inline formatting (like `**bold**`) would display the entire document instead of just that section
- **JSON output content extraction** - Fixed nested JSON output where parent sections incorrectly included child heading text in their content
- **Parent directory completions** - Shell completions now work with `../` relative paths and absolute paths, enabling navigation to parent directories

### Added

- **Offset-based parsing** - Implemented pulldown-cmark's `into_offset_iter()` for direct byte offset tracking, eliminating fragile string searching
- **Shared utilities module** - Created `parser/utils.rs` with `strip_markdown_inline()` and `get_heading_level()` helpers
- **Comprehensive test suite** - Added 8+ new tests covering bold headings, numbered headings, offset tracking, and section extraction edge cases
- **Context-aware completions** - Upgraded from `ArgValueCandidates` to `ArgValueCompleter` for dynamic path-based completions

### Changed

- **Heading struct enhancement** - Added `offset: usize` field to store byte position for O(1) section extraction
- **Parser optimization** - Changed from O(n²) string searching to O(n) offset-based extraction
- **Code deduplication** - Eliminated 40+ lines of duplicate code by centralizing utilities
- **Completion logic** - Completions now parse input path to determine target directory and filter appropriately

### Technical

- **DRY principle compliance** - Removed duplicate `strip_markdown_inline` and `get_heading_level` functions
- **Best practices adoption** - Using pulldown-cmark's built-in offset tracking as recommended by Rust markdown ecosystem
- **Performance improvement** - Section extraction now O(1) lookup instead of O(n) string search
- **Robustness improvement** - Handles all inline markdown formatting (bold, italic, code, strikethrough) correctly
- **Architecture cleanup** - Better separation of concerns with dedicated utils module
- **Zero clippy warnings** - Clean codebase with all lints addressed

## [0.1.5] - 2025-11-09

### Fixed

- **Binary corruption in releases** - Wrap binaries in platform-appropriate archives to preserve file permissions and prevent corruption through GitHub Actions artifact system
- **Executable permissions lost** - Fixed issue where Unix binaries lost +x permission during artifact upload/download
- **SHA256 mismatch** - Generate checksums at build time and verify after extraction to ensure binary integrity
- **Cache conflicts** - Use unique cache keys per target to prevent 409 conflicts in parallel builds
- **Cross-platform compatibility** - Use native tools on each platform (PowerShell on Windows, bash on Unix)

### Added

- **Individual SHA256 files** - Each binary now has a corresponding .sha256 file generated at build time
- **Combined SHA256SUMS** - All binaries included in a single SHA256SUMS file in releases for easy verification
- **Checksum verification** - Automated verification step that checksums match after artifact extraction
- **Build-time checksums** - SHA256 printed during build for traceability
- **Platform-specific packaging** - Unix binaries distributed as .tar.gz, Windows binaries as .zip

### Changed

- **Updated GitHub Actions** - Upgraded all actions to latest major versions for automatic updates and security
- **Optimized cross installation** - Use cargo-binstall for 100x faster installation (2s vs 3m39s)
  - Install from main branch (cross-rs hasn't released since v0.2.5 in Feb 2023)
  - Pinned to commit 8633ec6 (Nov 2025) for reproducibility
  - Follows 2025 best practices for actively-developed-but-not-released projects

### Technical

- Unix: tar.gz archives preserve executable permissions through artifact system
- Windows: zip archives created with PowerShell's Compress-Archive
- Unix: SHA256 generated with sha256sum, Windows: Get-FileHash cmdlet
- Cache keys now include both target and Cargo.lock hash
- Comprehensive logging at each stage (build, extract, verify)
- Release extraction handles both tar.gz and zip formats

## [0.1.4] - 2025-11-09

### Changed

- Version bump for development

## [0.1.3] - 2025-11-08

### Added

- **Shell tab completions** - Native dynamic completions for bash, zsh, and fish shells
- **Intelligent file filtering** - Tab completion intelligently filters to only show `.md` and `.markdown` files
- **Interactive setup helper** - `--setup-completions` flag to auto-detect shell and configure completion with one command
- **Auto shell detection** - Automatically detects bash, zsh, or fish and locates shell config files
- **Enhanced help system** - Comprehensive `--help` menu with detailed descriptions, examples, and usage patterns
- **Setup instructions** - Clear instructions for manual completion setup if automated setup is declined

### Changed

- **Feature enablement** - `unstable-dynamic` feature now enabled by default for seamless completion experience
- **Help documentation** - All CLI options now have detailed descriptions with inline examples

### Technical

- Integrated `clap_complete 4.5.60` with `unstable-dynamic` feature flag
- Implemented `CompleteEnv` for runtime completion generation
- Created custom `ArgValueCandidates` for markdown file filtering
- Added interactive setup module with shell detection (`src/cli/setup.rs`)

## [0.1.2] - 2025-11-08

### Fixed

- **Content display robustness** - Fixed critical bugs where content would disappear or show incorrect sections after navigation and collapse/expand operations
- **Selection preservation** - Selection now correctly preserved by heading text instead of index during collapse/expand operations
- **Content scroll reset** - Content scroll now properly resets to top when navigating between different sections
- **Dynamic content height** - Content height and scrollbar now correctly update based on the currently selected section
- **Collapse parent behavior** - Collapsing a parent heading now correctly selects the parent instead of an arbitrary item
- **Search filter preservation** - Search filtering now maintains the current selection when possible instead of always jumping to first item
- **Bookmark stability** - Bookmarks now store heading text instead of indices, remaining valid after collapse operations

### Technical

- Added `select_by_text()` helper method for robust text-based selection
- Added `update_content_metrics()` to synchronize content height and scroll state
- Added `previous_selection` tracking to detect selection changes
- Changed bookmark storage from `Option<usize>` to `Option<String>`

## [0.1.1] - 2025-11-08 - Add library

## [0.1.0] - 2025-11-08 - Initial Release 🚀

A modern markdown navigator with tree-based structural navigation and syntax highlighting.

### Features

#### 🎨 Interactive TUI

- **Dual-pane interface** - Navigate outline while viewing content
- **Syntax highlighting** - 50+ languages with full syntect integration
- **Vim-style navigation** - j/k, g/G, d/u for efficient browsing
- **Search & filter** - Press `/` to filter headings in real-time
- **Collapsible tree** - Expand/collapse sections with Space/Enter
- **Bookmarks** - Mark positions (`m`) and jump back (`'`)
- **Adjustable layout** - Toggle outline visibility, resize panes (20%, 30%, 40%)
- **Rich rendering** - Bold, italic, inline code, lists, blockquotes, code blocks
- **8 Beautiful Themes** - Ocean Dark (default), Nord, Dracula, Solarized, Monokai, Gruvbox, Tokyo Night, Catppuccin Mocha
- **Clipboard integration** - Copy section content (`y`) or anchor links (`Y`)
- **Help overlay** - Press `?` for keyboard shortcuts
- **Scrollbars** - Visual position indicators

#### ⚡ CLI Mode

- **List headings** - Quick overview of document structure (`-l`)
- **Tree visualization** - Hierarchical display with box-drawing (`--tree`)
- **Section extraction** - Extract specific sections by heading name (`-s`)
- **Smart filtering** - Filter by text or heading level (`--filter`, `-L`)
- **Multiple formats** - Plain text, JSON output (`-o json`)
- **Statistics** - Count headings by level (`--count`)

### Technical

- Built with Rust for performance and reliability
- Ratatui 0.29 for beautiful TUI rendering
- Syntect 5.2 for syntax highlighting
- Pulldown-cmark 0.13 for markdown parsing
- Arboard 3.4 for cross-platform clipboard support
- Optimized release binary with LTO and size optimization
- Comprehensive documentation on docs.rs
- MIT licensed
