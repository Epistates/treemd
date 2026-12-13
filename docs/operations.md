# Storage and recovery

## Editing local documents

Checkbox changes save immediately. A table edit becomes pending when you
accept the cell. Use `:w` to save pending edits or `:u` to undo one.
A checkbox save leaves pending table edits in memory.

treemd requests an exclusive file lock, checks the source bytes and file
identity, then replaces the document with a synced temporary file in the
same directory. A lock held by another program prevents saving. On a
filesystem without advisory locks, such as an NFS mount on macOS, the save
goes ahead with the byte and identity checks alone. Other programs may
ignore advisory locks. A writer that changes a file between the final
check and replacement can still race the save. Network filesystems can also
differ in their locking and rename behavior.

The replacement keeps the file's permissions, group and extended
attributes, such as Finder tags. Files with multiple hard links on Unix,
files owned by another user, files with an attribute the new file cannot
take, and some destinations without rename support use an in-place write. Interruption can leave a partial file in
those cases. Keep backups of important documents.

If saving fails, run `:saveas PATH` with a new destination in an existing
directory. Relative paths start at the process working directory. Keep the
copy until you have reconciled the two versions. Use `:u` until the unsaved
counter clears, then `:reload`. The copy remains separate from the open file.

## Local session data

Both features are off by default. Enable either in the
[configuration file](../README.md#configuration).

```toml
[session]
recovery = true
remember_position = true
```

| Platform | Default state directory |
|---|---|
| Linux | `$XDG_STATE_HOME/treemd` or `~/.local/state/treemd` |
| macOS | `~/Library/Application Support/treemd` |
| Windows | `%LOCALAPPDATA%\treemd` |

Recovery writes a complete **plaintext** Markdown copy under
`recovery/draft-*.md` after an accepted table edit in a local document.
Each editing session has its own file. The editor removes it when the last
pending edit is saved, undone or discarded. Keystrokes in an open cell and
changes interrupted before a checkpoint completes may be lost.

After a crash, inspect the most recently modified draft files and compare
them with the original. Copy the desired text into a new file before
merging it. Remove stale drafts when you no longer need them. Protect the
state directory like the documents it contains. Leave recovery off when
local copies are prohibited.

Reading state records the heading index, scroll row, folded headings and
bookmark for each file path, with a fingerprint of the file's contents. A
file that has changed since, or has moved, opens at the top.
Back and forward history remains local to the running process. Removing
the per-document JSON files resets saved positions.

## Automation

```sh
treemd -q '.h | count' --query-output json-v1 --query-report README.md
```

For a document with six headings, stdout contains
`{"version":1,"results":[6]}`. The results array uses the same value shapes as
`--query-output json`. No matches produce `{"version":1,"results":[]}`.

The report is a JSON line on stderr. Successful evaluation includes
`version`, `exit_code`, `input_bytes`, `elapsed_us` and `results`. The last
field counts output values, so the heading count above yields one value.
Elapsed time covers query preparation and evaluation, excluding document
loading, Markdown parsing and output formatting. Format errors, query syntax
errors and evaluation failures provide `version`, `exit_code` and `error`.
An input error, such as a missing or unreadable file or a failed fetch,
gives `version`, `exit_code` (1) and `error` too. That tells it apart from
`-e` with no match, which also exits 1 but reports `results`. Argument
errors and unrelated warnings can still be plain text. Consumers should
check the process status and tolerate extra fields.

| Exit | Meaning |
|---|---|
| 0 | Successful evaluation |
| 1 | No matches with `-e`, or an input error before evaluation |
| 2 | Usage or output format error |
| 3 | Query syntax error |
| 5 | Evaluation error |

The default document ceiling is 100 MiB. A smaller
`TREEMD_MAX_INPUT_BYTES` applies to files, stdin, remote reads and saves to
the original file. Remote fetches are also capped at 10 MiB and stdin lines
at 10 MiB. The input budget does not cap process memory, query output or
runtime. Set independent resource limits when processing untrusted input.
A value of 0, above 104857600 or not a number is an error, so a typo cannot
quietly lift the limit. An empty value counts as unset.

## Verification

Run `just gate`, `just deny` and `just runtime-check` before release. The
runtime check uses a Unix pseudo-terminal and measures a fresh child process
on a 4,210,751-byte nested Markdown document. The heading-count query must
return six, finish within 15 seconds and stay within 96 MiB peak RSS.

Use the same machine and build profile for performance comparisons.

```sh
cargo bench --locked --bench documents -- --save-baseline before
# After changing the code
cargo bench --locked --bench documents -- --baseline before
```

Weekly CI uploads Criterion measurements, branch coverage and any fuzzing
failures. Reproduce with `just bench`, `just coverage` and `just fuzz`.
