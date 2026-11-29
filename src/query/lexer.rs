//! Lexer/tokenizer for the query language.
//!
//! Converts a query string into a stream of tokens for parsing.

use super::ast::Span;
use super::error::{QueryError, QueryErrorKind};

/// Token types for the query language.
#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    // Punctuation
    Dot,      // .
    Pipe,     // |
    Comma,    // ,
    Colon,    // :
    LBracket, // [
    RBracket, // ]
    LParen,   // (
    RParen,   // )
    LBrace,   // {
    RBrace,   // }
    Gt,       // >
    GtGt,     // >>
    Question, // ?

    // Operators
    Eq,         // ==
    Ne,         // !=
    Lt,         // <
    Le,         // <=
    Ge,         // >=
    Plus,       // +
    Minus,      // -
    Star,       // *
    Slash,      // /
    Percent,    // %
    SlashSlash, // //

    // Keywords
    And,
    Or,
    Not,
    If,
    Then,
    Elif,
    Else,
    End,
    True,
    False,
    Null,

    // Literals
    String(String),
    Number(f64),
    /// The pattern of a regex filter, `[/pattern/]`
    Regex(String),

    // Identifiers
    Ident(String),

    // End of input
    Eof,
}

impl TokenKind {
    pub fn name(&self) -> &'static str {
        match self {
            TokenKind::Dot => "'.'",
            TokenKind::Pipe => "'|'",
            TokenKind::Comma => "','",
            TokenKind::Colon => "':'",
            TokenKind::LBracket => "'['",
            TokenKind::RBracket => "']'",
            TokenKind::LParen => "'('",
            TokenKind::RParen => "')'",
            TokenKind::LBrace => "'{'",
            TokenKind::RBrace => "'}'",
            TokenKind::Gt => "'>'",
            TokenKind::GtGt => "'>>'",
            TokenKind::Question => "'?'",
            TokenKind::Eq => "'=='",
            TokenKind::Ne => "'!='",
            TokenKind::Lt => "'<'",
            TokenKind::Le => "'<='",
            TokenKind::Ge => "'>='",
            TokenKind::Plus => "'+'",
            TokenKind::Minus => "'-'",
            TokenKind::Star => "'*'",
            TokenKind::Slash => "'/'",
            TokenKind::Percent => "'%'",
            TokenKind::SlashSlash => "'//'",
            TokenKind::And => "'and'",
            TokenKind::Or => "'or'",
            TokenKind::Not => "'not'",
            TokenKind::If => "'if'",
            TokenKind::Then => "'then'",
            TokenKind::Elif => "'elif'",
            TokenKind::Else => "'else'",
            TokenKind::End => "'end'",
            TokenKind::True => "'true'",
            TokenKind::False => "'false'",
            TokenKind::Null => "'null'",
            TokenKind::String(_) => "string",
            TokenKind::Number(_) => "number",
            TokenKind::Regex(_) => "regex",
            TokenKind::Ident(_) => "identifier",
            TokenKind::Eof => "end of input",
        }
    }

    /// The source text of a keyword token, for places where a keyword is
    /// just a word, such as the `[end]` in `.h[end]`.
    pub fn keyword(&self) -> Option<&'static str> {
        Some(match self {
            TokenKind::And => "and",
            TokenKind::Or => "or",
            TokenKind::Not => "not",
            TokenKind::If => "if",
            TokenKind::Then => "then",
            TokenKind::Elif => "elif",
            TokenKind::Else => "else",
            TokenKind::End => "end",
            TokenKind::True => "true",
            TokenKind::False => "false",
            TokenKind::Null => "null",
            _ => return None,
        })
    }
}

/// A token with its source location.
#[derive(Debug, Clone)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

impl Token {
    pub fn new(kind: TokenKind, span: Span) -> Self {
        Self { kind, span }
    }
}

/// Lexer state.
struct Lexer<'a> {
    input: &'a str,
    chars: std::iter::Peekable<std::str::CharIndices<'a>>,
    pos: usize,
    /// A bare word found inside a filter's brackets, returned as the token
    /// after the `[` (see [`Lexer::bare_filter_word`]).
    pending: Option<Token>,
}

