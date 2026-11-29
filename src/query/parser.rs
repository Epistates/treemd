//! Parser for the query language.
//!
//! Parses tokens into an Abstract Syntax Tree (AST).

use std::sync::Arc;

use super::ast::Span;
use super::ast::*;
use super::builtins::compiled_regex;
use super::error::{QueryError, QueryErrorKind};
use super::lexer::{Token, TokenKind};

/// Maximum expression nesting depth. Guards against stack overflow on
/// pathological input such as tens of thousands of nested parentheses.
///
/// Each nesting level descends through ~11 recursive-descent frames, and a
/// debug build's frames are large, so the guard must trip well before the
/// thread stack is exhausted (empirically ~380 levels in a debug `cargo test`
/// thread). 256 leaves comfortable margin while still allowing far deeper
/// nesting than any real query needs.
const MAX_DEPTH: usize = 256;

/// Maximum height of the tree a query parses to.
///
/// `MAX_DEPTH` bounds what is written nested, but a chain written flat nests
/// too: `1 + 1 + 1` is a tree that leans left, one level for each operator,
/// and so do a run of indexes and a run of `elif` branches. Nothing held
/// those to any length. The evaluator walks such a chain in a loop, but
/// dropping the tree recurses once for each level, so a chain of 100,000
/// terms overflowed the stack and aborted the process. A height of 4096 is
/// dropped with room to spare on a 2 MiB stack in a debug build, and is far
/// longer than a chain anyone writes.
const MAX_HEIGHT: usize = 4096;

/// Parser state.
pub struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    source: &'a str,
    /// Current recursion depth through `parse_unary_expr`. Every recursive
    /// descent cycle passes through `parse_unary_expr`, so guarding there
    /// bounds total recursion.
    depth: usize,
    /// Height of the expression the last `parse_*` function returned: 1
    /// for a leaf, and one more than its tallest part for anything else.
    /// See [`MAX_HEIGHT`].
    height: usize,
}

impl<'a> Parser<'a> {
    fn new(tokens: &'a [Token], source: &'a str) -> Self {
        Self {
            tokens,
            pos: 0,
            source,
            depth: 0,
            height: 0,
        }
    }

    /// Record the height of an expression just built on parts of which the
    /// tallest has height `tallest`, or fail when that is over
    /// [`MAX_HEIGHT`].
    fn built_on(&mut self, tallest: usize) -> Result<(), QueryError> {
        self.height = tallest + 1;
        if self.height > MAX_HEIGHT {
            return Err(self.too_tall());
        }
        Ok(())
    }

    /// The span from `start` through the last token read: the whole of an
    /// expression that began at `start`.
    ///
    /// An expression's span used to be put together from those of its
    /// parts, but `.` has no span of its own and answers with the first
    /// character of the query, so `. + 1` anywhere was said to start at
    /// column 0.
    fn span_from(&self, start: Span) -> Span {
        let last = &self.tokens[self.pos.saturating_sub(1)];
        start.merge(last.span)
    }

    fn too_tall(&self) -> QueryError {
        QueryError::new(
            QueryErrorKind::RecursionLimit,
            self.current_span(),
            self.source.to_string(),
        )
        .with_help(format!(
            "a chain of operators, indexes or elif branches this long is a tree more than \
             {MAX_HEIGHT} levels tall; split it into several queries"
        ))
    }

    fn current(&self) -> &Token {
        self.tokens
            .get(self.pos)
            .unwrap_or(&self.tokens[self.tokens.len() - 1])
    }

    fn current_kind(&self) -> &TokenKind {
        &self.current().kind
    }

    fn current_span(&self) -> Span {
        self.current().span
    }

    fn is_at_end(&self) -> bool {
        matches!(self.current_kind(), TokenKind::Eof)
    }

    fn advance(&mut self) -> &Token {
        let current_pos = self.pos;
        if !self.is_at_end() {
            self.pos += 1;
        }
        self.tokens
            .get(current_pos)
            .unwrap_or(&self.tokens[self.tokens.len() - 1])
    }

    fn check(&self, kind: &TokenKind) -> bool {
        std::mem::discriminant(self.current_kind()) == std::mem::discriminant(kind)
    }

    fn expect(&mut self, kind: &TokenKind) -> Result<&Token, QueryError> {
        if self.check(kind) {
            Ok(self.advance())
        } else {
            Err(QueryError::new(
                QueryErrorKind::UnexpectedToken {
                    expected: vec![kind.name()],
                    found: self.current_kind().clone(),
                },
                self.current_span(),
                self.source.to_string(),
            ))
        }
    }

    fn matches(&mut self, kinds: &[TokenKind]) -> bool {
        for kind in kinds {
            if self.check(kind) {
                self.advance();
                return true;
            }
        }
        false
    }
}

/// Parse tokens into a Query AST.
pub fn parse(tokens: &[Token], source: &str) -> Result<Query, QueryError> {
    let mut parser = Parser::new(tokens, source);
    parse_query(&mut parser)
}

fn parse_query(p: &mut Parser) -> Result<Query, QueryError> {
    let mut expressions = vec![parse_piped_expr(p)?];

    // Handle multiple expressions separated by commas
    while p.matches(&[TokenKind::Comma]) {
        expressions.push(parse_piped_expr(p)?);
    }

    // Each keeps the text it came from, for errors found while it runs.
    let source: Arc<str> = Arc::from(p.source);
    for expression in &mut expressions {
        expression.source = Arc::clone(&source);
    }

    if !p.is_at_end() {
        return Err(QueryError::new(
            QueryErrorKind::UnexpectedToken {
                expected: vec!["end of query"],
                found: p.current_kind().clone(),
            },
            p.current_span(),
            p.source.to_string(),
        ));
    }

    Ok(Query::new(expressions))
}

