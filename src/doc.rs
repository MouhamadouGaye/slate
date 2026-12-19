//! Modèle de texte : un document = un Vec de lignes (aucune limite de taille côté Slate),
//! avec historique d'annulation par opérations, sélection, commentaires, indentation, etc.
use crate::diagnostics::{Diag, Fix};
use crate::highlight::HlCache;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

pub type Pos = (usize, usize); // (ligne, colonne en caractères)

pub const TAB: usize = 4;

pub struct Edit {
    pub start: Pos,
    pub removed: String,
    pub inserted: String,
    pub before: (Pos, Option<Pos>),
    pub group: u64,
    pub t: Instant,
}

pub struct Doc {
    pub path: PathBuf,
    pub lines: Vec<String>,
    pub crlf: bool,
    pub version: u64,
    pub saved_version: u64,
    pub cursor: Pos,
    pub anchor: Option<Pos>,
    pub want_vcol: Option<usize>,
    pub drag_anchor: Option<Pos>,
    pub scroll_line: f64,
    pub scroll_x: f32,
    pub reveal: bool,
    pub undo: Vec<Edit>,
    pub redo: Vec<Edit>,
    group_ctr: u64,
    open_group: Option<u64>,
    pub hl: HlCache,
    pub diags: Vec<Diag>,
    pub diag_version: u64,
    pub diag_busy: bool,
    pub diag_off: bool,
    pub last_edit: Instant,
    pub max_cols: usize,
    pub mtime: Option<SystemTime>,
}

// ---------- utilitaires sur les chaînes ----------
pub fn byte_at(s: &str, col: usize) -> usize {
    s.char_indices().nth(col).map(|(i, _)| i).unwrap_or(s.len())
}
pub fn nchars(s: &str) -> usize {
    s.chars().count()
}
pub fn vis_col(line: &str, col: usize) -> usize {
    let mut v = 0;
    for ch in line.chars().take(col) {
        v += if ch == '\t' { TAB - v % TAB } else { 1 };
    }
    v
}
pub fn col_from_vis(line: &str, vis: usize) -> usize {
    let mut v = 0;
    for (i, ch) in line.chars().enumerate() {
        let w = if ch == '\t' { TAB - v % TAB } else { 1 };
        if vis < v + w {
            return if vis - v < w.div_ceil(2) { i } else { i + 1 };
        }
        v += w;
    }
    nchars(line)
}
pub fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}
pub fn end_of(start: Pos, ins: &str) -> Pos {
    let nl = ins.matches('\n').count();
    if nl == 0 {
        (start.0, start.1 + nchars(ins))
    } else {
        (start.0 + nl, nchars(ins.rsplit('\n').next().unwrap_or("")))
    }
}

impl Doc {
    pub fn new(path: PathBuf, text: &str) -> Self {
        let crlf = text.contains("\r\n");
        let lines: Vec<String> = text
            .split('\n')
            .map(|l| l.strip_suffix('\r').unwrap_or(l).to_string())
            .collect();
        let max_cols = lines
            .iter()
            .map(|l| vis_col(l, nchars(l)))
            .max()
            .unwrap_or(0);
        let diag_off = text.len() > 8_000_000;
        Doc {
            path,
            lines,
            crlf,
            version: 0,
            saved_version: 0,
            cursor: (0, 0),
            anchor: None,
            want_vcol: None,
            drag_anchor: None,
            scroll_line: 0.0,
            scroll_x: 0.0,
            reveal: false,
            undo: vec![],
            redo: vec![],
            group_ctr: 0,
            open_group: None,
            hl: HlCache::default(),
            diags: vec![],
            diag_version: u64::MAX,
            diag_busy: false,
            diag_off,
            last_edit: Instant::now(),
            max_cols,
            mtime: None,
        }
    }

