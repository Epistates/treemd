//! GitHub math in the displayed copy of a section. Keep the source for
//! queries, editing, raw view and copying a display equation.
mod equation;

use latex_to_unicode::{
    ast::MathNode,
    parser::Parser as Latex,
    renderer::{RenderMode, Renderer},
    symbols::lookup_symbol,
};
use pulldown_cmark::{Event, Options, Parser};
use std::collections::HashMap;

/// The LaTeX parser and renderer are recursive. Bound both the input and
/// potential recursive steps (including unbraced commands and script chains).
fn parse(source: &str) -> Result<(Vec<MathNode>, String), String> {
    let source = source.trim();
    let clean: String = source
        .chars()
        .filter(|c| {
            (!c.is_control() || matches!(c, '\n' | '\r' | '\t'))
                && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .collect();
    if clean.len() > 4096 || clean.matches(['{', '\\', '^', '_']).count() > 64 {
        return Err(clean);
    }
    // A stray closing brace is otherwise silently discarded by the renderer.
    let mut depth = 0;
    let mut literals = HashMap::new();
    let mut chars = clean.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                // 0.1.1 renders unknown control words as bare letters. Keep
                // their backslash so the whole formula falls back to source.
                // The parser handles structural commands before symbol lookup.
                let name = chars
                    .as_str()
                    .split(|c: char| !c.is_alphabetic())
                    .next()
                    .unwrap();
                if !name.is_empty() && lookup_symbol(name).is_none() {
                    literals.insert(name.to_owned(), format!(r"\{name}"));
                }
                chars.next();
            }
            '{' => depth += 1,
            '}' if depth == 0 => return Err(clean),
            '}' => depth -= 1,
            _ => {}
        }
    }
    if depth != 0 {
        return Err(clean);
    }
    let mut parser = if literals.is_empty() {
        Latex::new(&clean)
    } else {
        Latex::with_symbols(&clean, literals.into())
    };
    let nodes = parser.parse();
    if parser.has_unsupported_commands() {
        return Err(clean);
    }
    let result = Renderer::new(RenderMode::Inline)
        .render(&nodes)
        .replace(r"\$", "$");
    if result.is_empty() || result.contains('\\') {
        Err(clean)
    } else {
        Ok((nodes, result))
    }
}

fn inline(source: &str) -> String {
    parse(source).map_or_else(|source| source, |(_, compact)| compact)
}

/// Natural height for the element index before the pane is laid out.
pub(super) fn height(source: &str) -> usize {
    match parse(source) {
        Ok((nodes, _)) => equation::Equation::layout(&nodes).height(),
        Err(source) => source.split('\n').count(),
    }
}

/// Keep the expression together. Wrapping individual rows of a fraction
/// would associate its numerator with the wrong denominator.
pub(super) fn display(source: &str, width: usize) -> (Vec<String>, usize) {
    match parse(source) {
        Ok((nodes, compact)) => equation::Equation::layout(&nodes)
            .rows(width)
            .unwrap_or_else(|| (vec![compact], 0)),
        Err(source) => (source.split('\n').map(str::to_owned).collect(), 0),
    }
}

/// Let Markdown decide where dollar delimiters are active. Code spans keep
/// operators and subscripts literal through the subsequent block parser.
/// Display equations reuse the existing selectable code widget.
pub(super) fn prepare(source: String, hide_display: bool) -> String {
    if !source.contains('$') {
        return source;
    }
    const DOLLAR: &str = "<span>$</span>";
    // Keep offsets identical while protecting a literal dollar from pairing
    // with the next expression. Only rewrite the corresponding HTML event.
    let masked = source
        .contains(DOLLAR)
        .then(|| source.replace(DOLLAR, "<span> </span>"));
    let options = Options::ENABLE_MATH
        | Options::ENABLE_TABLES
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_STRIKETHROUGH;
    let mut out = String::new();
    let mut cursor = 0;
    for (event, range) in
        Parser::new_ext(masked.as_deref().unwrap_or(&source), options).into_offset_iter()
    {
        if range.start < cursor {
            continue;
        }
        let mut end = range.end;
        let replacement = match event {
            Event::InlineHtml(_) if source[range.start..].starts_with(DOLLAR) => {
                end = range.start + DOLLAR.len();
                "&#36;".to_owned()
            }
            Event::InlineMath(tex) | Event::DisplayMath(tex) => {
                let display = source[range.clone()].starts_with("$$");
                let tex = tex
                    .strip_prefix('`')
                    .and_then(|s| s.strip_suffix('`'))
                    .unwrap_or(&tex);
                if tex.trim().is_empty() || tex.contains('`') {
                    continue;
                }
                let before = &source[cursor..range.start];
                let after = &source[end..];
                // A range such as $5-$10 is a pair of prices.
                if !display && after.starts_with(|c: char| c.is_ascii_digit()) {
                    continue;
                }
                if display
                    && before.rsplit('\n').next().unwrap_or("").trim().is_empty()
                    && after.split('\n').next().unwrap_or("").trim().is_empty()
                {
                    // Turning the equation into a fence or hiding it ends the
                    // paragraph, so a preceding hard break becomes literal.
                    if let Some(prefix) = before
                        .strip_suffix("\\\n")
                        .or_else(|| before.strip_suffix("\\\r\n"))
                        && !prefix.ends_with('\\')
                    {
                        out.push_str(prefix);
                        out.push('\n');
                        cursor = range.start;
                    }
                    if hide_display {
                        continue;
                    }
                    format!("```math\n{}\n```", tex.trim())
                } else if display && hide_display {
                    continue;
                } else {
                    let text = inline(tex).replace(['\r', '\n'], " ");
                    format!("`{text}`")
                }
            }
            _ => continue,
        };
        out.push_str(&source[cursor..range.start]);
        out.push_str(&replacement);
        cursor = end;
    }
    if cursor == 0 {
        return source;
    }
    out.push_str(&source[cursor..]);
    out
}