fn parse_piped_expr(p: &mut Parser) -> Result<PipedExpr, QueryError> {
    let mut stages = vec![parse_hierarchy_expr(p)?];
    let mut tallest = p.height;

    // Handle pipes
    while p.matches(&[TokenKind::Pipe]) {
        stages.push(parse_hierarchy_expr(p)?);
        tallest = tallest.max(p.height);
    }

    // Several stages are one pipe node wherever the pipeline is part of an
    // expression (see `From<PipedExpr>`).
    if stages.len() > 1 {
        p.built_on(tallest)?;
    }

    Ok(PipedExpr::new(stages))
}

/// Whether `expr` is an element-selector expression — the only thing the
/// hierarchy operators (`>`, `>>`) are meaningful between. Used to disambiguate
/// `.h1 > .h2` (hierarchy) from `2 > .level` (numeric comparison).
fn is_element_selector(expr: &Expr) -> bool {
    match expr {
        Expr::Element { .. } | Expr::Hierarchy { .. } => true,
        Expr::Group { expr, .. } => is_element_selector(expr),
        // Selectors listed in parentheses, `(.h1, .h2) > .code`, which are
        // written as the array of them, iterated.
        Expr::Function { name, args, .. } if name == "_index" => matches!(
            &args[..],
            [
                Expr::Array { elements, .. },
                Expr::Literal {
                    value: Literal::Null,
                    ..
                }
            ] if elements.iter().all(is_element_selector)
        ),
        _ => false,
    }
}

fn parse_hierarchy_expr(p: &mut Parser) -> Result<Expr, QueryError> {
    let start = p.current_span();
    let mut expr = parse_or_expr(p)?;

    // Handle hierarchy operators (> and >>).
    //
    // `>>` is always the descendant operator. `>` is only the direct-child
    // hierarchy operator when BOTH operands are element selectors; otherwise it
    // is the numeric greater-than comparison (e.g. `select(2 > .level)`).
    loop {
        let descendant = p.check(&TokenKind::GtGt);
        let child_op = p.check(&TokenKind::Gt);
        let left_height = p.height;

        if descendant {
            p.advance();
            let child = parse_or_expr(p)?;
            p.built_on(left_height.max(p.height))?;
            expr = Expr::Hierarchy {
                parent: Box::new(expr),
                child: Box::new(child),
                direct: false,
                span: p.span_from(start),
            };
        } else if child_op {
            p.advance();
            let right = parse_or_expr(p)?;
            p.built_on(left_height.max(p.height))?;

            if is_element_selector(&expr) && is_element_selector(&right) {
                expr = Expr::Hierarchy {
                    parent: Box::new(expr),
                    child: Box::new(right),
                    direct: true,
                    span: p.span_from(start),
                };
            } else {
                expr = Expr::Binary {
                    op: BinaryOp::Gt,
                    left: Box::new(expr),
                    right: Box::new(right),
                    span: p.span_from(start),
                };
            }
        } else {
            break;
        }
    }

    Ok(expr)
}

fn parse_or_expr(p: &mut Parser) -> Result<Expr, QueryError> {
    let start = p.current_span();
    let mut left = parse_and_expr(p)?;

    while p.matches(&[TokenKind::Or]) {
        let left_height = p.height;
        let right = parse_and_expr(p)?;
        p.built_on(left_height.max(p.height))?;

        left = Expr::Binary {
            op: BinaryOp::Or,
            left: Box::new(left),
            right: Box::new(right),
            span: p.span_from(start),
        };
    }

    Ok(left)
}

fn parse_and_expr(p: &mut Parser) -> Result<Expr, QueryError> {
    let start = p.current_span();
    let mut left = parse_equality_expr(p)?;

    while p.matches(&[TokenKind::And]) {
        let left_height = p.height;
        let right = parse_equality_expr(p)?;
        p.built_on(left_height.max(p.height))?;

        left = Expr::Binary {
            op: BinaryOp::And,
            left: Box::new(left),
            right: Box::new(right),
            span: p.span_from(start),
        };
    }

    Ok(left)
}

fn parse_equality_expr(p: &mut Parser) -> Result<Expr, QueryError> {
    let start = p.current_span();
    let mut left = parse_comparison_expr(p)?;

    loop {
        let op = if p.matches(&[TokenKind::Eq]) {
            BinaryOp::Eq
        } else if p.matches(&[TokenKind::Ne]) {
            BinaryOp::Ne
        } else {
            break;
        };

        let left_height = p.height;
        let right = parse_comparison_expr(p)?;
        p.built_on(left_height.max(p.height))?;

        left = Expr::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
            span: p.span_from(start),
        };
    }

    Ok(left)
}

fn parse_comparison_expr(p: &mut Parser) -> Result<Expr, QueryError> {
    let start = p.current_span();
    let mut left = parse_alt_expr(p)?;

    loop {
        let op = if p.matches(&[TokenKind::Lt]) {
            BinaryOp::Lt
        } else if p.matches(&[TokenKind::Le]) {
            BinaryOp::Le
        } else if p.check(&TokenKind::Gt)
            && !(is_element_selector(&left)
                && matches!(
                    p.tokens.get(p.pos + 1).map(|t| &t.kind),
                    Some(TokenKind::Dot)
                ))
        {
            // `>` is left for the hierarchy rule only after a selector and
            // before a `.`, as in `.h1 > .h2`. Any `>` before a `.` used to
            // be left for it, and that rule binds loosest of all, so
            // `3 > .level and .level > 1` read as `3 > (.level and ...)`.
            p.advance();
            BinaryOp::Gt
        } else if p.matches(&[TokenKind::Ge]) {
            BinaryOp::Ge
        } else {
            break;
        };

        let left_height = p.height;
        let right = parse_alt_expr(p)?;
        p.built_on(left_height.max(p.height))?;

        left = Expr::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
            span: p.span_from(start),
        };
    }

    Ok(left)
}