    pub fn text(&self) -> String {
        self.lines.join(if self.crlf { "\r\n" } else { "\n" })
    }
    pub fn dirty(&self) -> bool {
        self.version != self.saved_version
    }
    pub fn line_len(&self, l: usize) -> usize {
        nchars(&self.lines[l.min(self.lines.len() - 1)])
    }
    pub fn doc_end(&self) -> Pos {
        let l = self.lines.len() - 1;
        (l, self.line_len(l))
    }
    pub fn clamp(&self, p: Pos) -> Pos {
        let l = p.0.min(self.lines.len() - 1);
        (l, p.1.min(self.line_len(l)))
    }

    // ---------- primitives d'édition ----------
    pub fn text_range(&self, a: Pos, b: Pos) -> String {
        if a >= b {
            return String::new();
        }
        if a.0 == b.0 {
            let l = &self.lines[a.0];
            return l[byte_at(l, a.1)..byte_at(l, b.1)].to_string();
        }
        let mut out = String::new();
        let first = &self.lines[a.0];
        out.push_str(&first[byte_at(first, a.1)..]);
        for l in a.0 + 1..b.0 {
            out.push('\n');
            out.push_str(&self.lines[l]);
        }
        out.push('\n');
        let last = &self.lines[b.0];
        out.push_str(&last[..byte_at(last, b.1)]);
        out
    }

    fn raw_replace(&mut self, a: Pos, b: Pos, ins: &str) -> Pos {
        let head = self.lines[a.0][..byte_at(&self.lines[a.0], a.1)].to_string();
        let tail = self.lines[b.0][byte_at(&self.lines[b.0], b.1)..].to_string();
        let combined = format!("{head}{ins}{tail}");
        let new_lines: Vec<String> = combined.split('\n').map(String::from).collect();
        for l in &new_lines {
            let w = vis_col(l, nchars(l));
            if w > self.max_cols {
                self.max_cols = w;
            }
        }
        self.lines.splice(a.0..=b.0, new_lines);
        self.version += 1;
        self.last_edit = Instant::now();
        self.hl.invalidate_from(a.0);
        end_of(a, ins)
    }

    pub fn begin_group(&mut self) {
        self.group_ctr += 1;
        self.open_group = Some(self.group_ctr);
    }
    pub fn end_group(&mut self) {
        self.open_group = None;
    }

    /// Édition avec historique. Renvoie la fin du texte inséré.
    pub fn edit(&mut self, a: Pos, b: Pos, ins: &str) -> Pos {
        let (a, b) = (self.clamp(a), self.clamp(b));
        let removed = self.text_range(a, b);
        let before = (self.cursor, self.anchor);
        let end = self.raw_replace(a, b, ins);
        self.redo.clear();
        let now = Instant::now();
        let merge = self.open_group.is_none()
            && removed.is_empty()
            && !ins.contains('\n')
            && self.undo.last().map_or(false, |p| {
                p.removed.is_empty()
                    && !p.inserted.contains('\n')
                    && end_of(p.start, &p.inserted) == a
                    && now.duration_since(p.t) < Duration::from_millis(900)
                    && p.group == 0
            });
        if merge {
            let p = self.undo.last_mut().unwrap();
            p.inserted.push_str(ins);
            p.t = now;
        } else {
            let group = self.open_group.unwrap_or(0);
            self.undo.push(Edit {
                start: a,
                removed,
                inserted: ins.to_string(),
                before,
                group,
                t: now,
            });
            if self.undo.len() > 20_000 {
                self.undo.drain(0..5_000);
            }
        }
        end
    }

    pub fn undo(&mut self) {
        let Some(e) = self.undo.pop() else { return };
        let g = e.group;
        self.revert(e);
        while g != 0 && self.undo.last().map_or(false, |p| p.group == g) {
            let e = self.undo.pop().unwrap();
            self.revert(e);
        }
    }
    fn revert(&mut self, e: Edit) {
        let end = end_of(e.start, &e.inserted);
        self.raw_replace(e.start, end, &e.removed);
        self.cursor = self.clamp(e.before.0);
        self.anchor = e.before.1.map(|p| self.clamp(p));
        self.reveal = true;
        self.redo.push(e);
    }
    pub fn redo(&mut self) {
        let Some(e) = self.redo.pop() else { return };
        let g = e.group;
        self.reapply(e);
        while g != 0 && self.redo.last().map_or(false, |p| p.group == g) {
            let e = self.redo.pop().unwrap();
            self.reapply(e);
        }
    }
    fn reapply(&mut self, e: Edit) {
        let end = end_of(e.start, &e.removed);
        let new_end = self.raw_replace(e.start, end, &e.inserted);
        self.cursor = new_end;
        self.anchor = None;
        self.reveal = true;
        self.undo.push(e);
    }

