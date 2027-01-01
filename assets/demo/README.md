# README walkthrough

Run `just demo` from the repository root on macOS or Linux with Rust, Bun,
Node.js, and FFmpeg installed. HyperFrames uses headless Chrome. The first
render may download the browser and build dependencies.

The [capture test](../../src/tui/app/demo.rs) stages a temporary project with
the current README, changelog, documentation, and theme gallery. The demo
shows the shell prompt and runs `:open` in the command palette. It browses
into `docs/`, filters for the query guide, and checks back and forward
navigation. All edits happen in the copy, so
checking a task and editing a table leave the working tree alone. The drag
selects the install command and verifies its text without writing to the
clipboard. All images come from the checkout. The capture checks that pressing `e`
requests the local README at the selected heading’s line. The animation
previews that source with line numbers without launching a user’s editor.

In the shortcut table, the demo clicks **Action** to sort, then presses
`z` twice to expand the table and return to the same cell. The camera
zooms in as the reader filters for `heading` and edits row 1. Changing
“Move through headings in the outline” to “Browse headings” moves the row
from last to first among the three matches. The capture checks that undo
restores the cell and its position while keeping the filter.

The test records the rendered screens, pointer positions, captions, and
timing in `target/demo/scene`. [compose.mjs](compose.mjs) runs the local CLI against
the README and builds the displayed commands from the same arguments.
The SSH, GitHub, and URL examples are display-only. The local shell sequence
shows an excerpt from `--query-help`, lists headings with line ranges, extracts a section,
selects its shell block, and pipes Markdown into a link query for JSON output.
The final prompt shows how an agent can use the outline and section
extraction to save tokens on large files.
The [HyperFrames template](index.html) animates the captures and command
output in [demo.gif](../demo.gif).

If a heading or example changes, update the corresponding text in the
capture test. It fails when a target disappears or an expected interaction
stops working. Use `just screenshots` for the separate set of static UI
screens in every theme.