fn parse_alt_expr(p: &mut Parser) -> Result<Expr, QueryError> {
    let start = p.current_span();
    let mut left = parse_additive_expr(p)?;

    while p.matches(&[TokenKind::SlashSlash]) {
        let left_height = p.height;
        let right = parse_additive_expr(p)?;
        p.built_on(left_height.max(p.height))?;

        left = Expr::Binary {
            op: BinaryOp::Alt,
            left: Box::new(left),
            right: Box::new(right),
            span: p.span_from(start),
        };
    }

    Ok(left)
}

fn parse_additive_expr(p: &mut Parser) -> Result<Expr, QueryError> {
    let start = p.current_span();
    let mut left = parse_multiplicative_expr(p)?;

    loop {
        let op = if p.matches(&[TokenKind::Plus]) {
            BinaryOp::Add
        } else if p.matches(&[TokenKind::Minus]) {
            BinaryOp::Sub
        } else {
            break;
        };

        let left_height = p.height;
        let right = parse_multiplicative_expr(p)?;
        p.built_on(left_height.max(p.height))?;

        left = Expr::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
            span: p.span_from(start),
        };
    }

    Ok(left)
}

fn parse_multiplicative_expr(p: &mut Parser) -> Result<Expr, QueryError> {
    let start = p.current_span();
    let mut left = parse_unary_expr(p)?;

    loop {
        let op = if p.matches(&[TokenKind::Star]) {
            BinaryOp::Mul
        } else if p.matches(&[TokenKind::Slash]) {
            BinaryOp::Div
        } else if p.matches(&[TokenKind::Percent]) {
            BinaryOp::Mod
        } else {
            break;
        };

        let left_height = p.height;
        let right = parse_unary_expr(p)?;
        p.built_on(left_height.max(p.height))?;

        left = Expr::Binary {
            op,
            left: Box::new(left),
            right: Box::new(right),
            span: p.span_from(start),
        };
    }

    Ok(left)
}

fn parse_unary_expr(p: &mut Parser) -> Result<Expr, QueryError> {
    // Depth guard: every recursive-descent cycle (parens, unary chains,
    // pipes inside groups, …) routes through here, so bounding this bounds
    // total parser recursion and prevents stack overflow on adversarial input.
    p.depth += 1;
    if p.depth > MAX_DEPTH {
        p.depth -= 1;
        return Err(QueryError::new(
            QueryErrorKind::RecursionLimit,
            p.current_span(),
            p.source.to_string(),
        ));
    }
    let result = parse_unary_expr_inner(p);
    p.depth -= 1;
    result
}

fn parse_unary_expr_inner(p: &mut Parser) -> Result<Expr, QueryError> {
    let start_span = p.current_span();

    // `not` with nothing after it to negate is jq's `not` filter, applied
    // to the input, as in `.draft | not`. Parsing it as the prefix operator
    // demanded an operand and failed at the end of the stage.
    if p.check(&TokenKind::Not)
        && matches!(
            p.tokens.get(p.pos + 1).map(|t| &t.kind),
            None | Some(
                TokenKind::Eof
                    | TokenKind::Pipe
                    | TokenKind::Comma
                    | TokenKind::RParen
                    | TokenKind::RBracket
                    | TokenKind::RBrace
                    | TokenKind::And
                    | TokenKind::Or
                    | TokenKind::Then
                    | TokenKind::Elif
                    | TokenKind::Else
                    | TokenKind::End
            )
        )
    {
        p.advance();
        p.height = 1;
        return Ok(Expr::Function {
            name: "not".to_string(),
            args: Vec::new(),
            span: start_span,
        });
    }

    // Prefix `not` takes a whole comparison, as Python's does, so
    // `not .level == 2` is `not (.level == 2)`. Binding tightest, it read as
    // `(not .level) == 2`, which is never true.
    if p.matches(&[TokenKind::Not]) {
        let expr = parse_equality_expr(p)?;
        p.built_on(p.height)?;
        return Ok(Expr::Unary {
            op: UnaryOp::Not,
            expr: Box::new(expr),
            span: p.span_from(start_span),
        });
    }

    if p.matches(&[TokenKind::Minus]) {
        let expr = parse_unary_expr(p)?;
        p.built_on(p.height)?;
        return Ok(Expr::Unary {
            op: UnaryOp::Neg,
            expr: Box::new(expr),
            span: p.span_from(start_span),
        });
    }

    parse_postfix_expr(p)
}

/// Build a pipe expression `left | right`, flattening when `left` is already a
/// `_pipe` so chains stay flat (`a | b | c` rather than `(a | b) | c`).
/// `left` is the expression the parser just returned and `right` a leaf, so
/// only a new pipe node adds to the height.
fn _pipe(p: &mut Parser, left: Expr, right: Expr, span: Span) -> Result<Expr, QueryError> {
    Ok(match left {
        Expr::Function {
            name,
            mut args,
            span: left_span,
        } if name == "_pipe" => {
            args.push(right);
            Expr::Function {
                name,
                args,
                span: left_span.merge(span),
            }
        }
        other => {
            p.built_on(p.height)?;
            Expr::Function {
                name: "_pipe".to_string(),
                args: vec![other, right],
                span,
            }
        }
    })
}