    // ---------- sélection & curseur ----------
    pub fn sel_range(&self) -> Option<(Pos, Pos)> {
        self.anchor.filter(|a| *a != self.cursor).map(|a| {
            if a < self.cursor {
                (a, self.cursor)
            } else {
                (self.cursor, a)
            }
        })
    }
    pub fn selected_text(&self) -> Option<String> {
        self.sel_range().map(|(a, b)| self.text_range(a, b))
    }
    pub fn delete_selection(&mut self) -> bool {
        if let Some((a, b)) = self.sel_range() {
            self.edit(a, b, "");
            self.cursor = a;
            self.anchor = None;
            self.reveal = true;
            true
        } else {
            self.anchor = None;
            false
        }
    }
    pub fn set_cursor(&mut self, p: Pos, extend: bool) {
        let p = self.clamp(p);
        if extend {
            if self.anchor.is_none() {
                self.anchor = Some(self.cursor);
            }
        } else {
            self.anchor = None;
        }
        self.cursor = p;
        self.reveal = true;
    }
    pub fn select_all(&mut self) {
        self.anchor = Some((0, 0));
        self.cursor = self.doc_end();
    }
    pub fn select_line(&mut self) {
        let (a, b) = self.sel_range().unwrap_or((self.cursor, self.cursor));
        let last = if b.1 == 0 && b.0 > a.0 { b.0 - 1 } else { b.0 };
        self.anchor = Some((a.0, 0));
        self.cursor = if last + 1 < self.lines.len() {
            (last + 1, 0)
        } else {
            (last, self.line_len(last))
        };
        self.reveal = true;
    }
    pub fn word_range(&self, p: Pos) -> (Pos, Pos) {
        let chars: Vec<char> = self.lines[p.0].chars().collect();
        let mut s = p.1.min(chars.len());
        let mut e = s;
        let kind = |c: char| {
            if is_word(c) {
                1
            } else if c.is_whitespace() {
                2
            } else {
                3
            }
        };
        let k = chars
            .get(s)
            .or(if s > 0 { chars.get(s - 1) } else { None })
            .map(|c| kind(*c))
            .unwrap_or(2);
        while s > 0 && kind(chars[s - 1]) == k {
            s -= 1;
        }
        while e < chars.len() && kind(chars[e]) == k {
            e += 1;
        }
        ((p.0, s), (p.0, e))
    }
    pub fn word_left(&self, p: Pos) -> Pos {
        if p.1 == 0 {
            return if p.0 > 0 {
                (p.0 - 1, self.line_len(p.0 - 1))
            } else {
                p
            };
        }
        let chars: Vec<char> = self.lines[p.0].chars().collect();
        let mut i = p.1.min(chars.len());
        while i > 0 && chars[i - 1].is_whitespace() {
            i -= 1;
        }
        if i > 0 {
            let w = is_word(chars[i - 1]);
            while i > 0 && !chars[i - 1].is_whitespace() && is_word(chars[i - 1]) == w {
                i -= 1;
            }
        }
        (p.0, i)
    }
    pub fn word_right(&self, p: Pos) -> Pos {
        let chars: Vec<char> = self.lines[p.0].chars().collect();
        if p.1 >= chars.len() {
            return if p.0 + 1 < self.lines.len() {
                (p.0 + 1, 0)
            } else {
                p
            };
        }
        let mut i = p.1;
        let w = is_word(chars[i]);
        while i < chars.len() && !chars[i].is_whitespace() && is_word(chars[i]) == w {
            i += 1;
        }
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        (p.0, i)
    }
    pub fn move_vert(&mut self, d: isize, extend: bool) {
        let vc = self
            .want_vcol
            .unwrap_or_else(|| vis_col(&self.lines[self.cursor.0], self.cursor.1));
        let nl = self.cursor.0 as isize + d;
        let to = if nl < 0 {
            (0, 0)
        } else if nl as usize >= self.lines.len() {
            self.doc_end()
        } else {
            (nl as usize, col_from_vis(&self.lines[nl as usize], vc))
        };
        self.set_cursor(to, extend);
        self.want_vcol = Some(vc);
    }
    pub fn smart_home(&self) -> Pos {
        let (l, c) = self.cursor;
        let first = self.lines[l]
            .chars()
            .take_while(|ch| *ch == ' ' || *ch == '\t')
            .count();
        (l, if c == first { 0 } else { first })
    }

