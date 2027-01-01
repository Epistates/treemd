//! Source positions for the code inspector. Screen columns include the
//! highlighter's four-space tabs, but the clipboard gets the original bytes.
use super::*;
use crate::tui::ui::util::terminal_width;
use ratatui::layout::Position;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Debug, Clone, Copy, Default)]
struct Point {
    line: usize,
    byte: usize,
    end: usize,
    x: usize,
    right: usize,
}

fn point(code: &[String], line: usize, column: usize) -> Point {
    let s = code[line].trim_end_matches(['\r', '\n']);
    let mut x = 0;
    for (byte, g) in s.grapheme_indices(true) {
        let right = x + if g == "\t" { 4 } else { terminal_width(g) };
        if column < right {
            return Point {
                line,
                byte,
                end: byte + g.len(),
                x,
                right,
            };
        }
        x = right;
    }
    Point {
        line,
        byte: s.len(),
        end: s.len(),
        x,
        right: x,
    }
}

#[derive(Debug)]
struct Press {
    at: Position,
    anchor: Point,
    gutter: bool,
    moved: bool,
    repeat: bool,
}

#[derive(Debug, Default)]
pub(crate) struct CodeSelection {
    press: Option<Press>,
    span: Option<(Point, Point)>,
    top: Option<usize>,
    column: usize,
}

impl Inspector {
    pub(crate) fn code_top(
        &self,
        selected: usize,
        count: usize,
        total: usize,
        default: usize,
    ) -> usize {
        self.pick
            .top
            .filter(|&n| selected >= n && selected < n + count)
            .unwrap_or(default)
            .min(total.saturating_sub(count))
    }

    fn ends(&self) -> Option<(Point, Point)> {
        self.pick.span.map(|(a, b)| {
            if (a.line, a.byte) <= (b.line, b.byte) {
                (a, b)
            } else {
                (b, a)
            }
        })
    }

    pub(crate) fn code_columns(&self, line: usize) -> Range<usize> {
        let Some((a, b)) = self.ends() else {
            return 0..usize::MAX;
        };
        let left = if line == a.line { a.x } else { 0 };
        let right = if line == b.line { b.right } else { usize::MAX };
        left..right
    }

    pub(super) fn code_selection(&self, line: usize) -> Option<String> {
        let Some((a, b)) = self.ends() else {
            return self.code.get(self.range(line)).map(|lines| lines.concat());
        };
        let mut text = String::new();
        for i in a.line..=b.line {
            let s = self.code.get(i)?;
            let start = if i == a.line { a.byte } else { 0 };
            let end = if i == b.line { b.end } else { s.len() };
            text.push_str(s.get(start..end)?);
        }
        (!text.is_empty()).then_some(text)
    }

    pub(super) fn code_move(&mut self) {
        if self.pick.span.is_some() {
            self.mark = None;
        }
        self.pick = CodeSelection::default();
    }
}

impl App {
    pub(super) fn code_press(&mut self, index: usize, area: Rect, at: Position, eager: bool) {
        let p = &mut self.command_palette;
        let Some(&line) = p.filtered.get(index) else {
            return;
        };
        let v = &mut self.tools.inspector;
        let gutter = at.x < area.x + 7;
        let column = usize::from(at.x.saturating_sub(area.x + 7)) + usize::from(v.offset);
        let anchor = point(&v.code, line, column);
        // The first click on text places the keyboard anchor. Do not
        // overwrite the clipboard just because this row was preselected.
        let repeat = eager
            || (v.mark.is_none()
                && p.selected == index
                && v.pick.top.is_some()
                && v.pick.column == anchor.x
                && v.pick.span.is_none());
        v.code_move();
        v.mark = None;
        v.pick.press = Some(Press {
            at,
            anchor,
            gutter,
            moved: false,
            repeat,
        });
        v.pick.column = anchor.x;
        v.pick.top = Some(index - usize::from(at.y - area.y));
        p.selected = index;
        self.tools.message = None;
    }

    pub(super) fn code_drag(&mut self, at: Position) -> bool {
        if self.tools.inspector.pick.press.is_none() {
            return false;
        }
        let Some(area) = self.targets.area(Target::CodeBody) else {
            return false;
        };
        let v = &mut self.tools.inspector;
        let Some(press) = v.pick.press.as_mut() else {
            return false;
        };
        if !press.moved && press.at == at {
            return true;
        }
        let p = &mut self.command_palette;
        let height = usize::from(area.height);
        let top = v.pick.top.get_or_insert(0);
        if at.y < area.y {
            *top = top.saturating_sub(1);
        }
        if at.y >= area.bottom() {
            *top = (*top + 1).min(p.filtered.len().saturating_sub(height));
        }
        let row = usize::from(at.y.saturating_sub(area.y)).min(height - 1);
        p.selected = (*top + row).min(p.filtered.len() - 1);
        let line = p.filtered[p.selected];
        press.moved = true;
        v.mark = Some(press.anchor.line);
        if !press.gutter {
            let column = usize::from(at.x.saturating_sub(area.x + 7)) + usize::from(v.offset);
            let cursor = point(&v.code, line, column);
            v.pick.column = cursor.x;
            v.pick.span = Some((press.anchor, cursor));
        }
        true
    }

    pub(super) fn code_release(&mut self) -> Option<bool> {
        let press = self.tools.inspector.pick.press.take()?;
        Some(press.moved || press.repeat)
    }

    pub(super) fn code_shift(&mut self, key: KeyCode) -> bool {
        use KeyCode::*;
        if !matches!(key, Up | Down | Left | Right | Home | End) {
            return false;
        }
        let p = &mut self.command_palette;
        let Some(&line) = p.filtered.get(p.selected) else {
            return true;
        };
        let v = &mut self.tools.inspector;
        self.tools.message = None;
        v.pick.press = None;
        let vertical = matches!(key, Up | Down);
        if vertical {
            v.mark.get_or_insert(line);
            p.selected = if key == Up {
                p.selected.saturating_sub(1)
            } else {
                (p.selected + 1).min(p.filtered.len() - 1)
            };
            if v.pick.span.is_none() {
                return true;
            }
        }
        let x = v.pick.column.max(usize::from(v.offset));
        let start = point(&v.code, line, x);
        let (anchor, cursor) = v.pick.span.unwrap_or((start, start));
        let col = match key {
            Home => 0,
            End => usize::MAX,
            Left => cursor.x.saturating_sub(1),
            Right if v.pick.span.is_some() => cursor.right,
            _ => cursor.x,
        };
        let next = point(&v.code, p.filtered[p.selected], col);
        let anchor = if key == Left && v.pick.span.is_none() {
            next
        } else {
            anchor
        };
        v.mark = Some(anchor.line);
        v.pick.column = next.x;
        v.pick.span = Some((anchor, next));
        if let Some(area) = self.targets.area(Target::CodeBody) {
            let width = usize::from(area.width.saturating_sub(7).max(1));
            v.offset = usize::from(v.offset)
                .clamp(next.right.saturating_sub(width).min(next.x), next.x)
                .min(u16::MAX as usize) as u16;
        }
        true
    }
}