fn parse_postfix_expr(p: &mut Parser) -> Result<Expr, QueryError> {
    let start = p.current_span();
    let mut expr = parse_primary_expr(p)?;

    loop {
        if p.check(&TokenKind::Dot) {
            // Property access on the *result of* `expr`, e.g. `.h2.text`.
            //
            // The property must be applied to each value produced by the left
            // expression, not to the whole document. Model that as a pipe:
            // `expr | .name`. (`_pipe` is the evaluator's piping special form,
            // and it save/restores `current` around each stage.)
            //
            // The property's span is its own `.name`, which is where an
            // error about it should point, and the pipe's the whole chain.
            let dot_span = p.current_span();
            p.advance();
            let (name, name_span) = parse_key(p)?;

            let property = Expr::Property {
                name,
                span: dot_span.merge(name_span),
            };
            expr = _pipe(p, expr, property, p.span_from(start))?;
        } else if p.check(&TokenKind::LBracket) {
            // Index: [0], [-1], [0:3], [], or a key: ["my-key"]
            let (filter_or_index, span) = parse_filter_or_index(p)?;
            let index = match filter_or_index {
                FilterOrIndex::Index(index) => index,
                // `.["key"]` reads a key, as `.key` does. Brackets are how a
                // key with a dash or a space is written: `.fm["draft-of"]`.
                FilterOrIndex::Filter(Filter::Text {
                    pattern,
                    exact: true,
                    ..
                }) => {
                    let property = Expr::Property {
                        name: pattern,
                        span,
                    };
                    expr = _pipe(p, expr, property, p.span_from(start))?;
                    continue;
                }
                FilterOrIndex::Filter(_) => {
                    return Err(QueryError::new(
                        QueryErrorKind::InvalidFilter("expected index or key".to_string()),
                        span,
                        p.source.to_string(),
                    )
                    .with_help("quote a key to read it: [\"name\"]"));
                }
            };

            // An index here applies to what `expr` yields, so it is its
            // own node, which the evaluator handles. A selector takes its
            // first index where it is parsed. A second one used to be
            // folded into the selector in place of the first, so
            // `.h2[1:][0]` was `.h2[0]`. It counts as two levels: it is a
            // call that holds a list, which takes about twice the stack to
            // drop that a boxed operand does.
            p.built_on(p.height.max(2) + 1)?;
            expr = Expr::Function {
                name: "_index".to_string(),
                args: vec![
                    expr,
                    match index {
                        IndexOp::Single(n) => Expr::Literal {
                            value: Literal::Number(n as f64),
                            span,
                        },
                        IndexOp::Slice { start, end } => Expr::Array {
                            elements: vec![
                                Expr::Literal {
                                    value: start
                                        .map(|n| Literal::Number(n as f64))
                                        .unwrap_or(Literal::Null),
                                    span,
                                },
                                Expr::Literal {
                                    value: end
                                        .map(|n| Literal::Number(n as f64))
                                        .unwrap_or(Literal::Null),
                                    span,
                                },
                            ],
                            span,
                        },
                        IndexOp::Iterate => Expr::Literal {
                            value: Literal::Null,
                            span,
                        },
                    },
                ],
                span: p.span_from(start),
            };
        } else if p.check(&TokenKind::LParen) {
            // Function call with current expression as first argument
            // This handles: expr | func(args) where func might already be parsed
            break;
        } else {
            break;
        }
    }

    Ok(expr)
}

