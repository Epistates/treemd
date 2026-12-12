use clap::{ArgGroup, Parser, ValueEnum};
use std::path::PathBuf;

#[cfg(feature = "unstable-dynamic")]
use clap_complete::engine::{ArgValueCompleter, CompletionCandidate, ValueCompleter};

#[cfg(feature = "unstable-dynamic")]
const LONG_ABOUT: &str = "treemd - read markdown by its structure.\n\n\
With a file and no flags, treemd opens the TUI: an outline of the headings beside the\n\
content, with search, link following and table editing. The flags below list, extract\n\
and query a document from the shell instead.\n\n\
Examples:\n  \
treemd README.md              # Interactive TUI mode\n  \
treemd -l README.md           # List all headings\n  \
treemd --tree README.md       # Show heading tree\n  \
treemd -s Installation doc.md # Extract section\n  \
treemd --setup-completions    # Set up shell completions";

#[cfg(not(feature = "unstable-dynamic"))]
const LONG_ABOUT: &str = "treemd - read markdown by its structure.\n\n\
With a file and no flags, treemd opens the TUI: an outline of the headings beside the\n\
content, with search, link following and table editing. The flags below list, extract\n\
and query a document from the shell instead.\n\n\
Examples:\n  \
treemd README.md              # Interactive TUI mode\n  \
treemd -l README.md           # List all headings\n  \
treemd --tree README.md       # Show heading tree\n  \
treemd -s Installation doc.md # Extract section";

