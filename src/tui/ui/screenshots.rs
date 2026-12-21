//! Screenshots of the TUI, for reviewing how a change looks.
//!
//! `TREEMD_SCREENSHOTS=dir cargo test screenshots -- --ignored` draws a set
//! of screens in every theme and writes each as an SVG with its colors. Turn
//! them into PNGs with `rsvg-convert`. The test is ignored by default: it
//! checks nothing and writes files.

use super::render;
use crate::tui::app::App;
use crate::tui::terminal_compat::ColorMode;
use crate::tui::theme::ThemeName;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::style::{Color, Modifier};
use std::fmt::Write as _;

const CELL_W: f64 = 8.4;
const CELL_H: f64 = 18.0;
/// What `Color::Reset` stands for: a dark terminal's own colors.
const TERMINAL_FG: &str = "#d0d0d0";
const TERMINAL_BG: &str = "#16181d";

/// The 16 ANSI colors as a typical dark terminal draws them.
const ANSI: [&str; 16] = [
    "#1d1f21", "#cc6666", "#b5bd68", "#f0c674", "#81a2be", "#b294bb", "#8abeb7", "#c5c8c6",
    "#666666", "#d54e53", "#b9ca4a", "#e7c547", "#7aa6da", "#c397d8", "#70c0b1", "#eaeaea",
];