    pub fn match_bracket(&self) -> Option<(Pos, Pos)> {
        let (l, c) = self.cursor;
        let chars: Vec<char> = self.lines[l].chars().collect();
        let at = |i: usize| chars.get(i).copied();
        let (pos, ch) = if let Some(ch) = at(c).filter(|ch| "()[]{}".contains(*ch)) {
            ((l, c), ch)
        } else if c > 0 && at(c - 1).map_or(false, |ch| "()[]{}".contains(ch)) {
            ((l, c - 1), chars[c - 1])
        } else {
            return None;
        };
        let (open, close, fwd) = match ch {
            '(' => ('(', ')', true),
            '[' => ('[', ']', true),
            '{' => ('{', '}', true),
            ')' => ('(', ')', false),
            ']' => ('[', ']', false),
            _ => ('{', '}', false),
        };
        let mut depth = 0i32;
        let mut budget = 40_000usize;
        if fwd {
            let mut li = pos.0;
            let mut ci = pos.1;
            while li < self.lines.len() && budget > 0 {
                for (i, x) in self.lines[li].chars().enumerate().skip(ci) {
                    budget = budget.saturating_sub(1);
                    if x == open {
                        depth += 1
                    } else if x == close {
                        depth -= 1;
                        if depth == 0 {
                            return Some((pos, (li, i)));
                        }
                    }
                }
                li += 1;
                ci = 0;
            }
        } else {
            let mut li = pos.0 as isize;
            let mut upto = Some(pos.1 + 1);
            while li >= 0 && budget > 0 {
                let v: Vec<char> = self.lines[li as usize].chars().collect();
                let end = upto.take().unwrap_or(v.len()).min(v.len());
                for i in (0..end).rev() {
                    budget = budget.saturating_sub(1);
                    let x = v[i];
                    if x == close {
                        depth += 1
                    } else if x == open {
                        depth -= 1;
                        if depth == 0 {
                            return Some(((li as usize, i), pos));
                        }
                    }
                }
                li -= 1;
            }
        }
        None
    }

    // ---------- saisie ----------
    pub fn indent_unit(&self) -> String {
        let mut min_sp = usize::MAX;
        for l in self.lines.iter().take(600) {
            if l.starts_with('\t') {
                return "\t".into();
            }
            let n = l.chars().take_while(|c| *c == ' ').count();
            if n > 0 && n < l.len() {
                min_sp = min_sp.min(n);
            }
        }
        " ".repeat(if min_sp == 2 { 2 } else { 4 })
    }

    pub fn insert_text(&mut self, s: &str) {
        self.delete_selection();
        let end = self.edit(self.cursor, self.cursor, s);
        self.cursor = end;
        self.anchor = None;
        self.want_vcol = None;
        self.reveal = true;
    }

    fn char_at(&self, p: Pos) -> Option<char> {
        self.lines.get(p.0).and_then(|l| l.chars().nth(p.1))
    }