impl<'a> Lexer<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            input,
            chars: input.char_indices().peekable(),
            pos: 0,
            pending: None,
        }
    }

    /// What stands between a filter's brackets, when it is a regex or a
    /// bare word, as one token, and the byte its `]` is at.
    ///
    /// `open` is the byte just past the `[`. Only a `[` right after a name or
    /// another filter's `]` opens a filter.
    fn filter_token(&self, open: usize, prev: Option<&Token>) -> Option<(TokenKind, usize)> {
        let prev = prev?;
        if !matches!(prev.kind, TokenKind::Ident(_) | TokenKind::RBracket)
            || prev.span.end + 1 != open
        {
            return None;
        }
        if let Some((pattern, close)) = self.regex_filter(open) {
            return Some((TokenKind::Regex(pattern), close));
        }
        let (word, close) = self.bare_filter_word(open)?;
        Some((TokenKind::Ident(word), close))
    }

    /// The pattern of a regex filter, `/pattern/`, and where the filter's
    /// `]` is.
    ///
    /// The pattern ends at the `/` that the `]` follows. It can hold a `/`
    /// of its own, and inside a character class a `]`: the first `]` after
    /// the `[` is not where `.h[/[0-9]+/]` ends. Text that only starts with
    /// a `/`, such as `.h[/usr/bin]`, is not a regex.
    fn regex_filter(&self, open: usize) -> Option<(String, usize)> {
        let rest = &self.input[open..];
        let body = rest.trim_start().strip_prefix('/')?;
        let body_at = open + rest.len() - body.len();

        let mut escaped = false;
        // How many character classes are open, and whether one has just
        // been opened, where a `]` is an ordinary character.
        let mut classes = 0usize;
        let mut class_opened = false;
        for (at, c) in body.char_indices() {
            if escaped {
                escaped = false;
                continue;
            }
            match c {
                '\\' => escaped = true,
                '[' => {
                    classes += 1;
                    class_opened = true;
                    continue;
                }
                '^' if class_opened => continue,
                ']' if classes > 0 && !class_opened => classes -= 1,
                '/' if classes == 0 && at > 0 => {
                    let after = &body[at + 1..];
                    let closing = after.trim_start();
                    if closing.starts_with(']') {
                        let close = body_at + at + 1 + (after.len() - closing.len());
                        return Some((body[..at].to_string(), close));
                    }
                }
                _ => {}
            }
            class_opened = false;
        }
        None
    }

    /// The word between a filter's brackets, when it is written bare and is
    /// more than one identifier, as in `.code[c++]`, `.code[objective-c]` or
    /// `.h[Getting Started]`.
    ///
    /// An index (`[0]`, `[-1]`, `[1:]`), a quoted string or a single
    /// identifier is left to the ordinary tokens. Lexed one character at a
    /// time, `c++` was `c` and two `+` operators, `c#` an unexpected `#`,
    /// and `-d` lost its `-`.
    ///
    /// The word is whatever stands between the brackets. One holding `,`,
    /// `|`, a quote or any kind of bracket used to be left to the ordinary
    /// tokens as well, which no filter is made of, so `.h[Tips, Tricks]`
    /// and `.h[What's New]` were parse errors.
    fn bare_filter_word(&self, open: usize) -> Option<(String, usize)> {
        let close = open + closing_bracket(&self.input[open..])?;
        let word = self.input[open..close].trim();
        let is_index = {
            let (start, end) = word.split_once(':').unwrap_or((word, ""));
            let integer = |s: &str| {
                let s = s.trim();
                let digits = s.strip_prefix('-').unwrap_or(s);
                s.is_empty() || (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
            };
            integer(start) && integer(end)
        };
        let single_identifier = word.chars().all(|c| c.is_alphanumeric() || c == '_');
        // A string has its own token, with its own escapes.
        let quoted = word.starts_with(['"', '\'']);
        if word.is_empty() || is_index || single_identifier || quoted {
            return None;
        }
        Some((word.to_string(), close))
    }

    /// Consume input up to byte offset `end`.
    fn skip_to(&mut self, end: usize) {
        while self.chars.peek().is_some_and(|&(pos, _)| pos < end) {
            self.advance();
        }
    }

    fn peek(&mut self) -> Option<char> {
        self.chars.peek().map(|(_, c)| *c)
    }

    fn advance(&mut self) -> Option<(usize, char)> {
        let result = self.chars.next();
        if let Some((pos, c)) = result {
            // A byte offset, like every span: past the whole character, not
            // one byte into it.
            self.pos = pos + c.len_utf8();
        }
        result
    }

    fn skip_whitespace(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_whitespace() {
                self.advance();
            } else {
                break;
            }
        }
    }

    fn read_string(&mut self, quote: char, start: usize) -> Result<Token, QueryError> {
        let mut value = String::new();

        loop {
            match self.advance() {
                Some((_, c)) if c == quote => {
                    return Ok(Token::new(
                        TokenKind::String(value),
                        Span::new(start, self.pos),
                    ));
                }
                Some((_, '\\')) => {
                    // Escape sequences
                    match self.advance() {
                        Some((_, 'n')) => value.push('\n'),
                        Some((_, 'r')) => value.push('\r'),
                        Some((_, 't')) => value.push('\t'),
                        Some((_, '\\')) => value.push('\\'),
                        Some((_, c)) if c == quote => value.push(c),
                        Some((pos, c)) => {
                            return Err(QueryError::new(
                                QueryErrorKind::InvalidEscape(c),
                                Span::new(pos, pos + 1),
                                self.input.to_string(),
                            ));
                        }
                        None => {
                            return Err(QueryError::new(
                                QueryErrorKind::UnterminatedString,
                                Span::new(start, self.pos),
                                self.input.to_string(),
                            ));
                        }
                    }
                }
                Some((_, c)) => value.push(c),
                None => {
                    return Err(QueryError::new(
                        QueryErrorKind::UnterminatedString,
                        Span::new(start, self.pos),
                        self.input.to_string(),
                    ));
                }
            }
        }
    }

    fn read_number(&mut self, start: usize, first_char: char) -> Result<Token, QueryError> {
        let mut num_str = String::new();
        num_str.push(first_char);

        while let Some(c) = self.peek() {
            if c.is_ascii_digit() || c == '.' || c == 'e' || c == 'E' || c == '-' || c == '+' {
                // Handle signs only after e/E
                if (c == '-' || c == '+') && !num_str.ends_with('e') && !num_str.ends_with('E') {
                    break;
                }
                num_str.push(c);
                self.advance();
            } else {
                break;
            }
        }

        // Reject malformed numbers (e.g. `1.2.3`, `1e`) rather than silently
        // coercing them to 0.0.
        match num_str.parse::<f64>() {
            Ok(value) => Ok(Token::new(
                TokenKind::Number(value),
                Span::new(start, self.pos),
            )),
            Err(_) => Err(QueryError::new(
                QueryErrorKind::InvalidNumber(num_str),
                Span::new(start, self.pos),
                self.input.to_string(),
            )),
        }
    }

    fn read_identifier(&mut self, start: usize, first_char: char) -> Token {
        let mut ident = String::new();
        ident.push(first_char);

        while let Some(c) = self.peek() {
            if c.is_alphanumeric() || c == '_' {
                ident.push(c);
                self.advance();
            } else {
                break;
            }
        }

        let kind = match ident.as_str() {
            "and" => TokenKind::And,
            "or" => TokenKind::Or,
            "not" => TokenKind::Not,
            "if" => TokenKind::If,
            "then" => TokenKind::Then,
            "elif" => TokenKind::Elif,
            "else" => TokenKind::Else,
            "end" => TokenKind::End,
            "true" => TokenKind::True,
            "false" => TokenKind::False,
            "null" => TokenKind::Null,
            _ => TokenKind::Ident(ident),
        };

        Token::new(kind, Span::new(start, self.pos))
    }

    fn next_token(&mut self, prev_token: Option<&Token>) -> Result<Token, QueryError> {
        if let Some(token) = self.pending.take() {
            return Ok(token);
        }
        let prev = prev_token.map(|t| &t.kind);
        self.skip_whitespace();

        let Some((start, c)) = self.advance() else {
            return Ok(Token::new(
                TokenKind::Eof,
                Span::new(self.input.len(), self.input.len()),
            ));
        };

        let token = match c {
            '.' => Token::new(TokenKind::Dot, Span::new(start, self.pos)),
            '|' => Token::new(TokenKind::Pipe, Span::new(start, self.pos)),
            ',' => Token::new(TokenKind::Comma, Span::new(start, self.pos)),
            ':' => Token::new(TokenKind::Colon, Span::new(start, self.pos)),
            '[' => {
                if let Some((kind, close)) = self.filter_token(self.pos, prev_token) {
                    let word_start = self.pos;
                    self.skip_to(close);
                    self.pending = Some(Token::new(kind, Span::new(word_start, close)));
                }
                Token::new(TokenKind::LBracket, Span::new(start, start + 1))
            }
            ']' => Token::new(TokenKind::RBracket, Span::new(start, self.pos)),
            '(' => Token::new(TokenKind::LParen, Span::new(start, self.pos)),
            ')' => Token::new(TokenKind::RParen, Span::new(start, self.pos)),
            '{' => Token::new(TokenKind::LBrace, Span::new(start, self.pos)),
            '}' => Token::new(TokenKind::RBrace, Span::new(start, self.pos)),
            '?' => Token::new(TokenKind::Question, Span::new(start, self.pos)),
            '+' => Token::new(TokenKind::Plus, Span::new(start, self.pos)),
            '*' => Token::new(TokenKind::Star, Span::new(start, self.pos)),
            '%' => Token::new(TokenKind::Percent, Span::new(start, self.pos)),

            '-' => {
                // A leading `-` is a negative numeric literal only in prefix
                // position — at the start of input or right after an operator,
                // an opening delimiter, `,`/`:`/`|`, or a keyword. In infix
                // position (after a value, identifier, `)`, `]`, or number) it
                // is the subtraction operator, so `5-3` lexes as `5 - 3`.
                if prev_allows_prefix_minus(prev)
                    && let Some(c) = self.peek()
                    && c.is_ascii_digit()
                {
                    return self.read_number(start, '-');
                }
                Token::new(TokenKind::Minus, Span::new(start, self.pos))
            }

            '>' => {
                if self.peek() == Some('>') {
                    self.advance();
                    Token::new(TokenKind::GtGt, Span::new(start, self.pos))
                } else if self.peek() == Some('=') {
                    self.advance();
                    Token::new(TokenKind::Ge, Span::new(start, self.pos))
                } else {
                    Token::new(TokenKind::Gt, Span::new(start, self.pos))
                }
            }

            '<' => {
                if self.peek() == Some('=') {
                    self.advance();
                    Token::new(TokenKind::Le, Span::new(start, self.pos))
                } else {
                    Token::new(TokenKind::Lt, Span::new(start, self.pos))
                }
            }

            '=' => {
                if self.peek() == Some('=') {
                    self.advance();
                    Token::new(TokenKind::Eq, Span::new(start, self.pos))
                } else {
                    return Err(QueryError::new(
                        QueryErrorKind::UnexpectedChar('='),
                        Span::new(start, self.pos),
                        self.input.to_string(),
                    )
                    .with_help("Use '==' for equality comparison"));
                }
            }

            '!' => {
                if self.peek() == Some('=') {
                    self.advance();
                    Token::new(TokenKind::Ne, Span::new(start, self.pos))
                } else {
                    return Err(QueryError::new(
                        QueryErrorKind::UnexpectedChar('!'),
                        Span::new(start, self.pos),
                        self.input.to_string(),
                    )
                    .with_help("Use 'not' for negation or '!=' for inequality"));
                }
            }

            '/' => {
                if self.peek() == Some('/') {
                    self.advance();
                    Token::new(TokenKind::SlashSlash, Span::new(start, self.pos))
                } else {
                    // Could be division or start of regex
                    // For now, treat as division; parser will handle regex context
                    Token::new(TokenKind::Slash, Span::new(start, self.pos))
                }
            }

            '"' => self.read_string('"', start)?,
            '\'' => self.read_string('\'', start)?,

            c if c.is_ascii_digit() => return self.read_number(start, c),

            c if c.is_alphabetic() || c == '_' => self.read_identifier(start, c),

            c => {
                return Err(QueryError::new(
                    QueryErrorKind::UnexpectedChar(c),
                    Span::new(start, self.pos),
                    self.input.to_string(),
                ));
            }
        };

        Ok(token)
    }
}

