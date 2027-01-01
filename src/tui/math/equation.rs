//! A formula is a set of positioned text runs, all measured in terminal cells.
//! Align siblings on their mathematical axis, even inside another fraction.
use latex_to_unicode::{
    ast::{MathNode as Node, MatrixKind},
    renderer::{RenderMode, Renderer},
};
use ratatui::{buffer::Buffer, layout::Rect, style::Style, widgets::Widget};
use unicode_width::UnicodeWidthStr;

struct Run {
    x: usize,
    y: usize,
    text: String,
}

pub(super) struct Equation {
    width: usize,
    height: usize,
    axis: usize,
    runs: Vec<Run>,
}

impl Equation {
    fn empty(axis: usize) -> Self {
        Self {
            width: 0,
            height: axis + 1,
            axis,
            runs: Vec::new(),
        }
    }

    fn text(text: String) -> Self {
        Self {
            width: text.width(),
            runs: vec![Run { x: 0, y: 0, text }],
            ..Self::empty(0)
        }
    }

    fn place(&mut self, mut child: Self, x: usize, y: usize) {
        self.width = self.width.max(x + child.width);
        self.height = self.height.max(y + child.height);
        for run in &mut child.runs {
            run.x += x;
            run.y += y;
        }
        self.runs.append(&mut child.runs);
    }

    fn row(parts: Vec<Self>) -> Self {
        let axis = parts.iter().map(|p| p.axis).max().unwrap_or(0);
        let mut out = Self::empty(axis);
        for part in parts {
            let y = axis - part.axis;
            out.place(part, out.width, y);
        }
        out
    }

    fn stack(top: Self, middle: Self, bottom: Self) -> Self {
        let width = top.width.max(middle.width).max(bottom.width);
        let mut out = Self::empty(top.height + middle.axis);
        let mut y = 0;
        for part in [top, middle, bottom] {
            let x = (width - part.width) / 2;
            let h = part.height;
            out.place(part, x, y);
            y += h;
        }
        out
    }

    fn bracket(side: &str, height: usize, axis: usize) -> Self {
        let pieces = match side {
            "(" => ["⎛", "⎜", "⎝"],
            ")" => ["⎞", "⎟", "⎠"],
            "[" => ["⎡", "⎢", "⎣"],
            "]" => ["⎤", "⎥", "⎦"],
            "{" => ["⎧", "⎪", "⎩"],
            "}" => ["⎫", "⎪", "⎭"],
            "." | "" => return Self::empty(axis),
            _ => [side; 3],
        };
        if height == 1 {
            return Self::text(side.into());
        }
        let mut out = Self::empty(axis);
        for y in 0..height {
            let glyph = match y {
                0 => pieces[0],
                i if i + 1 == height => pieces[2],
                i if i == axis && side == "{" => "⎨",
                i if i == axis && side == "}" => "⎬",
                _ => pieces[1],
            };
            out.place(Self::text(glyph.into()), 0, y);
        }
        out
    }

    fn enclose(self, left: &str, right: &str) -> Self {
        let l = Self::bracket(left, self.height, self.axis);
        let r = Self::bracket(right, self.height, self.axis);
        Self::row(vec![l, self, r])
    }

    fn matrix(kind: MatrixKind, rows: &[Vec<Vec<Node>>]) -> Self {
        let (left, right) = match kind {
            MatrixKind::Plain | MatrixKind::Aligned => ("", ""),
            MatrixKind::Paren => ("(", ")"),
            MatrixKind::Bracket => ("[", "]"),
            MatrixKind::Brace => ("{", "}"),
            MatrixKind::Vbar => ("│", "│"),
            MatrixKind::VVbar => ("║", "║"),
            MatrixKind::Cases => ("{", ""),
        };
        let mut widths = vec![0; rows.iter().map(Vec::len).max().unwrap_or_default()];
        let grid: Vec<Vec<_>> = rows
            .iter()
            .map(|row| {
                row.iter()
                    .enumerate()
                    .map(|(i, cell)| {
                        let cell = Self::layout(cell);
                        widths[i] = widths[i].max(cell.width);
                        cell
                    })
                    .collect()
            })
            .collect();
        let mut out = Self::empty(0);
        let mut y = 0;
        for row in grid {
            let axis = row.iter().map(|p| p.axis).max().unwrap_or(0);
            let mut x = usize::from(!left.is_empty());
            for (column, (cell, &width)) in row.into_iter().zip(&widths).enumerate() {
                let top = y + axis - cell.axis;
                // In aligned equations each & joins a right-aligned left
                // side to a left-aligned relation and right side.
                let lhs = matches!(kind, MatrixKind::Aligned) && column.is_multiple_of(2);
                let padding = if lhs { width - cell.width } else { 0 };
                out.place(cell, x + padding, top);
                x += width + if lhs { 1 } else { 2 };
            }
            y = out.height.max(y + 1);
        }
        out.width += usize::from(!right.is_empty());
        out.axis = out.height / 2;
        out.enclose(left, right)
    }

