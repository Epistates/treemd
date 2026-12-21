//! Translate actual HTML image tags for the Markdown block parser. Never
//! rewrite the stored document, code examples, or line numbers.
use html5gum::{Token, Tokenizer};
use pulldown_cmark::{Event, Parser, Tag};
use std::borrow::Cow;

pub(super) fn normalize(markdown: &str) -> Cow<'_, str> {
    if !markdown.match_indices('<').any(|(i, _)| {
        markdown
            .get(i..i + 4)
            .is_some_and(|s| s.eq_ignore_ascii_case("<img"))
    }) {
        return Cow::Borrowed(markdown);
    }
    let mut result = String::new();
    let mut cursor = 0;
    for (event, range) in Parser::new(markdown).into_offset_iter() {
        if !matches!(event, Event::InlineHtml(_) | Event::Start(Tag::HtmlBlock))
            || range.start < cursor
        {
            continue;
        }
        let fragment = &markdown[range.clone()];
        let Some(replacement) = images_and_text(fragment) else {
            continue;
        };
        result.push_str(&markdown[cursor..range.start]);
        result.push_str(&replacement);
        cursor = range.end;
    }
    if cursor == 0 {
        return Cow::Borrowed(markdown);
    }
    result.push_str(&markdown[cursor..]);
    Cow::Owned(result)
}

// Only unwrap simple presentation containers. Leave more complex HTML
// (including details, scripts and preformatted examples) to the parser.
fn images_and_text(html: &str) -> Option<String> {
    let mut result = String::new();
    let mut found = false;
    for token in Tokenizer::new(html).flatten() {
        match token {
            Token::StartTag(tag) if tag.name.as_slice() == b"img" => {
                let get = |name: &[u8]| std::str::from_utf8(tag.attributes.get(name)?).ok();
                let src = get(b"src")?.trim();
                if src.is_empty()
                    || src.contains(['<', '>', '\\'])
                    || src.chars().any(char::is_control)
                {
                    return None;
                }
                let alt = get(b"alt").unwrap_or_default();
                result.push_str("![");
                literal(&mut result, alt);
                result.push_str("](<");
                result.push_str(&src.replace('&', "&amp;"));
                result.push_str(">)");
                found = true;
            }
            Token::StartTag(tag)
                if !matches!(
                    tag.name.as_slice(),
                    b"p" | b"div" | b"center" | b"span" | b"a" | b"br"
                ) =>
            {
                return None;
            }
            Token::String(text) => literal(&mut result, std::str::from_utf8(&text).ok()?),
            _ => {}
        }
    }
    if !found {
        return None;
    }
    let lines = |s: &str| s.bytes().filter(|&b| b == b'\n').count();
    result.extend(std::iter::repeat_n(
        '\n',
        lines(html).checked_sub(lines(&result))?,
    ));
    Some(result)
}

fn literal(out: &mut String, text: &str) {
    for ch in text.chars() {
        if ch.is_ascii_punctuation() {
            out.push('\\');
        }
        out.push(ch);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::content::parse_content;

    #[test]
    fn centered_and_inline_images_preserve_source_lines() {
        let md = "<p align=center>\n<IMG alt='Logo' src='logo.svg'>\n</p>\n\nSee <img src=\"https://example.invalid/a?a=1&amp;b=2\"> here.\n";
        assert_eq!(normalize(md).lines().count(), md.lines().count());
        let blocks = parse_content(md, 1);
        assert_eq!(
            blocks
                .iter()
                .filter_map(|b| {
                    let crate::parser::Block::Paragraph { inline, .. } = b else {
                        return None;
                    };
                    inline.iter().find_map(|item| match item {
                        crate::parser::InlineElement::Image { src, .. } => Some(src.as_str()),
                        _ => None,
                    })
                })
                .collect::<Vec<_>>(),
            ["logo.svg", "https://example.invalid/a?a=1&b=2"]
        );
    }

    #[test]
    fn an_html_block_keeps_its_text_and_line_count() {
        let md = "<div>\n<img src='a b.png' alt='x [y]'> some text\n</div>\n";
        let rewritten = normalize(md);
        assert_eq!(rewritten.lines().count(), md.lines().count());
        assert!(rewritten.contains("some text"));
        let blocks = parse_content(md, 1);
        let [crate::parser::Block::Paragraph { inline, .. }] = blocks.as_slice() else {
            panic!("expected a paragraph, got {blocks:?}");
        };
        assert!(inline.iter().any(|item| matches!(item,
            crate::parser::InlineElement::Image { alt, src, .. }
                if alt == "x [y]" && src == "a b.png"
        )));
    }

    #[test]
    fn examples_are_not_pictures() {
        let md = "`<img src=x>`\n\n~~~html\n<img src=y>\n~~~\n\n<!-- <img src=z> -->\n\n<pre><img src=w></pre>\n";
        assert_eq!(normalize(md), md);
    }
}
