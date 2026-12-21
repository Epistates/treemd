use criterion::{Criterion, criterion_group, criterion_main};
use std::hint::black_box;
use treemd::keybindings::Action;
use treemd::{App, Config, parse_markdown, query, tui::ColorMode};

fn documents(c: &mut Criterion) {
    let nested = format!(
        "# A\n## B\n### C\n#### D\n##### E\n###### F\n{}",
        "Text. ".repeat(175_000)
    );
    c.bench_function("parse 1 MiB", |b| {
        b.iter(|| parse_markdown(black_box(&nested)))
    });
    let doc = parse_markdown(&nested);
    let count = query::parse(".h | count").unwrap();
    c.bench_function("nested heading count", |b| {
        b.iter(|| query::engine(&doc).execute(black_box(&count)).unwrap())
    });

    let many = "# Heading\n[link](url)\n".repeat(10_000);
    let doc = parse_markdown(&many);
    let mut engine = query::engine(&doc);
    let links = query::parse(".link | count").unwrap();
    c.bench_function("repeat link count", |b| {
        b.iter(|| engine.execute(black_box(&links)).unwrap())
    });
    let mut app = App::new(
        doc,
        "bench.md".into(),
        "bench.md".into(),
        Config::default(),
        ColorMode::Mono,
        false,
    );
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 32)).unwrap();
    c.bench_function("draw 10000-heading viewport", |b| {
        b.iter(|| {
            terminal
                .draw(|frame| treemd::tui::render(frame, &mut app))
                .unwrap();
        });
    });
    app.set_viewport_height(30);
    c.bench_function("navigate 10000 headings", |b| {
        b.iter(|| {
            app.jump_to_heading(9999);
            app.update_content_metrics();
            app.jump_to_heading(0);
            app.update_content_metrics();
        })
    });
    let md = format!(
        "| key | value |\n|---|---|\n| one | two |\n\n{}",
        "# Heading\nBody.\n".repeat(1000)
    );
    let mut editor = App::new(
        parse_markdown(&md),
        "table.md".into(),
        "table.md".into(),
        Config::default(),
        ColorMode::Mono,
        false,
    );
    editor.enter_interactive_mode();
    editor.activate_interactive_element().unwrap();
    c.bench_function("edit and undo before 1000 headings", |b| {
        b.iter(|| {
            editor.execute_action(Action::InteractiveActivate);
            editor.cell_edit_value = "expanded".into();
            editor.execute_action(Action::ConfirmAction);
            assert!(editor.has_unsaved_changes());
            editor.execute_action(Action::UndoEdit);
            assert!(!editor.has_unsaved_changes());
        });
    });
}

criterion_group!(benches, documents);
criterion_main!(benches);