    fn node(node: &Node) -> Self {
        match node {
            Node::Group(nodes) => Self::layout(nodes),
            Node::Delimited { left, body, right } => Self::layout(body).enclose(left, right),
            Node::Frac { num, den } => {
                let (num, den) = (Self::node(num), Self::node(den));
                let bar = "─".repeat(num.width.max(den.width) + 2);
                Self::stack(num, Self::text(bar), den)
            }
            Node::Binom { n, k } => {
                Self::stack(Self::node(n), Self::empty(0), Self::node(k)).enclose("(", ")")
            }
            Node::Sqrt {
                index: None,
                radicand,
            } => {
                let body = Self::node(radicand);
                let mut out = Self::empty(body.axis + 1);
                out.place(Self::text("─".repeat(body.width)), 1, 0);
                for y in 1..body.height {
                    out.place(Self::text("│".into()), 0, y);
                }
                out.place(Self::text("√".into()), 0, body.height);
                out.place(body, 1, 1);
                out
            }
            Node::SubSup {
                base: Some(base),
                sub,
                exp,
            } if matches!(base.as_ref(), Node::Symbol(s) if matches!(s.as_str(), "∑" | "∏" | "∫" | "⋃" | "⋂")) => {
                Self::stack(Self::node(exp), Self::node(base), Self::node(sub))
            }
            Node::Superscript {
                base: Some(base),
                exp,
            } => {
                let power = Node::Superscript {
                    base: None,
                    exp: exp.clone(),
                };
                let base = Self::node(base);
                let mut out = Self::empty(base.axis);
                out.place(Self::text(compact(&power)), base.width, 0);
                out.place(base, 0, 0);
                out
            }
            Node::Matrix { kind, rows } => Self::matrix(*kind, rows),
            Node::Space(_) => Self::text(" ".into()),
            _ => Self::text(compact(node)),
        }
    }

    pub(super) fn layout(nodes: &[Node]) -> Self {
        let mut parts = Vec::new();
        let mut space = false;
        for node in nodes {
            if matches!(node, Node::Space(_)) {
                space = !parts.is_empty();
                continue;
            }
            if space {
                parts.push(Self::text(" ".into()));
                space = false;
            }
            parts.push(Self::node(node));
        }
        Self::row(parts)
    }

    pub(super) fn height(&self) -> usize {
        if self.width == 0 || self.width > 512 || self.height > 64 {
            1
        } else {
            self.height
        }
    }

    // The reader caches rows for search, selection, wrapping and scrolling.
    // Paint once at natural size, then retain only the occupied row text.
    pub(super) fn rows(self, available: usize) -> Option<(Vec<String>, usize)> {
        if self.height() == 1 || self.width > available {
            return None;
        }
        let axis = self.axis;
        let area = Rect::new(0, 0, self.width as u16, self.height as u16);
        let mut buf = Buffer::empty(area);
        self.render(area, &mut buf);
        let mut rows = Vec::new();
        for y in area.rows() {
            let mut row = String::new();
            let mut x = 0;
            while x < area.width {
                let symbol = buf[(x, y.y)].symbol();
                row.push_str(symbol);
                x += symbol.width().max(1) as u16;
            }
            row.truncate(row.trim_end().len());
            rows.push(row);
        }
        Some((rows, axis))
    }
}

fn compact(node: &Node) -> String {
    Renderer::new(RenderMode::Inline)
        .render(std::slice::from_ref(node))
        .replace(r"\$", "$")
}

impl Widget for Equation {
    fn render(self, area: Rect, buf: &mut Buffer) {
        for run in self.runs {
            if run.x < area.width as usize && run.y < area.height as usize {
                buf.set_stringn(
                    area.x + run.x as u16,
                    area.y + run.y as u16,
                    run.text,
                    area.width as usize - run.x,
                    Style::default(),
                );
            }
        }
    }
}
