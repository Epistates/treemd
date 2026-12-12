#![no_main]
use libfuzzer_sys::fuzz_target;
use treemd::{parse_markdown, parser::build_json_output, query};

fuzz_target!(|text: &str| {
    if text.len() > 8192 {
        return;
    }
    let doc = parse_markdown(text);
    let _ = build_json_output(&doc, None);
    let _ = query::execute(&doc, ".h | count");
    let _ = query::parse(text);
});