    pub fn type_text(&mut self, s: &str) {
        let mut it = s.chars();
        if let (Some(ch), None) = (it.next(), it.next()) {
            let next = self.char_at(self.cursor);
            let prev = if self.cursor.1 > 0 {
                self.char_at((self.cursor.0, self.cursor.1 - 1))
            } else {
                None
            };
            if self.sel_range().is_none()
                && matches!(ch, ')' | ']' | '}' | '"' | '\'' | '`')
                && next == Some(ch)
            {
                self.cursor.1 += 1;
                self.anchor = None;
                self.reveal = true;
                return;
            }
            let close = match ch {
                '(' => Some(')'),
                '[' => Some(']'),
                '{' => Some('}'),
                '"' => Some('"'),
                '\'' => Some('\''),
                '`' => Some('`'),
                _ => None,
            };
            if let Some(cl) = close {
                if let Some((a, b)) = self.sel_range() {
                    let inner = self.text_range(a, b);
                    self.begin_group();
                    self.edit(a, b, &format!("{ch}{inner}{cl}"));
                    self.end_group();
                    self.anchor = Some((a.0, a.1 + 1));
                    self.cursor = end_of((a.0, a.1 + 1), &inner);
                    self.reveal = true;
                    return;
                }
                let quote = matches!(ch, '"' | '\'' | '`');
                let ok_next = next.map_or(true, |n| n.is_whitespace() || ")]};,.".contains(n));
                let ok_prev = !quote || prev.map_or(true, |p| !(p.is_alphanumeric() || p == '\\'));
                if ok_next && ok_prev {
                    let end = self.edit(self.cursor, self.cursor, &format!("{ch}{cl}"));
                    self.cursor = (end.0, end.1 - 1);
                    self.anchor = None;
                    self.want_vcol = None;
                    self.reveal = true;
                    return;
                }
            }
        }
        self.insert_text(s);
    }

    pub fn newline(&mut self, python: bool) {
        self.delete_selection();
        let (l, c) = self.cursor;
        let line = self.lines[l].clone();
        let split = byte_at(&line, c);
        let (before, after) = (&line[..split], &line[split..]);
        let indent: String = before
            .chars()
            .take_while(|ch| *ch == ' ' || *ch == '\t')
            .collect();
        let t = before.trim_end();
        let opens = t.ends_with(['{', '(', '[']) || (python && t.ends_with(':'));
        let closes = after.trim_start().starts_with(['}', ')', ']']);
        let unit = self.indent_unit();
        let (text, back) = if opens && closes {
            (format!("\n{indent}{unit}\n{indent}"), nchars(&indent) + 1)
        } else if opens {
            (format!("\n{indent}{unit}"), 0)
        } else {
            (format!("\n{indent}"), 0)
        };
        let end = self.edit(self.cursor, self.cursor, &text);
        self.cursor = if back > 0 {
            (end.0 - 1, nchars(&indent) + nchars(&unit))
        } else {
            end
        };
        self.anchor = None;
        self.want_vcol = None;
        self.reveal = true;
    }

    pub fn backspace(&mut self, word: bool) {
        if self.delete_selection() {
            return;
        }
        let (l, c) = self.cursor;
        if c == 0 {
            if l > 0 {
                let p = (l - 1, self.line_len(l - 1));
                self.edit(p, (l, 0), "");
                self.cursor = p;
            }
        } else {
            let prev = self.char_at((l, c - 1));
            let next = self.char_at((l, c));
            let pair = matches!(
                (prev, next),
                (Some('('), Some(')'))
                    | (Some('['), Some(']'))
                    | (Some('{'), Some('}'))
                    | (Some('"'), Some('"'))
                    | (Some('\''), Some('\''))
                    | (Some('`'), Some('`'))
            );
            let line = &self.lines[l];
            let in_indent = line.chars().take(c).all(|ch| ch == ' ');
            let from = if pair {
                self.edit((l, c - 1), (l, c + 1), "");
                self.cursor = (l, c - 1);
                self.want_vcol = None;
                self.reveal = true;
                return;
            } else if word {
                self.word_left(self.cursor)
            } else if in_indent && c % 4 == 0 && !line.starts_with('\t') {
                (l, c - 4.min(c))
            } else if in_indent && c % 2 == 0 && self.indent_unit().len() == 2 {
                (l, c - 2)
            } else {
                (l, c - 1)
            };
            self.edit(from, (l, c), "");
            self.cursor = from;
        }
        self.want_vcol = None;
        self.reveal = true;
    }