/// Where in `rest`, the text after a `[`, the `]` that closes it is. Brackets
/// opened on the way are closed first, so a filter can hold them:
/// `.h[Array[T]]` filters on `Array[T]`.
fn closing_bracket(rest: &str) -> Option<usize> {
    let mut open = 0usize;
    for (at, c) in rest.char_indices() {
        match c {
            '[' => open += 1,
            ']' if open == 0 => return Some(at),
            ']' => open -= 1,
            _ => {}
        }
    }
    None
}

/// Whether a `-` following the token `prev` should be lexed as the sign of a
/// negative numeric literal (prefix position) rather than the subtraction
/// operator (infix position).
///
/// Prefix position is: start of input, or directly after an operator, an
/// opening delimiter, `,`/`:`/`|`, or a keyword. After a value-producing token
/// (number, string, identifier, `)`, `]`) a `-` is subtraction.
fn prev_allows_prefix_minus(prev: Option<&TokenKind>) -> bool {
    match prev {
        // Start of input.
        None => true,
        Some(kind) => matches!(
            kind,
            // Open delimiters
            TokenKind::LBracket
                | TokenKind::LParen
                | TokenKind::LBrace
                // Separators / pipe
                | TokenKind::Comma
                | TokenKind::Colon
                | TokenKind::Pipe
                // Comparison / arithmetic operators
                | TokenKind::Eq
                | TokenKind::Ne
                | TokenKind::Lt
                | TokenKind::Le
                | TokenKind::Gt
                | TokenKind::GtGt
                | TokenKind::Ge
                | TokenKind::Plus
                | TokenKind::Minus
                | TokenKind::Star
                | TokenKind::Slash
                | TokenKind::SlashSlash
                | TokenKind::Percent
                // Keywords that introduce an expression
                | TokenKind::And
                | TokenKind::Or
                | TokenKind::Not
                | TokenKind::If
                | TokenKind::Then
                | TokenKind::Elif
                | TokenKind::Else
        ),
    }
}