fn parse_primary_expr(p: &mut Parser) -> Result<Expr, QueryError> {
    let span = p.current_span();

    // A leaf, unless one of the forms below builds on other expressions.
    p.height = 1;

    // Identity: .
    if p.check(&TokenKind::Dot) {
        p.advance();

        // A dot not followed by a name is the identity, whatever comes
        // next: `. == "x"`, `. + 1`, and `.[]` (the postfix loop takes the
        // brackets). Only the end of the query and a few closers were
        // accepted before, so `select(. == "x")` was a parse error.
        //
        // A quoted name is always a key, as in jq: `."my-key"`.
        if let TokenKind::String(name) = p.current_kind().clone() {
            let name_span = p.current_span();
            p.advance();
            return Ok(Expr::Property {
                name,
                span: span.merge(name_span),
            });
        }
        if let TokenKind::Ident(name) = p.current_kind().clone() {
            let name_span = p.current_span();
            p.advance();

            // Check if it's an element type
            if let Some(kind) = ElementKind::from_str(&name) {
                // Parse optional filters. Front matter is one value with
                // keys, which no text filter would select among, so its
                // brackets go to the postfix loop: `.fm["my-key"]` reads
                // that key.
                let mut filters = Vec::new();
                while kind != ElementKind::FrontMatter && p.check(&TokenKind::LBracket) {
                    let (filter_or_index, filter_span) = parse_filter_or_index(p)?;

                    match filter_or_index {
                        FilterOrIndex::Filter(f) => filters.push(f),
                        FilterOrIndex::Index(idx) => {
                            // Index found - return element with index
                            return Ok(Expr::Element {
                                kind,
                                name,
                                filters,
                                index: Some(idx),
                                span: span.merge(filter_span),
                            });
                        }
                    }
                }

                return Ok(Expr::Element {
                    kind,
                    name,
                    filters,
                    index: None,
                    span: span.merge(name_span),
                });
            } else {
                // Property access
                return Ok(Expr::Property {
                    name,
                    span: span.merge(name_span),
                });
            }
        }

        return Ok(Expr::Identity);
    }

    // Parenthesized expression
    if p.matches(&[TokenKind::LParen]) {
        let mut listed = vec![parse_piped_expr(p).map(Expr::from)?];
        let mut tallest = p.height;
        while p.matches(&[TokenKind::Comma]) {
            listed.push(parse_piped_expr(p).map(Expr::from)?);
            tallest = tallest.max(p.height);
        }
        let end_span = p.current_span();
        p.expect(&TokenKind::RParen)?;
        let span = span.merge(end_span);

        // `(a, b)` yields what `a` does and then what `b` does, as in jq.
        // That is the array of both, iterated, which the evaluator already
        // has: `[a, b][]`.
        let expr = if listed.len() > 1 {
            p.built_on(tallest)?;
            p.built_on(p.height + 1)?;
            Expr::Function {
                name: "_index".to_string(),
                args: vec![
                    Expr::Array {
                        elements: listed,
                        span,
                    },
                    Expr::Literal {
                        value: Literal::Null,
                        span,
                    },
                ],
                span,
            }
        } else {
            listed.remove(0)
        };

        p.built_on(p.height)?;
        return Ok(Expr::Group {
            expr: Box::new(expr),
            span,
        });
    }

    // Object literal
    if p.matches(&[TokenKind::LBrace]) {
        return parse_object_literal(p, span);
    }

    // Array literal
    if p.matches(&[TokenKind::LBracket]) {
        return parse_array_literal(p, span);
    }

    // Conditional
    if p.matches(&[TokenKind::If]) {
        return parse_conditional(p, span);
    }

    // Literals
    if let TokenKind::String(s) = p.current_kind().clone() {
        p.advance();
        return Ok(Expr::Literal {
            value: Literal::String(s),
            span,
        });
    }

    if let TokenKind::Number(n) = p.current_kind().clone() {
        p.advance();
        return Ok(Expr::Literal {
            value: Literal::Number(n),
            span,
        });
    }

    if p.matches(&[TokenKind::True]) {
        return Ok(Expr::Literal {
            value: Literal::Bool(true),
            span,
        });
    }

    if p.matches(&[TokenKind::False]) {
        return Ok(Expr::Literal {
            value: Literal::Bool(false),
            span,
        });
    }

    if p.matches(&[TokenKind::Null]) {
        return Ok(Expr::Literal {
            value: Literal::Null,
            span,
        });
    }

    // Function call or identifier
    if let TokenKind::Ident(name) = p.current_kind().clone() {
        let name_span = p.current_span();

        // `_pipe` and `_index` are how the parser spells its own pipe and
        // postfix index forms. Typed by hand they reached those forms as if
        // they were part of the language.
        if matches!(name.as_str(), "_pipe" | "_index") {
            return Err(QueryError::new(
                QueryErrorKind::UnknownFunction(name),
                name_span,
                p.source.to_string(),
            ));
        }

        p.advance();

        // Check for function call
        if p.matches(&[TokenKind::LParen]) {
            let args = parse_function_args(p)?;
            let end_span = p.current_span();
            p.expect(&TokenKind::RParen)?;
            return Ok(Expr::Function {
                name,
                args,
                span: span.merge(end_span),
            });
        }

        // Bare identifier - could be a zero-arg function
        return Ok(Expr::Function {
            name,
            args: vec![],
            span: name_span,
        });
    }

    Err(QueryError::new(
        QueryErrorKind::UnexpectedToken {
            expected: vec!["expression"],
            found: p.current_kind().clone(),
        },
        span,
        p.source.to_string(),
    ))
}

/// What `.name` with nothing after it means: a selector when `name` is one
/// and is not quoted, and a key or property otherwise.
fn named(name: String, quoted: bool, span: Span) -> Expr {
    match ElementKind::from_str(&name) {
        Some(kind) if !quoted => Expr::Element {
            kind,
            name,
            filters: Vec::new(),
            index: None,
            span,
        },
        _ => Expr::Property { name, span },
    }
}

/// The name after a `.`: an identifier, or a quoted key (`.fm."my-key"`).
fn parse_key(p: &mut Parser) -> Result<(String, Span), QueryError> {
    let span = p.current_span();
    if let TokenKind::Ident(name) | TokenKind::String(name) = p.current_kind().clone() {
        p.advance();
        Ok((name, span))
    } else {
        Err(QueryError::new(
            QueryErrorKind::UnexpectedToken {
                expected: vec!["identifier", "string"],
                found: p.current_kind().clone(),
            },
            span,
            p.source.to_string(),
        ))
    }
}

enum FilterOrIndex {
    Filter(Filter),
    Index(IndexOp),
}