#[derive(Parser, Debug)]
#[command(name = "treemd")]
#[command(version)]
#[command(about = "A markdown navigator with tree-based structural navigation")]
#[command(long_about = LONG_ABOUT)]
// One mode at a time. Given two, all but one were silently ignored, by an
// order of precedence nobody could see: `-l --tree` printed a tree, and
// `--tree -s X` the whole tree.
#[command(group(
    ArgGroup::new("mode")
        .args(["list", "tree", "section", "count", "at_line", "query"])
        .multiple(false)
))]
// The modes that list headings, which the options shaping a listing need.
// Without one, those options were ignored and the TUI opened.
#[command(group(ArgGroup::new("listing").args(["list", "tree"]).multiple(false)))]
pub struct Cli {
    /// Markdown file(s) to view (.md or .markdown), directory, URL, or '-' for stdin
    ///
    /// Path to the markdown file to open. Use '-' to read from stdin.
    /// If a directory is specified, opens file picker in that directory.
    /// Only the first file is opened; any more are reported and ignored.
    /// If no file is specified and stdin is piped, input is read from stdin.
    /// http(s) URLs are fetched directly; `github:owner/repo` opens that
    /// repository's README.
    ///
    /// Examples:
    ///   treemd README.md         # Open file
    ///   treemd .                 # Open file picker in current directory
    ///   treemd docs/             # Open file picker in docs directory
    ///   treemd -                 # Read from stdin
    ///   cat doc.md | treemd -l   # Pipe markdown
    ///   treemd https://raw.githubusercontent.com/rust-lang/rust/HEAD/README.md
    ///   treemd github:epistates/treemd
    #[arg(verbatim_doc_comment)]
    #[cfg_attr(feature = "unstable-dynamic", arg(add = markdown_file_completer()))]
    #[cfg_attr(
        not(feature = "unstable-dynamic"),
        arg(value_hint = clap::ValueHint::FilePath)
    )]
    pub file: Vec<PathBuf>,

    /// Print a man page to stdout (roff format)
    ///
    /// Generates the treemd(1) man page for packaging:
    ///   treemd --man-page > treemd.1
    #[arg(verbatim_doc_comment)]
    #[arg(long = "man-page")]
    pub man_page: bool,

    /// Show heading at or before a specific line number (non-interactive)
    ///
    /// Finds and prints the heading that appears at or immediately before the
    /// given 1-indexed line. Useful for jumping to a location in the document
    /// structure (e.g. from an editor cursor position).
    ///
    /// Example: --at-line 42
    #[arg(long = "at-line", value_name = "LINE")]
    pub at_line: Option<usize>,

    /// List all headings in the document (non-interactive)
    ///
    /// Displays all headings with their level indicators (# for h1, ## for h2, etc.).
    /// Combine with --filter or --level to narrow results.
    #[arg(short = 'l', long = "list")]
    pub list: bool,

    /// Show heading tree structure with box-drawing characters (non-interactive)
    ///
    /// Renders the document structure as a visual tree using Unicode box-drawing.
    /// Shows parent-child relationships between headings hierarchically.
    #[arg(long = "tree")]
    pub tree: bool,

    /// Filter headings by text pattern (case-insensitive)
    ///
    /// Only shows headings containing the specified text.
    /// Works with --list or --tree modes.
    ///
    /// Example: --filter "install" matches "Installation" and "Installing"
    #[arg(long = "filter", value_name = "PATTERN", requires = "listing")]
    pub filter: Option<String>,

    /// Show each heading's line range as `[start-end]` (non-interactive)
    ///
    /// Appends the 1-indexed line range to every heading in --list or --tree
    /// plain output: `start` is the line the heading itself is on, `end` is
    /// the last line before the next heading at the same or a shallower
    /// level (or the last line of the document). A reader, human or LLM, can
    /// then fetch only the lines of the section it needs instead of the whole
    /// file.
    ///
    /// Example: -l -n prints `## Installation [12-34]`
    #[arg(short = 'n', long = "line-numbers", requires = "listing")]
    pub line_numbers: bool,

    /// Show only headings at specific level (1-6)
    ///
    /// Filters headings by their level:
    ///   1 = # (h1), 2 = ## (h2), 3 = ### (h3), etc.
    ///
    /// Example: -L 2 shows only ## headings
    #[arg(verbatim_doc_comment)]
    #[arg(
        short = 'L',
        long = "level",
        value_name = "LEVEL",
        value_parser = clap::builder::RangedU64ValueParser::<usize>::new().range(1..=6),
        requires = "listing"
    )]
    pub level: Option<usize>,

    /// Output format for --list and --tree modes
    #[arg(
        short = 'o',
        long = "output",
        default_value = "plain",
        requires = "listing"
    )]
    pub output: OutputFormat,

    /// Extract specific section by heading name
    ///
    /// Extracts content from a heading until the next heading of same or higher level.
    /// Useful for pulling specific sections from large documents.
    ///
    /// Example: -s "Usage" extracts the Usage section
    #[arg(short = 's', long = "section", value_name = "HEADING")]
    pub section: Option<String>,

    /// Count headings by level (shows statistics)
    ///
    /// Displays a summary showing how many headings exist at each level (h1-h6)
    /// and the total count.
    #[arg(long = "count")]
    pub count: bool,

    /// Set up shell completions interactively
    ///
    /// Interactive helper to configure tab completion for your shell (bash/zsh/fish).
    /// Detects your shell, finds the config file, and offers to add completion setup.
    /// Completions intelligently filter to show only .md/.markdown files.
    #[cfg(feature = "unstable-dynamic")]
    #[arg(long = "setup-completions")]
    pub setup_completions: bool,

    /// Set theme for TUI mode
    ///
    /// Override the saved theme preference. Available themes:
    /// OceanDark, Nord, Dracula, Solarized, Monokai, Gruvbox, TokyoNight, CatppuccinMocha, OneDark, RosePine, Kanagawa, Everforest, GitHubDark, CatppuccinLatte, SolarizedLight, GitHubLight, Terminal
    ///
    /// `auto` asks the terminal for its background and picks `theme_light` or
    /// `theme_dark` from the config (GitHubLight and OceanDark by default),
    /// OceanDark if the terminal does not answer.
    ///
    /// Example: --theme Nord
    #[arg(long = "theme", value_name = "THEME")]
    pub theme: Option<String>,

    /// Force a color mode instead of detecting one
    ///
    /// Example: --color-mode 256
    #[arg(long = "color-mode", value_name = "MODE")]
    pub color_mode: Option<ColorModeArg>,

    /// Disable image rendering in TUI mode
    ///
    /// Skip all image loading and display. Useful for terminals that don't
    /// support graphics protocols or if you prefer text-only rendering.
    /// This overrides the config file setting.
    #[arg(long = "no-images")]
    pub no_images: bool,

    /// Enable image rendering in TUI mode (override config)
    ///
    /// Force image rendering even if disabled in config.toml.
    /// Images will be displayed using the best available terminal graphics
    /// protocol (Kitty, iTerm2, Sixel) with halfblock Unicode fallback.
    #[arg(long = "images", conflicts_with = "no_images")]
    pub images: bool,

    /// Query expression for selecting/filtering document elements
    ///
    /// Uses a jq-like syntax for navigating and extracting markdown structure.
    /// Supports element selectors (.h2, .code, .link), filters, pipes, and more.
    ///
    /// Examples:
    ///   -q '.h2'                    # All h2 headings
    ///   -q '.code[rust]'            # Rust code blocks
    ///   -q '.h1[Features] > .h2'    # h2s under "Features"
    ///   -q '.link | url'            # All link URLs
    ///   -q '.h | select(contains("API"))' # Headings with "API"
    ///
    /// See --query-help for full documentation.
    #[arg(verbatim_doc_comment)]
    #[arg(short = 'q', long = "query", value_name = "EXPR")]
    pub query: Option<String>,

    /// Show query language documentation and examples
    ///
    /// Displays comprehensive help for the query language including:
    /// - Element selectors (.h1-6, .code, .link, etc.)
    /// - Filters and indexing
    /// - Built-in functions
    /// - Pipe composition
    /// - Output formats
    #[arg(verbatim_doc_comment)]
    #[arg(long = "query-help")]
    pub query_help: bool,

    /// Report query statistics or evaluation errors as versioned JSON on stderr.
    #[arg(long, requires = "query")]
    pub query_report: bool,

    /// Output format for query results
    ///
    /// Controls how query results are displayed:
    ///   plain       - Human-readable text (default)
    ///   json        - Compact JSON, always an array
    ///   json-v1     - Versioned object with a results array
    ///   json-pretty - Pretty-printed JSON array (alias: jsonp)
    ///   jsonl       - One JSON value per line
    ///   md          - Raw markdown
    ///   tree        - Tree structure
    ///
    /// Example: -q '.h2' --query-output json
    #[arg(verbatim_doc_comment)]
    #[arg(long = "query-output", value_name = "FORMAT", requires = "query")]
    pub query_output: Option<String>,

    /// Exit with status 1 when the query matches nothing
    ///
    /// Without it, a query that matches nothing still exits 0, as jq does,
    /// so a script cannot tell an empty result from a match. With it, the
    /// exit status says which. A query that does not parse exits 3 and one
    /// that fails while running exits 5, with or without it.
    ///
    /// Example: treemd -q '.h2[Install]' -e README.md || echo "no install section"
    #[arg(short = 'e', long = "exit-status", requires = "query")]
    pub exit_status: bool,
}