/// Tokenize a query string.
pub fn tokenize(input: &str) -> Result<Vec<Token>, QueryError> {
    let mut lexer = Lexer::new(input);
    let mut tokens = Vec::new();

    loop {
        let token = lexer.next_token(tokens.last())?;
        let is_eof = matches!(token.kind, TokenKind::Eof);
        tokens.push(token);
        if is_eof {
            break;
        }
    }

    Ok(tokens)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokenize_kinds(input: &str) -> Vec<TokenKind> {
        tokenize(input)
            .unwrap()
            .into_iter()
            .map(|t| t.kind)
            .collect()
    }

    #[test]
    fn test_simple_tokens() {
        assert_eq!(
            tokenize_kinds(".h2"),
            vec![
                TokenKind::Dot,
                TokenKind::Ident("h2".into()),
                TokenKind::Eof
            ]
        );
    }

    #[test]
    fn test_pipe() {
        assert_eq!(
            tokenize_kinds(".h2 | text"),
            vec![
                TokenKind::Dot,
                TokenKind::Ident("h2".into()),
                TokenKind::Pipe,
                TokenKind::Ident("text".into()),
                TokenKind::Eof
            ]
        );
    }

    #[test]
    fn test_filter_syntax() {
        assert_eq!(
            tokenize_kinds(".h[Features]"),
            vec![
                TokenKind::Dot,
                TokenKind::Ident("h".into()),
                TokenKind::LBracket,
                TokenKind::Ident("Features".into()),
                TokenKind::RBracket,
                TokenKind::Eof
            ]
        );
    }

    #[test]
    fn test_string_filter() {
        assert_eq!(
            tokenize_kinds(r#".h["Getting Started"]"#),
            vec![
                TokenKind::Dot,
                TokenKind::Ident("h".into()),
                TokenKind::LBracket,
                TokenKind::String("Getting Started".into()),
                TokenKind::RBracket,
                TokenKind::Eof
            ]
        );
    }

    #[test]
    fn test_numbers() {
        assert_eq!(
            tokenize_kinds(".h2[0]"),
            vec![
                TokenKind::Dot,
                TokenKind::Ident("h2".into()),
                TokenKind::LBracket,
                TokenKind::Number(0.0),
                TokenKind::RBracket,
                TokenKind::Eof
            ]
        );
    }

    #[test]
    fn test_negative_numbers() {
        assert_eq!(
            tokenize_kinds(".h2[-1]"),
            vec![
                TokenKind::Dot,
                TokenKind::Ident("h2".into()),
                TokenKind::LBracket,
                TokenKind::Number(-1.0),
                TokenKind::RBracket,
                TokenKind::Eof
            ]
        );
    }

    #[test]
    fn test_hierarchy() {
        assert_eq!(
            tokenize_kinds(".h1 > .h2"),
            vec![
                TokenKind::Dot,
                TokenKind::Ident("h1".into()),
                TokenKind::Gt,
                TokenKind::Dot,
                TokenKind::Ident("h2".into()),
                TokenKind::Eof
            ]
        );
    }

    #[test]
    fn test_descendant() {
        assert_eq!(
            tokenize_kinds(".h1 >> .code"),
            vec![
                TokenKind::Dot,
                TokenKind::Ident("h1".into()),
                TokenKind::GtGt,
                TokenKind::Dot,
                TokenKind::Ident("code".into()),
                TokenKind::Eof
            ]
        );
    }

    #[test]
    fn test_comparison() {
        assert_eq!(
            tokenize_kinds(".level == 2"),
            vec![
                TokenKind::Dot,
                TokenKind::Ident("level".into()),
                TokenKind::Eq,
                TokenKind::Number(2.0),
                TokenKind::Eof
            ]
        );
    }

    #[test]
    fn test_subtraction_not_negative_literal() {
        // `5-3` must lex as 5, minus, 3 — not 5 then -3.
        assert_eq!(
            tokenize_kinds("5-3"),
            vec![
                TokenKind::Number(5.0),
                TokenKind::Minus,
                TokenKind::Number(3.0),
                TokenKind::Eof
            ]
        );
    }

    #[test]
    fn test_negative_literal_in_prefix_position() {
        // After `(` and after `,` a `-N` is a negative literal.
        assert_eq!(
            tokenize_kinds("(-3)"),
            vec![
                TokenKind::LParen,
                TokenKind::Number(-3.0),
                TokenKind::RParen,
                TokenKind::Eof
            ]
        );
        assert_eq!(
            tokenize_kinds("1, -2"),
            vec![
                TokenKind::Number(1.0),
                TokenKind::Comma,
                TokenKind::Number(-2.0),
                TokenKind::Eof
            ]
        );
    }

    #[test]
    fn test_subtraction_after_paren_and_ident() {
        assert_eq!(
            tokenize_kinds("(1)-2"),
            vec![
                TokenKind::LParen,
                TokenKind::Number(1.0),
                TokenKind::RParen,
                TokenKind::Minus,
                TokenKind::Number(2.0),
                TokenKind::Eof
            ]
        );
        assert_eq!(
            tokenize_kinds("a-1"),
            vec![
                TokenKind::Ident("a".into()),
                TokenKind::Minus,
                TokenKind::Number(1.0),
                TokenKind::Eof
            ]
        );
    }

    /// A filter's bare text is one word, whatever it holds; an index, a
    /// string, a single identifier and an array literal lex as before.
    #[test]
    fn test_bare_filter_word() {
        let word = |q: &str| tokenize_kinds(q)[3].clone();
        assert_eq!(word(".code[c++]"), TokenKind::Ident("c++".into()));
        assert_eq!(word(".code[c#]"), TokenKind::Ident("c#".into()));
        assert_eq!(word(".h[ a b ]"), TokenKind::Ident("a b".into()));
        assert_eq!(word(".h[-d]"), TokenKind::Ident("-d".into()));
        assert_eq!(word(".h[-1]"), TokenKind::Number(-1.0));
        assert_eq!(word(".h[1:]"), TokenKind::Number(1.0));
        assert_eq!(word(".h[end]"), TokenKind::End);
        assert_eq!(word(r#".h["a b"]"#), TokenKind::String("a b".into()));
        assert_eq!(tokenize_kinds("[a-b]")[1], TokenKind::Ident("a".into()));
        // Only a `[` right against the selector opens a filter.
        assert_eq!(tokenize_kinds(".h [c++]")[4], TokenKind::Plus);
    }

    /// Punctuation that also means something to a query is text in a bare
    /// filter. Each of these was handed to the ordinary tokens and failed
    /// to parse.
    #[test]
    fn test_bare_filter_word_holds_any_punctuation() {
        let word = |q: &str| tokenize_kinds(q)[3].clone();
        for text in [
            "Tips, Tricks",
            "FAQ (new)",
            "What's New",
            "a|b",
            r#"Say "hi""#,
            "{braces}",
            "Array[T]",
            "a[0][1]",
        ] {
            assert_eq!(
                word(&format!(".h[{text}]")),
                TokenKind::Ident(text.into()),
                "{text}"
            );
        }
        // The filter ends at its own bracket, and the query goes on.
        assert_eq!(
            tokenize_kinds(".h[Array[T]] | text")[4..],
            [
                TokenKind::RBracket,
                TokenKind::Pipe,
                TokenKind::Ident("text".into()),
                TokenKind::Eof
            ]
        );
        // A quoted filter is still a string, whatever it holds.
        assert_eq!(word(r#".h["a]b"]"#), TokenKind::String("a]b".into()));
        assert_eq!(word(".h['a, b']"), TokenKind::String("a, b".into()));
        // And an array after a selector's own brackets is still an array.
        assert_eq!(
            tokenize_kinds(".h[a] | [1, 2]")[6..9],
            [
                TokenKind::LBracket,
                TokenKind::Number(1.0),
                TokenKind::Comma
            ]
        );
    }

    /// A regex filter is one token, and ends at the `/` its `]` follows.
    /// Scanning to the first `]` cut `[0-9]` in two.
    #[test]
    fn test_regex_filter() {
        let word = |q: &str| tokenize_kinds(q)[3].clone();
        let regex = |pattern: &str| TokenKind::Regex(pattern.into());
        assert_eq!(word(r".h[/Chapter \d+/]"), regex(r"Chapter \d+"));
        assert_eq!(word(".code[/^(js|ts)$/]"), regex("^(js|ts)$"));
        assert_eq!(word(".h[/[0-9]+/]"), regex("[0-9]+"));
        assert_eq!(word(".h[/[]x]/]"), regex("[]x]"));
        assert_eq!(word(".h[/[^]x]/]"), regex("[^]x]"));
        assert_eq!(word(".h[/[[:digit:]]]+/]"), regex("[[:digit:]]]+"));
        assert_eq!(word(r".h[/a\/]b/]"), regex(r"a\/]b"));
        assert_eq!(word(r".h[/\[x/]"), regex(r"\[x"));
        assert_eq!(word(".h[/a/b/]"), regex("a/b"));
        assert_eq!(word(".h[ /a b/ ]"), regex("a b"));
        assert_eq!(
            tokenize_kinds(".h[/[0-9]/] | text")[4..],
            [
                TokenKind::RBracket,
                TokenKind::Pipe,
                TokenKind::Ident("text".into()),
                TokenKind::Eof
            ]
        );
        // Text that only starts with a slash, or is nothing but slashes,
        // is a bare word still.
        assert_eq!(word(".h[/usr/bin]"), TokenKind::Ident("/usr/bin".into()));
        assert_eq!(word(".h[//]"), TokenKind::Ident("//".into()));
        // Away from a selector a slash is division.
        assert_eq!(tokenize_kinds("[1 / 2]")[2], TokenKind::Slash);
    }

    #[test]
    fn test_malformed_number_is_error() {
        assert!(tokenize("1.2.3").is_err());
        assert!(tokenize("1e").is_err());
    }

    #[test]
    fn test_keywords() {
        assert_eq!(
            tokenize_kinds("select(contains(\"API\") and not empty)"),
            vec![
                TokenKind::Ident("select".into()),
                TokenKind::LParen,
                TokenKind::Ident("contains".into()),
                TokenKind::LParen,
                TokenKind::String("API".into()),
                TokenKind::RParen,
                TokenKind::And,
                TokenKind::Not,
                TokenKind::Ident("empty".into()),
                TokenKind::RParen,
                TokenKind::Eof
            ]
        );
    }
}