fn parse_filter_or_index(p: &mut Parser) -> Result<(FilterOrIndex, Span), QueryError> {
    let start_span = p.current_span();
    p.expect(&TokenKind::LBracket)?;

    // Empty brackets: []
    if p.check(&TokenKind::RBracket) {
        let end_span = p.current_span();
        p.advance();
        return Ok((
            FilterOrIndex::Index(IndexOp::Iterate),
            start_span.merge(end_span),
        ));
    }

    // Check for number (index or slice)
    if let TokenKind::Number(n) = p.current_kind().clone() {
        p.advance();
        let n = n as i64;

        // Check for slice
        if p.matches(&[TokenKind::Colon]) {
            let end = if let TokenKind::Number(e) = p.current_kind().clone() {
                p.advance();
                Some(e as i64)
            } else {
                None
            };
            let end_span = p.current_span();
            p.expect(&TokenKind::RBracket)?;
            return Ok((
                FilterOrIndex::Index(IndexOp::Slice {
                    start: Some(n),
                    end,
                }),
                start_span.merge(end_span),
            ));
        }

        let end_span = p.current_span();
        p.expect(&TokenKind::RBracket)?;
        return Ok((
            FilterOrIndex::Index(IndexOp::Single(n)),
            start_span.merge(end_span),
        ));
    }

    // Slice starting with :
    if p.matches(&[TokenKind::Colon]) {
        let end = if let TokenKind::Number(e) = p.current_kind().clone() {
            p.advance();
            Some(e as i64)
        } else {
            None
        };
        let end_span = p.current_span();
        p.expect(&TokenKind::RBracket)?;
        return Ok((
            FilterOrIndex::Index(IndexOp::Slice { start: None, end }),
            start_span.merge(end_span),
        ));
    }

    // Negative number
    if p.matches(&[TokenKind::Minus])
        && let TokenKind::Number(n) = p.current_kind().clone()
    {
        p.advance();
        let end_span = p.current_span();
        p.expect(&TokenKind::RBracket)?;
        return Ok((
            FilterOrIndex::Index(IndexOp::Single(-(n as i64))),
            start_span.merge(end_span),
        ));
    }

    // Regex filter. An invalid pattern is an error of the query, found
    // here and not at the first element it is tried on.
    if let TokenKind::Regex(pattern) = p.current_kind().clone() {
        let pattern_span = p.current_span();
        p.advance();
        let end_span = p.current_span();
        p.expect(&TokenKind::RBracket)?;
        let regex = compiled_regex(&pattern).map_err(|mut error| {
            error.0.span = pattern_span;
            error.0.source = p.source.to_string();
            error
        })?;
        let span = start_span.merge(end_span);
        return Ok((FilterOrIndex::Filter(Filter::Regex { regex, span }), span));
    }

    // String filter (exact match)
    if let TokenKind::String(s) = p.current_kind().clone() {
        p.advance();
        let end_span = p.current_span();
        p.expect(&TokenKind::RBracket)?;
        return Ok((
            FilterOrIndex::Filter(Filter::Text {
                pattern: s,
                exact: true,
                span: start_span.merge(end_span),
            }),
            start_span.merge(end_span),
        ));
    }

    // Identifier filter (substring match, or a link type). A keyword is a
    // word here like any other, so `.h[end]` finds "The End".
    let word = match p.current_kind() {
        TokenKind::Ident(name) => Some(name.clone()),
        other => other.keyword().map(str::to_string),
    };
    if let Some(name) = word {
        p.advance();
        let end_span = p.current_span();
        p.expect(&TokenKind::RBracket)?;

        // A link type name filters links by type; on anything else the
        // evaluator treats it as text.
        let filter = if matches!(
            name.as_str(),
            "anchor" | "external" | "relative" | "wikilink"
        ) {
            Filter::Type {
                type_name: name,
                span: start_span.merge(end_span),
            }
        } else {
            Filter::Text {
                pattern: name,
                exact: false,
                span: start_span.merge(end_span),
            }
        };

        return Ok((FilterOrIndex::Filter(filter), start_span.merge(end_span)));
    }

    Err(QueryError::new(
        QueryErrorKind::InvalidFilter("expected filter pattern or index".to_string()),
        p.current_span(),
        p.source.to_string(),
    ))
}

/// The arguments of a call. The height left behind is that of the call
/// they belong to.
fn parse_function_args(p: &mut Parser) -> Result<Vec<Expr>, QueryError> {
    let mut args = Vec::new();
    let mut tallest = 0;

    if !p.check(&TokenKind::RParen) {
        args.push(parse_piped_expr(p).map(Expr::from)?);
        tallest = tallest.max(p.height);

        while p.matches(&[TokenKind::Comma]) {
            args.push(parse_piped_expr(p).map(Expr::from)?);
            tallest = tallest.max(p.height);
        }
    }

    p.built_on(tallest)?;
    Ok(args)
}

fn parse_object_literal(p: &mut Parser, start_span: Span) -> Result<Expr, QueryError> {
    let mut pairs = Vec::new();
    let mut tallest = 0;

    if !p.check(&TokenKind::RBrace) {
        loop {
            // Key: identifier or string
            let key_span = p.current_span();
            let (key, quoted) = if let TokenKind::String(s) = p.current_kind().clone() {
                p.advance();
                (s, true)
            } else if let TokenKind::Ident(s) = p.current_kind().clone() {
                p.advance();
                (s, false)
            } else {
                return Err(QueryError::new(
                    QueryErrorKind::UnexpectedToken {
                        expected: vec!["identifier", "string"],
                        found: p.current_kind().clone(),
                    },
                    p.current_span(),
                    p.source.to_string(),
                ));
            };

            // A key on its own takes the value of that name from the
            // input, as in jq: `{level, text}` is
            // `{level: .level, text: .text}`.
            let value = if matches!(p.current_kind(), TokenKind::Comma | TokenKind::RBrace) {
                p.height = 1;
                named(key.clone(), quoted, key_span)
            } else {
                p.expect(&TokenKind::Colon)?;
                parse_piped_expr(p).map(Expr::from)?
            };
            tallest = tallest.max(p.height);
            pairs.push((key, value));

            if !p.matches(&[TokenKind::Comma]) {
                break;
            }
        }
    }

    let end_span = p.current_span();
    p.expect(&TokenKind::RBrace)?;
    p.built_on(tallest)?;

    Ok(Expr::Object {
        pairs,
        span: start_span.merge(end_span),
    })
}

fn parse_array_literal(p: &mut Parser, start_span: Span) -> Result<Expr, QueryError> {
    let mut elements = Vec::new();
    let mut tallest = 0;

    if !p.check(&TokenKind::RBracket) {
        loop {
            elements.push(parse_piped_expr(p).map(Expr::from)?);
            tallest = tallest.max(p.height);

            if !p.matches(&[TokenKind::Comma]) {
                break;
            }
        }
    }

    let end_span = p.current_span();
    p.expect(&TokenKind::RBracket)?;
    p.built_on(tallest)?;

    Ok(Expr::Array {
        elements,
        span: start_span.merge(end_span),
    })
}

/// One `if` or `elif` branch of a conditional: its condition, its `then`
/// expression, the span of the two, and the height of the taller.
struct Branch {
    condition: Expr,
    then_branch: Expr,
    span: Span,
    height: usize,
}