#[derive(Debug, Clone, ValueEnum)]
pub enum ColorModeArg {
    /// Automatically detect terminal capabilities
    Auto,
    /// Force RGB/true color mode
    Rgb,
    /// Force 256-color mode
    #[value(name = "256")]
    Color256,
    /// No color, as NO_COLOR asks: bold, underline and reverse video only
    None,
}

#[derive(Debug, Clone, ValueEnum)]
pub enum OutputFormat {
    /// Human-readable text
    Plain,
    /// With --list, the whole document as nested sections with their
    /// content; with --tree, an array of the headings
    Json,
    /// A box-drawing tree, as --tree prints
    Tree,
}

#[cfg(feature = "unstable-dynamic")]
fn markdown_file_completer() -> ArgValueCompleter {
    use std::ffi::OsStr;
    use std::path::Path;

    struct MarkdownCompleter;

    impl ValueCompleter for MarkdownCompleter {
        fn complete(&self, current: &OsStr) -> Vec<CompletionCandidate> {
            // Parse the input to extract the directory being completed
            // e.g., "../docs/README" -> directory="../docs", prefix="README"
            let input_str = current.to_string_lossy();
            let input_path = Path::new(input_str.as_ref());

            // Determine which directory to search
            let search_dir: &Path;
            let prefix: String;

            if input_str.is_empty() {
                // No input yet, show current directory
                search_dir = Path::new(".");
                prefix = String::new();
            } else if input_str.ends_with('/') || input_str.ends_with('\\') {
                // Ends with separator, show contents of that directory
                search_dir = input_path;
                prefix = String::new();
            } else {
                // Partial path, show completions in parent directory
                // NOTE: parent() returns Some("") for simple filenames like "R"
                // We need to normalize empty paths to "." for correct completion
                let parent = input_path.parent().unwrap_or(Path::new("."));
                search_dir = if parent.as_os_str().is_empty() {
                    Path::new(".")
                } else {
                    parent
                };
                prefix = input_path
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default();
            };

            // Read the target directory
            let entries = match std::fs::read_dir(search_dir) {
                Ok(entries) => entries,
                Err(_) => return vec![],
            };

            entries
                .filter_map(Result::ok)
                .filter_map(|entry| {
                    let path = entry.path();
                    let is_dir = path.is_dir();
                    let file_name = path.file_name()?.to_string_lossy().to_string();

                    // Filter by prefix if provided
                    if !prefix.is_empty()
                        && !file_name.to_lowercase().starts_with(&prefix.to_lowercase())
                    {
                        return None;
                    }

                    // Build the completion value relative to the original input
                    let completion_value = if search_dir == Path::new(".") {
                        file_name.clone()
                    } else {
                        search_dir.join(&file_name).to_string_lossy().to_string()
                    };

                    // Include directories and .md/.markdown files
                    if is_dir {
                        // Append trailing slash to directories for easier navigation
                        let mut dir_completion = completion_value;
                        if !dir_completion.ends_with('/') {
                            dir_completion.push('/');
                        }
                        Some(
                            CompletionCandidate::new(dir_completion).help(Some("directory".into())),
                        )
                    } else if let Some(ext) = path.extension() {
                        let ext_lower = ext.to_string_lossy().to_lowercase();
                        if ext_lower == "md" || ext_lower == "markdown" {
                            Some(CompletionCandidate::new(completion_value))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>()
        }
    }

    ArgValueCompleter::new(MarkdownCompleter)
}