    pub fn delete_forward(&mut self, word: bool) {
        if self.delete_selection() {
            return;
        }
        let (l, c) = self.cursor;
        let to = if c >= self.line_len(l) {
            if l + 1 < self.lines.len() {
                (l + 1, 0)
            } else {
                return;
            }
        } else if word {
            self.word_right(self.cursor)
        } else {
            (l, c + 1)
        };
        self.edit(self.cursor, to, "");
        self.reveal = true;
    }

    fn sel_lines(&self) -> (usize, usize) {
        let (a, b) = self.sel_range().unwrap_or((self.cursor, self.cursor));
        let last = if b.1 == 0 && b.0 > a.0 { b.0 - 1 } else { b.0 };
        (a.0, last)
    }

    pub fn tab(&mut self, shift: bool) {
        let (f, l) = self.sel_lines();
        let multi = self.sel_range().is_some() && l > f || shift;
        let unit = self.indent_unit();
        if !multi {
            let ins = if unit == "\t" {
                "\t".to_string()
            } else {
                " ".repeat(unit.len() - self.cursor.1 % unit.len())
            };
            self.insert_text(&ins);
            return;
        }
        self.begin_group();
        for i in f..=l {
            if shift {
                let line = &self.lines[i];
                let n = if line.starts_with('\t') {
                    1
                } else {
                    line.chars()
                        .take(unit.len())
                        .take_while(|c| *c == ' ')
                        .count()
                };
                if n > 0 {
                    self.edit((i, 0), (i, n), "");
                }
            } else if !self.lines[i].is_empty() {
                self.edit((i, 0), (i, 0), &unit);
            }
        }
        self.end_group();
        let d = unit.chars().count() as isize * if shift { -1 } else { 1 };
        let adj = |p: Pos, s: &Self| {
            (
                p.0,
                ((p.1 as isize + d).max(0) as usize).min(s.line_len(p.0)),
            )
        };
        self.cursor = adj(self.cursor, self);
        self.anchor = self.anchor.map(|a| adj(a, self));
        self.reveal = true;
    }

    /// Commenter / décommenter : préfixe selon le langage, bloc `/* */` ligne par ligne pour CSS.
    pub fn toggle_comment(&mut self, lang: &str) {
        let (open, close): (&str, Option<&str>) = match lang {
            "python" | "toml" | "yaml" | "sh" => ("#", None),
            "css" => ("/*", Some("*/")),
            "html" => ("<!--", Some("-->")),
            _ => ("//", None),
        };
        let (f, l) = self.sel_lines();
        let nonblank: Vec<usize> = (f..=l)
            .filter(|&i| !self.lines[i].trim().is_empty())
            .collect();
        if nonblank.is_empty() {
            return;
        }
        let all = nonblank.iter().all(|&i| {
            let t = self.lines[i].trim();
            t.starts_with(open) && close.map_or(true, |c| t.ends_with(c))
        });
        let min_indent = nonblank
            .iter()
            .map(|&i| {
                self.lines[i]
                    .chars()
                    .take_while(|c| c.is_whitespace())
                    .count()
            })
            .min()
            .unwrap_or(0);
        let mut deltas: Vec<(usize, usize, isize)> = vec![]; // (ligne, colonne, delta)
        self.begin_group();
        for &i in &nonblank {
            let line = self.lines[i].clone();
            let indent = line.chars().take_while(|c| c.is_whitespace()).count();
            if all {
                let rest: String = line.chars().skip(indent).collect();
                let mut n = nchars(open);
                if rest[open.len()..].starts_with(' ') {
                    n += 1;
                }
                self.edit((i, indent), (i, indent + n), "");
                deltas.push((i, indent, -(n as isize)));
                if let Some(cl) = close {
                    let cur = self.lines[i].clone();
                    let t = cur.trim_end();
                    let end = nchars(t);
                    let start = end
                        - nchars(cl)
                        - if t[..t.len() - cl.len()].ends_with(' ') {
                            1
                        } else {
                            0
                        };
                    self.edit((i, start), (i, end), "");
                }
            } else {
                let ins = format!("{open} ");
                self.edit((i, min_indent), (i, min_indent), &ins);
                deltas.push((i, min_indent, nchars(&ins) as isize));
                if let Some(cl) = close {
                    let end = self.line_len(i);
                    self.edit((i, end), (i, end), &format!(" {cl}"));
                }
            }
        }
        self.end_group();
        let shift = |p: Pos| -> Pos {
            for &(li, col, d) in &deltas {
                if p.0 == li && p.1 >= col {
                    return (p.0, ((p.1 as isize + d).max(col as isize)) as usize);
                }
            }
            p
        };
        self.cursor = self.clamp(shift(self.cursor));
        self.anchor = self.anchor.map(|a| self.clamp(shift(a)));
        self.reveal = true;
    }