fn parse_conditional(p: &mut Parser, start_span: Span) -> Result<Expr, QueryError> {
    // Parse `if … then … [elif … then …]* [else …]`, then consume a single
    // closing `end`: `if a then b elif c then d else e end` needs exactly
    // one. Each `elif` is the `else` of the branch before it, so the
    // branches are collected in a loop and nested from the last one back.
    // They used to be parsed by recursion that nothing counted, and 60,000
    // of them overflowed the stack.
    let mut branches = Vec::new();
    let mut branch_span = start_span;
    let last_else = loop {
        let condition = parse_piped_expr(p).map(Expr::from)?;
        let mut height = p.height;

        if !p.matches(&[TokenKind::Then]) {
            return Err(QueryError::new(
                QueryErrorKind::MissingThen,
                p.current_span(),
                p.source.to_string(),
            ));
        }

        let then_branch = parse_piped_expr(p).map(Expr::from)?;
        height = height.max(p.height);
        branches.push(Branch {
            condition,
            then_branch,
            span: p.span_from(branch_span),
            height,
        });
        // Every branch is a level of the tree, so stop here rather than
        // after reading a hundred thousand of them.
        if branches.len() > MAX_HEIGHT {
            return Err(p.too_tall());
        }

        if p.matches(&[TokenKind::Elif]) {
            branch_span = p.current_span();
        } else if p.matches(&[TokenKind::Else]) {
            break Some(parse_piped_expr(p).map(Expr::from)?);
        } else {
            p.height = 0;
            break None;
        }
    };

    let end_span = p.current_span();
    if !p.matches(&[TokenKind::End]) {
        return Err(QueryError::new(
            QueryErrorKind::MissingEnd,
            p.current_span(),
            p.source.to_string(),
        ));
    }

    let mut else_branch = last_else.map(Box::new);
    while let Some(branch) = branches.pop() {
        p.built_on(branch.height.max(p.height))?;
        // The outermost conditional's span includes the `end`.
        let span = if branches.is_empty() {
            branch.span.merge(end_span)
        } else {
            branch.span
        };
        else_branch = Some(Box::new(Expr::Conditional {
            condition: Box::new(branch.condition),
            then_branch: Box::new(branch.then_branch),
            else_branch,
            span,
        }));
    }

    // The loop above always parses one branch, so there is a conditional.
    Ok(*else_branch.expect("a conditional has an `if` branch"))
}