#[cfg(test)]
mod tests {
    use super::{display, inline};

    fn prepare(source: String) -> String {
        super::prepare(source, false)
    }

    #[test]
    fn github_examples() {
        for input in [r"$\sqrt{3x-1}+(1+x)^2$", r"$`\sqrt{3x-1}+(1+x)^2`$"] {
            assert_eq!(prepare(input.into()), "`√(3x-1)+(1+x)²`");
        }
        assert_eq!(prepare(r"$`\sqrt{\$4}`$".into()), "`√$4`");
        assert_eq!(
            prepare("Split <span>$</span>100 with $100/2$".into()),
            "Split &#36;100 with `100/2`"
        );
        let tex = r"\left( \sum_{k=1}^n a_k b_k \right)^2 \leq \left( \sum_{k=1}^n a_k^2 \right) \left( \sum_{k=1}^n b_k^2 \right)";
        assert_eq!(
            prepare(format!("**Title**\\\n$${tex}$$")),
            format!("**Title**\n```math\n{tex}\n```")
        );
        let value = inline(tex);
        assert!(
            value.contains('≤') && value.matches('∑').count() == 3 && value.contains('²'),
            "{value}"
        );
    }

    #[test]
    fn display_layout_uses_terminal_columns_and_a_shared_axis() {
        let (rows, axis) = display(r"x = \frac{界}{2}", 40);
        assert_eq!(axis, 1);
        assert_eq!(rows, ["     界", "x = ────", "     2"]);
        assert_eq!(display(r"x = \frac{界}{2}", 7).0, ["x = 界/2"]);
        let (rows, axis) = display(r"\sqrt{\frac{1}{2}}", 40);
        assert_eq!(axis, 2);
        assert_eq!(rows, [" ───", "│ 1", "│───", "√ 2"]);
        let (rows, axis) = display(r"A = \begin{bmatrix}界 & 2 \\ 3 & 4\end{bmatrix} + B", 40);
        assert_eq!(axis, 1);
        assert_eq!(rows, ["    ⎡ 界  2 ⎤", "A = ⎣ 3   4 ⎦ + B"]);
        let (rows, _) = display(r"\begin{aligned}x &= 1 \\ xy &= 2\end{aligned}", 40);
        assert_eq!(rows, [" x = 1", "xy = 2"]);
    }

    #[test]
    fn limits_and_delimiters_follow_the_height_of_the_sum() {
        let (rows, axis) = display(r"\left( \sum_{k=1}^n a_k b_k \right)^2", 80);
        assert_eq!(axis, 1);
        assert_eq!(rows, ["⎛ n       ⎞²", "⎜ ∑  aₖ bₖ⎟", "⎝k=1      ⎠"]);
    }

    #[test]
    fn bounded_plain_text_fallback() {
        for s in [r"\unknown{x}", r"\frac{\custom{x}}{2}", r"\frac{1}{2", "x}"] {
            assert_eq!(inline(s), s);
        }
        assert_eq!(inline("a\u{1b}\u{202e}b"), "ab");
        let deep = r"\sqrt".repeat(1000);
        assert_eq!(inline(&deep), deep);
        assert_eq!(inline(r"\frac{\alpha}{2}"), "α/2");
    }

    #[test]
    fn literal_dollars_and_examples() {
        for s in [
            "$5 and $10",
            "$5-$10",
            "$HOME and $PATH",
            r"\$x\$",
            "`$x^2$`",
            "~~~sh\n$x^2$\n~~~",
            "    $x^2$",
            "unclosed $x",
            "[a](https://example.invalid/$x$)",
        ] {
            assert_eq!(prepare(s.into()), s);
        }
        assert_eq!(prepare("$$\nx^2\n$$".into()), "```math\nx^2\n```");
    }
}