    pub fn duplicate_line(&mut self) {
        let (f, l) = self.sel_lines();
        let block = self.lines[f..=l].join("\n");
        let end = (l, self.line_len(l));
        self.edit(end, end, &format!("\n{block}"));
        let n = l - f + 1;
        self.cursor = (self.cursor.0 + n, self.cursor.1);
        self.anchor = self.anchor.map(|a| (a.0 + n, a.1));
        self.reveal = true;
    }

    pub fn delete_line(&mut self) {
        let (f, l) = self.sel_lines();
        if l + 1 < self.lines.len() {
            self.edit((f, 0), (l + 1, 0), "");
        } else if f > 0 {
            self.edit((f - 1, self.line_len(f - 1)), (l, self.line_len(l)), "");
        } else {
            self.edit((0, 0), (l, self.line_len(l)), "");
        }
        self.cursor = self.clamp((f, self.cursor.1));
        self.anchor = None;
        self.reveal = true;
    }

    pub fn move_lines(&mut self, down: bool) {
        let (f, l) = self.sel_lines();
        let block = self.lines[f..=l].join("\n");
        if !down && f > 0 {
            let prev = self.lines[f - 1].clone();
            self.edit(
                (f - 1, 0),
                (l, self.line_len(l)),
                &format!("{block}\n{prev}"),
            );
            self.cursor.0 -= 1;
            self.anchor = self.anchor.map(|a| (a.0 - 1, a.1));
        } else if down && l + 1 < self.lines.len() {
            let next = self.lines[l + 1].clone();
            self.edit(
                (f, 0),
                (l + 1, self.line_len(l + 1)),
                &format!("{next}\n{block}"),
            );
            self.cursor.0 += 1;
            self.anchor = self.anchor.map(|a| (a.0 + 1, a.1));
        }
        self.reveal = true;
    }

    pub fn replace_all_text(&mut self, new: &str) {
        let end = self.doc_end();
        let old = self.text();
        if old == new {
            return;
        }
        let c = self.cursor;
        self.edit((0, 0), end, new);
        self.cursor = self.clamp(c);
        self.anchor = None;
    }

    pub fn apply_fix(&mut self, f: &Fix) {
        self.edit((f.line, f.col), (f.line, f.end_col), &f.text);
        self.cursor = (f.line, f.col + nchars(&f.text));
        self.anchor = None;
        self.reveal = true;
    }

    pub fn goto(&mut self, line: usize, col: usize) {
        self.cursor = self.clamp((line, col));
        self.anchor = None;
        self.scroll_line = (line as f64 - 8.0).max(0.0);
        self.reveal = true;
    }
}