// Convert PipedExpr to Expr (wrapping single stage or creating pipe chain)
impl From<PipedExpr> for Expr {
    fn from(piped: PipedExpr) -> Self {
        if piped.stages.len() == 1 {
            piped.stages.into_iter().next().unwrap()
        } else {
            // For multi-stage pipes, we wrap in a special form
            // The evaluator will handle this
            Expr::Function {
                name: "_pipe".to_string(),
                args: piped.stages,
                span: Span::default(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::lexer::tokenize;

    fn parse_str(s: &str) -> Result<Query, QueryError> {
        let tokens = tokenize(s)?;
        parse(&tokens, s)
    }

    #[test]
    fn test_identity() {
        let query = parse_str(".").unwrap();
        assert_eq!(query.expressions.len(), 1);
        assert!(matches!(query.expressions[0].stages[0], Expr::Identity));
    }

    #[test]
    fn test_element_selector() {
        let query = parse_str(".h2").unwrap();
        if let Expr::Element { kind, .. } = &query.expressions[0].stages[0] {
            assert_eq!(*kind, ElementKind::Heading(Some(2)));
        } else {
            panic!("Expected Element");
        }
    }

    #[test]
    fn test_element_with_filter() {
        let query = parse_str(".h2[Features]").unwrap();
        if let Expr::Element { kind, filters, .. } = &query.expressions[0].stages[0] {
            assert_eq!(*kind, ElementKind::Heading(Some(2)));
            assert_eq!(filters.len(), 1);
        } else {
            panic!("Expected Element with filter");
        }
    }

    #[test]
    fn test_element_with_index() {
        let query = parse_str(".h2[0]").unwrap();
        if let Expr::Element { index, .. } = &query.expressions[0].stages[0] {
            assert!(matches!(index, Some(IndexOp::Single(0))));
        } else {
            panic!("Expected Element with index");
        }
    }

    #[test]
    fn test_pipe() {
        let query = parse_str(".h2 | text").unwrap();
        assert_eq!(query.expressions[0].stages.len(), 2);
    }

    #[test]
    fn test_function_call() {
        let query = parse_str("select(contains(\"API\"))").unwrap();
        if let Expr::Function { name, args, .. } = &query.expressions[0].stages[0] {
            assert_eq!(name, "select");
            assert_eq!(args.len(), 1);
        } else {
            panic!("Expected Function");
        }
    }

    #[test]
    fn test_hierarchy() {
        let query = parse_str(".h1 > .h2").unwrap();
        if let Expr::Hierarchy { direct, .. } = &query.expressions[0].stages[0] {
            assert!(*direct);
        } else {
            panic!("Expected Hierarchy");
        }
    }

    #[test]
    fn test_comparison() {
        let query = parse_str(".level == 2").unwrap();
        if let Expr::Binary { op, .. } = &query.expressions[0].stages[0] {
            assert_eq!(*op, BinaryOp::Eq);
        } else {
            panic!("Expected Binary");
        }
    }

    #[test]
    fn test_elif_single_end() {
        // elif chains close with exactly one `end`.
        let query = parse_str("if true then 1 elif true then 2 else 3 end").unwrap();
        assert!(matches!(
            query.expressions[0].stages[0],
            Expr::Conditional { .. }
        ));
    }

    #[test]
    fn test_elif_too_many_ends_is_error() {
        // A stray second `end` is a parse error (trailing token).
        assert!(parse_str("if true then 1 elif true then 2 end end").is_err());
    }

    #[test]
    fn test_property_chain_is_pipe() {
        // `.h2.text` desugars to `.h2 | .text`.
        let query = parse_str(".h2.text").unwrap();
        if let Expr::Function { name, args, .. } = &query.expressions[0].stages[0] {
            assert_eq!(name, "_pipe");
            assert_eq!(args.len(), 2);
            assert!(matches!(args[0], Expr::Element { .. }));
            assert!(matches!(args[1], Expr::Property { .. }));
        } else {
            panic!(
                "Expected _pipe function, got {:?}",
                query.expressions[0].stages[0]
            );
        }
    }

    /// The internal pipe and index forms were callable by name, so
    /// `_pipe(.h, text)` worked as an undocumented pipe and `_index(.h, 0)`
    /// as an undocumented index, while `_index(.h)` was "Unknown function".
    #[test]
    fn test_internal_forms_cannot_be_called() {
        for query in ["_pipe(.h, text)", "_index(.h, 0)", "_pipe", ".h | _index"] {
            let err = parse_str(query).unwrap_err();
            assert!(
                matches!(err.0.kind, QueryErrorKind::UnknownFunction(_)),
                "{query}: {err}"
            );
        }
    }

    #[test]
    fn test_gt_between_non_selectors_is_comparison() {
        // `2 > .level` is a numeric comparison, not a hierarchy.
        let query = parse_str("2 > .level").unwrap();
        if let Expr::Binary { op, .. } = &query.expressions[0].stages[0] {
            assert_eq!(*op, BinaryOp::Gt);
        } else {
            panic!(
                "Expected Binary Gt, got {:?}",
                query.expressions[0].stages[0]
            );
        }
    }

    /// `>` before a `.` was always left for the hierarchy rule, which binds
    /// loosest, so it took everything after it as its right operand.
    #[test]
    fn test_gt_before_a_property_binds_tighter_than_and() {
        for query in [
            "3 > .level and .level > 1",
            ".level > 1 and 3 > .level",
            "true or 2 > .level",
        ] {
            let parsed = parse_str(query).unwrap();
            let Expr::Binary { op, right, .. } = &parsed.expressions[0].stages[0] else {
                panic!("{query}: expected Binary");
            };
            assert!(matches!(op, BinaryOp::And | BinaryOp::Or), "{query}");
            assert!(
                matches!(
                    **right,
                    Expr::Binary {
                        op: BinaryOp::Gt,
                        ..
                    }
                ),
                "{query}"
            );
        }
        let parsed = parse_str("not 2 > .level").unwrap();
        assert!(matches!(
            parsed.expressions[0].stages[0],
            Expr::Unary {
                op: UnaryOp::Not,
                ..
            }
        ));
    }

    #[test]
    fn test_gt_between_selectors_is_hierarchy() {
        let query = parse_str(".h1 > .h2").unwrap();
        assert!(matches!(
            query.expressions[0].stages[0],
            Expr::Hierarchy { direct: true, .. }
        ));
    }

    /// A flat chain is a tree one level taller for each operator, and
    /// nothing bounded it: dropping the tree for 100,000 `+` terms
    /// overflowed the stack.
    #[test]
    fn test_a_tree_taller_than_the_limit_is_refused() {
        // `MAX_HEIGHT - 1` operators over a leaf is as tall as allowed.
        let tallest = vec!["1"; MAX_HEIGHT].join("+");
        assert!(parse_str(&tallest).is_ok());

        let err = parse_str(&format!("{tallest}+1")).unwrap_err();
        assert!(matches!(err.0.kind, QueryErrorKind::RecursionLimit));
        assert!(
            err.0
                .help
                .as_deref()
                .is_some_and(|h| h.contains("4096 levels tall"))
        );

        // The height is the tree's, not one chain's: a chain can be the
        // first operand of another.
        let half = vec!["1"; MAX_HEIGHT / 2].join("+");
        assert!(parse_str(&format!("({half}) * 2")).is_ok());
        let err = parse_str(&format!("({half}){}", " * 2".repeat(MAX_HEIGHT / 2))).unwrap_err();
        assert!(matches!(err.0.kind, QueryErrorKind::RecursionLimit));

        // Operands side by side do not add up.
        let wide = format!("[{}]", [half.as_str(); 8].join(", "));
        assert!(parse_str(&wide).is_ok());

        // An `elif` is a level too, and a run of them is nested back from
        // the last, each the `else` of the one before.
        let elifs = "elif false then 0 ".repeat(MAX_HEIGHT);
        let err = parse_str(&format!("if false then 0 {elifs}end")).unwrap_err();
        assert!(matches!(err.0.kind, QueryErrorKind::RecursionLimit));
        let query = parse_str("if .a then 1 elif .b then 2 elif .c then 3 else 4 end").unwrap();
        let mut branch = &query.expressions[0].stages[0];
        let mut branches = 0;
        while let Expr::Conditional { else_branch, .. } = branch {
            branches += 1;
            branch = else_branch.as_deref().expect("the chain ends in an else");
        }
        assert_eq!(branches, 3);
        assert!(matches!(branch, Expr::Literal { .. }));
    }

    #[test]
    fn test_deeply_nested_parens_errors_not_overflow() {
        // 50k nested parens must error with RecursionLimit, not stack-overflow.
        // Run on a thread with a production-sized (8 MiB) stack: the depth guard
        // (MAX_DEPTH) is tuned for the real main thread, whereas libtest worker
        // threads default to a smaller 2 MiB stack.
        std::thread::Builder::new()
            .stack_size(8 * 1024 * 1024)
            .spawn(|| {
                let depth = 50_000;
                let mut q = String::with_capacity(depth * 2 + 1);
                q.push_str(&"(".repeat(depth));
                q.push('.');
                q.push_str(&")".repeat(depth));
                let err = parse_str(&q).unwrap_err();
                assert!(matches!(err.0.kind, QueryErrorKind::RecursionLimit));
            })
            .unwrap()
            .join()
            .unwrap();
    }
}