fn hex(color: Color, default: &str) -> String {
    let indexed = |i: u8| -> String {
        match i {
            0..=15 => ANSI[i as usize].to_string(),
            16..=231 => {
                let i = i - 16;
                let level = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
                format!(
                    "#{:02x}{:02x}{:02x}",
                    level(i / 36),
                    level((i / 6) % 6),
                    level(i % 6)
                )
            }
            _ => {
                let v = 8 + (i - 232) * 10;
                format!("#{v:02x}{v:02x}{v:02x}")
            }
        }
    };
    match color {
        Color::Reset => default.to_string(),
        Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
        Color::Indexed(i) => indexed(i),
        Color::Black => indexed(0),
        Color::Red => indexed(1),
        Color::Green => indexed(2),
        Color::Yellow => indexed(3),
        Color::Blue => indexed(4),
        Color::Magenta => indexed(5),
        Color::Cyan => indexed(6),
        Color::Gray => indexed(7),
        Color::DarkGray => indexed(8),
        Color::LightRed => indexed(9),
        Color::LightGreen => indexed(10),
        Color::LightYellow => indexed(11),
        Color::LightBlue => indexed(12),
        Color::LightMagenta => indexed(13),
        Color::LightCyan => indexed(14),
        Color::White => indexed(15),
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// `buffer` as an SVG, one rect per cell and one text per cell.
pub(crate) fn svg(buffer: &Buffer, picker: Option<&ratatui_image::picker::Picker>) -> String {
    let area = buffer.area;
    let width = f64::from(area.width) * CELL_W;
    let height = f64::from(area.height) * CELL_H;
    let mut out = String::new();
    let _ = writeln!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" font-family="Menlo, monospace" font-size="14" shape-rendering="crispEdges">"#
    );
    let _ = writeln!(
        out,
        r#"<rect width="{width}" height="{height}" fill="{TERMINAL_BG}"/>"#
    );
    // Paint all backgrounds before glyphs. A half-pixel overlap covers
    // rounding gaps when Chromium scales fractional cell widths in the GIF.
    let mut glyphs = String::new();
    // iTerm2 paints inline PNGs over the cells reserved for the image.
    let mut images = String::new();
    for y in 0..area.height {
        for x in 0..area.width {
            let cell = &buffer[(x, y)];
            let reversed = cell.modifier.contains(Modifier::REVERSED);
            let (fg, bg) = if reversed {
                (hex(cell.bg, TERMINAL_BG), hex(cell.fg, TERMINAL_FG))
            } else {
                (hex(cell.fg, TERMINAL_FG), hex(cell.bg, TERMINAL_BG))
            };
            let (px, py) = (f64::from(x) * CELL_W, f64::from(y) * CELL_H);
            {
                let _ = writeln!(
                    out,
                    r#"<rect x="{px}" y="{py}" width="{}" height="{CELL_H}" fill="{bg}"/>"#,
                    CELL_W + 0.5
                );
            }
            let symbol = cell.symbol();
            if let Some((_, file)) = symbol.split_once("]1337;File=inline=1;") {
                let (attrs, data) = file.split_once(':').unwrap();
                let png = data.split_once('\x07').unwrap().0;
                let pixels = |key: &str| {
                    attrs
                        .split(';')
                        .find_map(|attr| attr.strip_prefix(key))
                        .unwrap()
                        .trim_end_matches("px")
                        .parse::<f64>()
                        .unwrap()
                };
                let font = picker.unwrap().font_size();
                let w = pixels("width=") * CELL_W / f64::from(font.width);
                let h = pixels("height=") * CELL_H / f64::from(font.height);
                writeln!(images, r#"<image x="{px}" y="{py}" width="{w}" height="{h}" href="data:image/png;base64,{png}"/>"#).unwrap();
                continue;
            }
            if symbol.trim().is_empty() {
                continue;
            }
            let mut attrs = String::new();
            if cell.modifier.contains(Modifier::BOLD) {
                attrs.push_str(r#" font-weight="bold""#);
            }
            if cell.modifier.contains(Modifier::ITALIC) {
                attrs.push_str(r#" font-style="italic""#);
            }
            if cell.modifier.contains(Modifier::UNDERLINED) {
                attrs.push_str(r#" text-decoration="underline""#);
            }
            if cell.modifier.contains(Modifier::DIM) {
                attrs.push_str(r#" opacity="0.6""#);
            }
            let _ = writeln!(
                glyphs,
                r#"<text x="{px}" y="{}" fill="{fg}"{attrs}>{}</text>"#,
                py + CELL_H * 0.75,
                escape(symbol)
            );
        }
    }
    out.push_str(&glyphs);
    out.push_str(&images);
    out.push_str("</svg>\n");
    out
}

fn shot(app: &mut App, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| render(frame, app)).unwrap();
    svg(terminal.backend().buffer(), app.picker.as_ref())
}

const SAMPLE: &str = "# treemd\n\nA markdown navigator with **tree-based** structural navigation.\n\n\
## Features\n\n- Two panes: an *outline* and the content\n- [x] Queries with `tql`\n- [ ] Images in the terminal\n\n\
> [!TIP]\n> Press `t` to try every theme on the open document.\n\n\
```rust\nfn main() {\n    println!(\"hello\");\n}\n```\n\n\
| Key | Action |\n|-----|--------|\n| `j` | Next |\n| `k` | Previous |\n\n\
See the [README](https://github.com/epistates/treemd) and [Install](#install).\n\n\
### Navigation\n\nMove with `j` and `k`.\n\n### Search\n\nPress `/`.\n\n\
## Install\n\n### Cargo\n\n```sh\ncargo install treemd\n```\n\n### Homebrew\n\n```sh\nbrew install treemd\n```\n\n\
## Configuration\n\n### Themes\n\nSeventeen of them.\n\n### Keybindings\n\nRemap any key.\n\n## License\n\nMIT\n";

fn app(theme: ThemeName) -> App {
    app_in(theme, ColorMode::Rgb)
}

fn app_in(theme: ThemeName, mode: ColorMode) -> App {
    let mut app = app_on(SAMPLE, "README.md", theme, mode);
    app.jump_to_heading(1);
    app
}

fn app_on(markdown: &str, name: &str, theme: ThemeName, mode: ColorMode) -> App {
    let mut config = crate::Config::default();
    config.ui.theme = format!("{theme:?}");
    App::new(
        crate::parser::parse_markdown(markdown),
        name.into(),
        std::path::PathBuf::from(name),
        config,
        mode,
        false,
    )
}

#[test]
#[ignore = "writes screenshots; run with TREEMD_SCREENSHOTS=dir"]
fn screenshots() {
    use crate::keybindings::Action;
    use strum::IntoEnumIterator;

    let Some(dir) = std::env::var_os("TREEMD_SCREENSHOTS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();

    type Scene = (&'static str, fn(&mut App));
    let scenes: [Scene; 8] = [
        ("normal", |_| {}),
        ("help", |app| {
            app.execute_action(Action::ToggleHelp);
        }),
        ("themes", |app| {
            app.execute_action(Action::ToggleThemePicker);
        }),
        ("palette", |app| {
            app.execute_action(Action::OpenCommandPalette);
        }),
        ("search", |app| {
            app.execute_action(Action::EnterSearchMode);
            for c in "nav".chars() {
                app.apply_text_input_edit(crate::tui::app::TextInputEdit::Insert(c));
            }
        }),
        ("interactive", |app| {
            app.execute_action(Action::EnterInteractiveMode);
            app.execute_action(Action::InteractiveNext);
        }),
        ("links", |app| {
            app.jump_to_heading(0);
            app.execute_action(Action::EnterLinkFollowMode);
        }),
        ("files", |app| {
            app.execute_action(Action::OpenFilePicker);
        }),
    ];

    for theme in ThemeName::iter() {
        for (name, setup) in scenes {
            let mut app = app(theme);
            setup(&mut app);
            let file = dir.join(format!("{theme:?}-{name}.svg"));
            std::fs::write(file, shot(&mut app, 120, 34)).unwrap();
        }
    }
    // NO_COLOR: no color at all.
    for (name, setup) in scenes {
        let mut app = app_in(ThemeName::OceanDark, ColorMode::Mono);
        setup(&mut app);
        let file = dir.join(format!("mono-{name}.svg"));
        std::fs::write(file, shot(&mut app, 120, 34)).unwrap();
    }
    // A narrow terminal, where the footer has to choose.
    for (name, setup) in scenes {
        let mut app = app(ThemeName::OceanDark);
        setup(&mut app);
        let file = dir.join(format!("narrow-{name}.svg"));
        std::fs::write(file, shot(&mut app, 60, 20)).unwrap();
    }
}

#[test]
fn compact_layout_preserves_the_selected_title_and_whole_aliases() {
    use crate::keybindings::Action;
    let draw = |app: &mut App| {
        let mut terminal = Terminal::new(TestBackend::new(60, 20)).unwrap();
        terminal.draw(|frame| render(frame, app)).unwrap();
        terminal
            .backend()
            .buffer()
            .content
            .chunks(60)
            .map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>())
            .collect::<Vec<_>>()
    };
    for mode in [ColorMode::Mono, ColorMode::Indexed256, ColorMode::Rgb] {
        let mut app = app_in(ThemeName::OceanDark, mode);
        let rows = draw(&mut app);
        assert!(rows[3].contains("Features"), "{rows:?}");
        assert!(rows[4].contains("Navigation"), "{rows:?}");
        assert!(rows[18].contains("treemd › Features"), "{rows:?}");
        app.execute_action(Action::OpenCommandPalette);
        let rows = draw(&mut app);
        let toggle = rows
            .iter()
            .find(|row| row.contains("Toggle outline"))
            .unwrap();
        assert!(!toggle.contains("sideb"), "{toggle}");
    }
}

#[test]
fn truncation_keeps_graphemes_intact() {
    use super::util::{tail_with_ellipsis, truncate_with_ellipsis};
    assert_eq!(truncate_with_ellipsis("👩‍💻 ab", 3), "👩‍💻…");
    assert_eq!(tail_with_ellipsis("ab 👩‍💻", 3), "…👩‍💻");
    assert_eq!(truncate_with_ellipsis("中", 0), "");
}

#[test]
#[ignore = "writes document tool screenshots"]
fn document_tool_screenshots() {
    let Some(dir) = std::env::var_os("TREEMD_SCREENSHOTS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (name, command) in [("map", "map"), ("query", "query .h2 | text")] {
        let mut app = app_on(
            include_str!("../../../README.md"),
            "README.md",
            ThemeName::OceanDark,
            ColorMode::Rgb,
        );
        app.open_command_palette();
        app.apply_text_input_paste(command);
        if name == "map" {
            app.execute_selected_command();
        }
        let start = std::time::Instant::now();
        while !app.poll_tools() {
            assert!(start.elapsed().as_secs() < 10);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        std::fs::write(dir.join(format!("{name}.svg")), shot(&mut app, 108, 30)).unwrap();
    }
}

#[test]
#[ignore = "writes inspector screenshots"]
fn inspector_screenshots() {
    let Some(dir) = std::env::var_os("TREEMD_SCREENSHOTS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let sample = r##"# Release checklist

## Reader

- [x] Test theme contrast
- [x] Review keyboard shortcuts
- [ ] Compare the CLI and interactive queries
- [ ] Check narrow terminals
- [x] Render a local image

| Platform | Architecture | Tests | Status |
|---|---|---:|---|
| macOS | arm64 | 125 | Passed |
| Linux | x86_64 | 210 | Passed |
| Windows | x86_64 | 98 | Pending |
| Linux | arm64 | 182 | Passed |

```rust
fn headings(markdown: &str) -> Vec<&str> {
    markdown
        .lines()
        .filter_map(|line| line.strip_prefix("# "))
        .collect()
}
```

[Images](#images) · [Configuration](docs/reference.md) · [Repository](https://github.com/Epistates/treemd)

## Images

Choose a theme that works with your terminal.

![Theme gallery](assets/themes.png)

![Reading view](assets/screenshot.png)
"##;
    let mut app = app_on(sample, "checklist.md", ThemeName::OceanDark, ColorMode::Rgb);
    for i in [1, 2, 0] {
        app.visit_heading(i);
        app.poll_tools();
    }
    std::fs::write(dir.join("reading-table.svg"), shot(&mut app, 100, 28)).unwrap();
    app.enter_interactive_mode();
    std::fs::write(dir.join("task-focus.svg"), shot(&mut app, 100, 28)).unwrap();
    app.exit_interactive_mode();
    let id = app.content_view.tables[0].1;
    app.open_inline_table(id);
    app.tools.inspector.column = 2;
    app.command_palette_autocomplete();
    std::fs::write(dir.join("inline-table.svg"), shot(&mut app, 100, 28)).unwrap();
    app.execute_selected_command();
    app.apply_text_input_edit(crate::tui::app::TextInputEdit::Clear);
    app.apply_text_input_paste("156");
    std::fs::write(dir.join("inline-edit.svg"), shot(&mut app, 100, 28)).unwrap();
    app.execute_action(crate::keybindings::Action::CancelAction);
    app.close_command_palette();
    for cmd in [
        "history", "tasks", "code", "inspect", "gallery", "table", "diff",
    ] {
        app.open_command_palette();
        app.apply_text_input_paste(cmd);
        app.execute_selected_command();
        match cmd {
            "gallery" => {
                for path in ["assets/themes.png", "assets/screenshot.png"] {
                    let pixels = image::open(path).unwrap();
                    app.thumbnails.insert(
                        path.into(),
                        crate::tui::image_cache::Thumbnail::new(&pixels),
                    );
                }
                app.images_enabled = true;
            }
            "code" => {
                use crate::tui::app::{Target, handle_mouse};
                use crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
                let _ = shot(&mut app, 100, 28);
                let body = app.targets.area(Target::CodeBody).unwrap();
                let left = MouseButton::Left;
                for (kind, x, y) in [
                    (MouseEventKind::Down(left), 8, 2),
                    (MouseEventKind::Drag(left), 17, 4),
                    (MouseEventKind::Up(left), 17, 4),
                ] {
                    // Ignore the copy action so captures leave the host clipboard alone.
                    handle_mouse(
                        &mut app,
                        MouseEvent {
                            kind,
                            column: body.x + 7 + x,
                            row: body.y + y,
                            modifiers: KeyModifiers::NONE,
                        },
                    );
                }
                std::fs::write(dir.join("code-snippet.svg"), shot(&mut app, 100, 28)).unwrap();
                app.command_palette.selected = 0;
                app.command_palette_next();
                app.command_palette_autocomplete();
                app.command_palette_next();
                app.command_palette_next();
            }
            "table" => {
                app.tools.inspector.column = 2;
                app.command_palette_autocomplete();
            }
            _ => {}
        }
        std::fs::write(dir.join(format!("{cmd}.svg")), shot(&mut app, 100, 28)).unwrap();
        if cmd == "table" {
            app.execute_selected_command();
            app.apply_text_input_edit(crate::tui::app::TextInputEdit::Clear);
            app.apply_text_input_paste("104");
            app.execute_action(crate::keybindings::Action::ConfirmAction);
        }
        app.close_command_palette();
    }
}

#[test]
#[ignore = "captures an expanded table from the current reference guide"]
fn details_table_screenshot() {
    use crate::keybindings::Action;
    use crate::tui::interactive::ElementType;
    let Some(dir) = std::env::var_os("TREEMD_SCREENSHOTS") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let md = std::fs::read_to_string("docs/reference.md").unwrap();
    let mut app = app_on(&md, "reference.md", ThemeName::OceanDark, ColorMode::Rgb);
    let heading = app
        .document
        .headings
        .iter()
        .position(|h| h.text == "The TUI")
        .unwrap();
    app.visit_heading(heading);
    app.update_content_metrics();
    let summary = app.interactive_state.elements.iter().find(|e| matches!(&e.element_type, ElementType::Details {summary, ..} if summary.contains("Widget focus and tables"))).unwrap().id;
    app.interactive_state.toggle_details(summary);
    app.reindex_interactive_elements();
    let table = app
        .interactive_state
        .elements
        .iter()
        .filter(|e| e.id.block_idx == summary.block_idx && e.explorable_table())
        .nth(1)
        .unwrap()
        .id;
    app.open_inline_table(table);
    app.command_palette_next();
    app.tools.inspector.column = 1;
    app.execute_action(Action::ConfirmAction);
    assert_eq!(app.cell_edit_value, "Edit the cell");
    app.apply_text_input_paste(" in place");
    let screen = shot(&mut app, 110, 32);
    std::fs::write(dir.join("details-edit.svg"), screen).unwrap();
    app.execute_action(Action::ConfirmAction);
    assert_eq!(
        app.document.content,
        md.replace(
            "| `Enter` | Edit the cell |",
            "| `Enter` | Edit the cell in place |"
        )
    );
}
