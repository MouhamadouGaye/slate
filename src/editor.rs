//! Éditeur maison, virtualisé : seules les lignes visibles sont mises en page, le défilement est
//! calculé en f64 (numéro de ligne) — il n'y a donc aucune limite pratique au nombre de lignes.
use crate::diagnostics::{Diag, Fix, Sev};
use crate::doc::{col_from_vis, nchars, vis_col, Doc, Pos, TAB};
use crate::highlight::{Hl, Seg};
use crate::theme::{Kind, Theme};
use eframe::egui::{
    self, pos2,
    text::{LayoutJob, TextFormat},
    vec2, Align2, Color32, CursorIcon, Event, EventFilter, FontId, Key, PointerButton, Rect, Sense,
    Shape, Stroke,
};

pub struct Params<'a> {
    pub theme: &'a Theme,
    pub hl: &'a Hl,
    pub font_size: f32,
    pub diags: &'a [Diag], // triés par ligne
    pub matches: &'a [(usize, usize, usize)],
    pub cur_match: Option<usize>,
    pub token: &'a str,
    pub lang: &'a str,
    pub focus: bool,
}

const SB: f32 = 12.0;

fn sev_color(t: &Theme, s: Sev) -> Color32 {
    match s {
        Sev::Error => t.danger,
        Sev::Warning => t.warn,
        Sev::Info => t.info,
    }
}

fn squiggle(p: &egui::Painter, x0: f32, x1: f32, y: f32, c: Color32) {
    let mut pts = vec![];
    let mut x = x0;
    let mut up = false;
    while x < x1 {
        pts.push(pos2(x, y + if up { -1.6 } else { 0.4 }));
        x += 2.5;
        up = !up;
    }
    pts.push(pos2(x1, y));
    if pts.len() >= 2 {
        p.add(Shape::line(pts, Stroke::new(1.2_f32, c)));
    }
}

fn line_job(
    line: &str,
    segs: &[Seg],
    t: &Theme,
    font: &FontId,
    v_start: usize,
    v_end: usize,
) -> Option<(LayoutJob, usize)> {
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    let plain = [(0usize, line.len(), Kind::Plain)];
    let segs = if segs.is_empty() { &plain[..] } else { segs };
    let (mut vcol, mut first, mut cur) = (0usize, None, Kind::Plain);
    let mut buf = String::new();
    let flush = |job: &mut LayoutJob, buf: &mut String, k: Kind| {
        if !buf.is_empty() {
            job.append(buf, 0.0, TextFormat::simple(font.clone(), t.color(k)));
            buf.clear();
        }
    };
    'outer: for &(s, e, k) in segs {
        if k != cur {
            flush(&mut job, &mut buf, cur);
            cur = k;
        }
        for ch in line[s..e].chars() {
            let w = if ch == '\t' { TAB - vcol % TAB } else { 1 };
            if vcol + w > v_start {
                first.get_or_insert(vcol);
                if ch == '\t' {
                    buf.extend(std::iter::repeat(' ').take(w));
                } else {
                    buf.push(ch);
                }
            }
            vcol += w;
            if vcol >= v_end {
                break 'outer;
            }
        }
    }
    flush(&mut job, &mut buf, cur);
    first.map(|f| (job, f))
}

fn copy_selection(ui: &egui::Ui, doc: &mut Doc, cut: bool) {
    if let Some(s) = doc.selected_text() {
        ui.ctx().copy_text(s);
        if cut {
            doc.delete_selection();
        }
    } else {
        let l = doc.cursor.0;
        ui.ctx().copy_text(format!("{}\n", doc.lines[l]));
        if cut {
            doc.delete_line();
        }
    }
}

fn key_event(doc: &mut Doc, key: Key, m: egui::Modifiers, page: usize) {
    let ext = m.shift;
    let word = if cfg!(target_os = "macos") {
        m.alt
    } else {
        m.ctrl
    };
    let mut vertical = false;
    match key {
        Key::ArrowLeft => {
            if m.mac_cmd {
                let p = doc.smart_home();
                doc.set_cursor(p, ext);
            } else if word {
                let p = doc.word_left(doc.cursor);
                doc.set_cursor(p, ext);
            } else if let (false, Some((a, _))) = (ext, doc.sel_range()) {
                doc.set_cursor(a, false);
            } else {
                let (l, c) = doc.cursor;
                let p = if c > 0 {
                    (l, c - 1)
                } else if l > 0 {
                    (l - 1, doc.line_len(l - 1))
                } else {
                    (l, c)
                };
                doc.set_cursor(p, ext);
            }
        }
        Key::ArrowRight => {
            if m.mac_cmd {
                let l = doc.cursor.0;
                doc.set_cursor((l, doc.line_len(l)), ext);
            } else if word {
                let p = doc.word_right(doc.cursor);
                doc.set_cursor(p, ext);
            } else if let (false, Some((_, b))) = (ext, doc.sel_range()) {
                doc.set_cursor(b, false);
            } else {
                let (l, c) = doc.cursor;
                let p = if c < doc.line_len(l) {
                    (l, c + 1)
                } else if l + 1 < doc.lines.len() {
                    (l + 1, 0)
                } else {
                    (l, c)
                };
                doc.set_cursor(p, ext);
            }
        }
        Key::ArrowUp | Key::ArrowDown => {
            vertical = true;
            let down = key == Key::ArrowDown;
            if m.command && !m.alt {
                let p = if down { doc.doc_end() } else { (0, 0) };
                doc.set_cursor(p, ext);
                vertical = false;
            } else if !m.alt {
                doc.move_vert(if down { 1 } else { -1 }, ext);
            }
        }
        Key::PageUp | Key::PageDown => {
            vertical = true;
            doc.move_vert(
                if key == Key::PageDown {
                    page as isize
                } else {
                    -(page as isize)
                },
                ext,
            );
            doc.scroll_line = (doc.scroll_line
                + if key == Key::PageDown {
                    page as f64
                } else {
                    -(page as f64)
                })
            .max(0.0);
        }
        Key::Home => {
            let p = if m.command { (0, 0) } else { doc.smart_home() };
            doc.set_cursor(p, ext);
        }
        Key::End => {
            let p = if m.command {
                doc.doc_end()
            } else {
                (doc.cursor.0, doc.line_len(doc.cursor.0))
            };
            doc.set_cursor(p, ext);
        }
        Key::Backspace => {
            if m.mac_cmd && doc.sel_range().is_none() {
                let (l, c) = doc.cursor;
                if c > 0 {
                    doc.edit((l, 0), (l, c), "");
                    doc.cursor = (l, 0);
                }
            } else {
                doc.backspace(word);
            }
        }
        Key::Delete => doc.delete_forward(word),
        Key::Enter if !m.command && !m.alt => doc.newline(false),
        Key::Tab => doc.tab(m.shift),
        Key::Escape => doc.anchor = None,
        Key::A if m.command => doc.select_all(),
        Key::Z if m.command => {
            if ext {
                doc.redo()
            } else {
                doc.undo()
            }
        }
        Key::Y if m.command => doc.redo(),
        _ => return,
    }
    if !vertical {
        doc.want_vcol = None;
    }
}

/// Affiche l'éditeur dans tout l'espace disponible. Renvoie une correction rapide si l'utilisateur a cliqué un marqueur de gouttière.
pub fn show(ui: &mut egui::Ui, doc: &mut Doc, p: &Params) -> Option<Fix> {
    let t = p.theme;
    let font = FontId::monospace(p.font_size);
    let (cw, base_h) = ui.fonts(|f| (f.glyph_width(&font, 'M'), f.row_height(&font)));
    let rh = (base_h * 1.4).round();
    let rect = ui.available_rect_before_wrap();
    let resp = ui.allocate_rect(rect, Sense::click_and_drag());
    let n = doc.lines.len();
    let mut out: Option<Fix> = None;

    let pressed = ui.input(|i| i.pointer.primary_pressed()) && resp.hovered();
    if p.focus || pressed {
        resp.request_focus();
    }
    let focused = resp.has_focus();
    if focused {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                resp.id,
                EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: false,
                },
            )
        });
    }

    let digits = n.to_string().len().max(3);
    let gutter_w = cw * digits as f32 + 40.0;
    let text_x0 = rect.left() + gutter_w;
    let view_w = (rect.width() - gutter_w - SB).max(10.0);
    let view_h = (rect.height() - SB).max(10.0);
    let vis_full = ((view_h / rh).floor() as usize).max(1);
    let vis_lines = vis_full + 2;
    let max_line = (n as f64 - 1.0).max(0.0);

    // ---- molette
    if resp.hovered() {
        let d = ui.input(|i| i.smooth_scroll_delta);
        doc.scroll_line -= (d.y / rh) as f64;
        doc.scroll_x -= d.x;
    }
    doc.scroll_line = doc.scroll_line.clamp(0.0, max_line);
    let max_x = ((doc.max_cols as f32 + 6.0) * cw - view_w).max(0.0);
    doc.scroll_x = doc.scroll_x.clamp(0.0, max_x);

    // ---- souris
    {
        let top_line = doc.scroll_line.floor() as usize;
        let frac = (doc.scroll_line - top_line as f64) as f32 * rh;
        let sx = doc.scroll_x;
        let hit = |pos: egui::Pos2, lines: &[String]| -> Pos {
            let li = (top_line + (((pos.y - rect.top() + frac) / rh).floor().max(0.0) as usize))
                .min(lines.len() - 1);
            let vx = ((pos.x - text_x0 + sx) / cw).round().max(0.0) as usize;
            (li, col_from_vis(&lines[li], vx))
        };
        if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
            let in_text = pos.x >= text_x0
                && pos.x < rect.right() - SB
                && pos.y >= rect.top()
                && pos.y < rect.bottom() - SB;
            let in_gutter = pos.x >= rect.left()
                && pos.x < text_x0
                && pos.y >= rect.top()
                && pos.y < rect.bottom() - SB;
            let shift = ui.input(|i| i.modifiers.shift);
            if in_text {
                ui.ctx().set_cursor_icon(CursorIcon::Text);
            }
            if pressed && in_text {
                let pp = hit(pos, &doc.lines);
                if shift {
                    doc.anchor.get_or_insert(doc.cursor);
                } else {
                    doc.anchor = None;
                }
                doc.cursor = pp;
                doc.drag_anchor = Some(if shift { doc.anchor.unwrap_or(pp) } else { pp });
                doc.want_vcol = None;
            } else if pressed && in_gutter {
                let (li, _) = hit(pos, &doc.lines);
                let fix = if pos.x < rect.left() + 22.0 {
                    p.diags
                        .iter()
                        .find(|d| d.line == li && d.fix.is_some())
                        .and_then(|d| d.fix.clone())
                } else {
                    None
                };
                if fix.is_some() {
                    out = fix;
                } else {
                    doc.anchor = Some((li, 0));
                    doc.cursor = if li + 1 < n {
                        (li + 1, 0)
                    } else {
                        (li, doc.line_len(li))
                    };
                }
            }
            if resp.dragged_by(PointerButton::Primary) && doc.drag_anchor.is_some() {
                let pp = hit(pos, &doc.lines);
                doc.anchor = doc.drag_anchor.filter(|a| *a != pp);
                doc.cursor = pp;
                if pos.y < rect.top() {
                    doc.scroll_line = (doc.scroll_line - 0.6).max(0.0);
                } else if pos.y > rect.bottom() - SB {
                    doc.scroll_line = (doc.scroll_line + 0.6).min(max_line);
                }
                if pos.x < text_x0 {
                    doc.scroll_x = (doc.scroll_x - 12.0).max(0.0);
                } else if pos.x > rect.right() - SB {
                    doc.scroll_x = (doc.scroll_x + 12.0).min(max_x);
                }
                ui.ctx().request_repaint();
            }
            if resp.double_clicked() && in_text {
                let (a, b) = doc.word_range(hit(pos, &doc.lines));
                doc.anchor = Some(a);
                doc.cursor = b;
            }
            if resp.triple_clicked() && in_text {
                let c = hit(pos, &doc.lines);
                doc.cursor = c;
                doc.select_line();
            }
        }
    }

    // ---- clavier
    if focused {
        let events = ui.input(|i| i.events.clone());
        for ev in events {
            match ev {
                Event::Text(s) if !s.chars().any(|c| c.is_control()) => doc.type_text(&s),
                Event::Paste(s) => doc.insert_text(&s.replace("\r\n", "\n").replace('\r', "\n")),
                Event::Copy => copy_selection(ui, doc, false),
                Event::Cut => copy_selection(ui, doc, true),
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    if key == Key::Enter && !modifiers.command && !modifiers.alt {
                        doc.newline(p.lang == "python");
                    } else {
                        key_event(doc, key, modifiers, vis_full);
                    }
                }
                _ => {}
            }
        }
    }

    // ---- garder le curseur visible
    if doc.reveal {
        let cl = doc.cursor.0.min(n - 1);
        let cl_f = cl as f64;
        if cl_f < doc.scroll_line {
            doc.scroll_line = cl_f;
        } else if cl_f > doc.scroll_line + vis_full as f64 - 2.0 {
            doc.scroll_line = cl_f - vis_full as f64 + 2.0;
        }
        let vc = vis_col(&doc.lines[cl], doc.cursor.1) as f32 * cw;
        if vc < doc.scroll_x {
            doc.scroll_x = (vc - cw * 4.0).max(0.0);
        } else if vc > doc.scroll_x + view_w - cw * 3.0 {
            doc.scroll_x = vc - view_w + cw * 6.0;
        }
        doc.reveal = false;
        doc.scroll_line = doc.scroll_line.clamp(0.0, max_line);
        doc.scroll_x = doc.scroll_x.clamp(0.0, max_x);
    }

    // ---- dessin
    let top_line = doc.scroll_line.floor() as usize;
    let frac = (doc.scroll_line - top_line as f64) as f32 * rh;
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 0.0, t.bg);
    let text_clip = Rect::from_min_max(
        pos2(text_x0, rect.top()),
        pos2(rect.right() - SB, rect.bottom() - SB),
    );
    let tp = painter.with_clip_rect(text_clip);
    let segs =
        p.hl.window(&mut doc.hl, p.token, &doc.lines, top_line, vis_lines);
    let sel = doc.sel_range();
    let bm = doc.match_bracket();
    let v_start = (doc.scroll_x / cw).floor() as usize;
    let v_end = v_start + (view_w / cw).ceil() as usize + 2;
    let unit = doc.indent_unit();
    let unit_w = if unit == "\t" { TAB } else { unit.len() };
    let d0 = p.diags.partition_point(|d| d.line < top_line);
    let d1 = p.diags.partition_point(|d| d.line < top_line + vis_lines);
    let m0 = p.matches.partition_point(|m| m.0 < top_line);
    let m1 = p.matches.partition_point(|m| m.0 < top_line + vis_lines);
    let blink = focused && ((ui.input(|i| i.time) * 1.8) as i64 % 2 == 0);
    if focused {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(280));
    }

    for k in 0..vis_lines {
        let li = top_line + k;
        if li >= n {
            break;
        }
        let y = rect.top() - frac + k as f32 * rh;
        if y > rect.bottom() {
            break;
        }
        let line = &doc.lines[li];
        let xoff = text_x0 - doc.scroll_x;
        let cell = |vc: usize| xoff + vc as f32 * cw;
        if li == doc.cursor.0 && sel.is_none() {
            tp.rect_filled(
                Rect::from_min_max(pos2(text_x0, y), pos2(rect.right() - SB, y + rh)),
                0.0,
                t.line_hl,
            );
        }
        // guides d'indentation
        let lead = line
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .map(|c| if c == '\t' { TAB } else { 1 })
            .sum::<usize>();
        let mut g = unit_w;
        while g < lead {
            let x = cell(g);
            tp.line_segment(
                [pos2(x, y), pos2(x, y + rh)],
                Stroke::new(
                    1.0_f32,
                    Color32::from_rgba_unmultiplied(t.border.r(), t.border.g(), t.border.b(), 160),
                ),
            );
            g += unit_w;
        }
        // sélection
        if let Some((a, b)) = sel {
            if li >= a.0 && li <= b.0 {
                let c0 = if li == a.0 { vis_col(line, a.1) } else { 0 };
                let c1 = if li == b.0 {
                    vis_col(line, b.1)
                } else {
                    vis_col(line, nchars(line)) + 1
                };
                if c1 > c0 {
                    tp.rect_filled(
                        Rect::from_min_max(pos2(cell(c0), y), pos2(cell(c1), y + rh)),
                        2.0,
                        t.sel(),
                    );
                }
            }
        }
        // résultats de recherche
        for (mi, m) in p.matches[m0..m1]
            .iter()
            .enumerate()
            .filter(|(_, m)| m.0 == li)
        {
            let cur = p.cur_match == Some(m0 + mi);
            let (c0, c1) = (vis_col(line, m.1), vis_col(line, m.2));
            let col = if cur {
                Color32::from_rgba_unmultiplied(t.warn.r(), t.warn.g(), t.warn.b(), 120)
            } else {
                Color32::from_rgba_unmultiplied(t.warn.r(), t.warn.g(), t.warn.b(), 55)
            };
            tp.rect_filled(
                Rect::from_min_max(pos2(cell(c0), y + 1.0), pos2(cell(c1), y + rh - 1.0)),
                2.0,
                col,
            );
        }
        // parenthèses associées
        if let Some((a, b)) = bm {
            for q in [a, b] {
                if q.0 == li {
                    let x = cell(vis_col(line, q.1));
                    tp.rect_stroke(
                        Rect::from_min_size(pos2(x, y + 1.0), vec2(cw, rh - 2.0)),
                        2.0,
                        Stroke::new(1.0_f32, t.accent),
                    );
                }
            }
        }
        // texte
        if let Some((job, first)) = line_job(
            line,
            segs.get(k).map(|v| v.as_slice()).unwrap_or(&[]),
            t,
            &font,
            v_start,
            v_end,
        ) {
            let galley = ui.fonts(|f| f.layout_job(job));
            let gy = y + (rh - galley.size().y) / 2.0;
            tp.galley(pos2(cell(first), gy), galley, t.text);
        }
        // diagnostics : soulignement ondulé + message en fin de ligne
        let ld: Vec<&Diag> = p.diags[d0..d1].iter().filter(|d| d.line == li).collect();
        let mut worst: Option<&Diag> = None;
        if !ld.is_empty() {
            let len = nchars(line);
            for d in &ld {
                let c0 = d.col.min(len);
                let c1 = d.end_col.min(len).max(c0 + 1).min(len.max(c0 + 1));
                tp.add(Shape::Noop);
                squiggle(
                    &tp,
                    cell(vis_col(line, c0)),
                    cell(vis_col(line, c1)).max(cell(vis_col(line, c0)) + cw * 0.6),
                    y + rh - 3.0,
                    sev_color(t, d.sev),
                );
                if worst.map_or(true, |w| (d.sev as u8) < (w.sev as u8)) {
                    worst = Some(d);
                }
            }
            if let Some(w) = worst {
                let c = sev_color(t, w.sev);
                let msg: String = w.msg.chars().take(110).collect();
                tp.text(
                    pos2(
                        cell(vis_col(line, len) + 3),
                        y + (rh - p.font_size) / 2.0 - 1.0,
                    ),
                    Align2::LEFT_TOP,
                    msg,
                    FontId::proportional(p.font_size - 1.5),
                    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 150),
                );
            }
        }
        // curseur
        if li == doc.cursor.0 && (blink || !focused && false) {
            let x = cell(vis_col(line, doc.cursor.1));
            tp.rect_filled(
                Rect::from_min_size(pos2(x, y + 2.0), vec2(2.0, rh - 4.0)),
                1.0,
                t.accent,
            );
        }
        // gouttière
        let cur_line = li == doc.cursor.0;
        painter.text(
            pos2(text_x0 - 24.0, y + rh / 2.0),
            Align2::RIGHT_CENTER,
            (li + 1).to_string(),
            FontId::monospace(p.font_size - 1.0),
            if cur_line { t.text } else { t.muted },
        );
        if let Some(w) = worst {
            painter.circle_filled(
                pos2(rect.left() + 11.0, y + rh / 2.0),
                3.6,
                sev_color(t, w.sev),
            );
            if ld.iter().any(|d| d.fix.is_some()) {
                painter.text(
                    pos2(rect.left() + 20.0, y + rh / 2.0),
                    Align2::LEFT_CENTER,
                    "›",
                    FontId::monospace(p.font_size),
                    t.accent,
                );
            }
        }
    }
    // séparation gouttière + ombre
    painter.line_segment(
        [
            pos2(text_x0 - 6.0, rect.top()),
            pos2(text_x0 - 6.0, rect.bottom() - SB),
        ],
        Stroke::new(1.0_f32, t.border),
    );
    crate::ui::shadow_right(
        &painter.with_clip_rect(text_clip),
        Rect::from_min_max(
            pos2(text_x0 - 6.0, rect.top()),
            pos2(text_x0 - 6.0, rect.bottom() - SB),
        ),
        8.0,
        70,
    );

    // ---- infobulle des diagnostics
    if let Some(pos) = ui.input(|i| i.pointer.hover_pos()) {
        if resp.hovered()
            && pos.x >= text_x0
            && pos.y < rect.bottom() - SB
            && pos.x < rect.right() - SB
        {
            let li = (top_line + (((pos.y - rect.top() + frac) / rh).floor().max(0.0) as usize))
                .min(n - 1);
            let vx = ((pos.x - text_x0 + doc.scroll_x) / cw).floor().max(0.0) as usize;
            let col = col_from_vis(&doc.lines[li], vx);
            if let Some(d) = p
                .diags
                .iter()
                .filter(|d| d.line == li)
                .find(|d| col >= d.col && col < d.end_col.max(d.col + 1))
            {
                let d = d.clone();
                resp.clone().on_hover_ui_at_pointer(|ui| {
                    ui.set_max_width(420.0);
                    ui.colored_label(sev_color(t, d.sev), format!("{}", d.msg));
                    ui.label(
                        egui::RichText::new(format!("source : {}", d.source))
                            .small()
                            .color(t.muted),
                    );
                    if let Some(f) = &d.fix {
                        ui.separator();
                        ui.label(
                            egui::RichText::new(format!("Quick fix (⌘.) : {}", f.title))
                                .color(t.accent),
                        );
                    }
                });
            }
        }
    }

    // ---- barres de défilement
    let track = Rect::from_min_max(
        pos2(rect.right() - SB, rect.top()),
        pos2(rect.right(), rect.bottom() - SB),
    );
    painter.rect_filled(track, 0.0, t.panel);
    let free_v = |th: f32| (track.height() - th).max(1.0);
    let thumb_h = ((view_h as f64 / (n as f64 * rh as f64 + view_h as f64)) * track.height() as f64)
        .clamp(28.0, track.height() as f64) as f32;
    let sb = ui.interact(track, resp.id.with("vsb"), Sense::click_and_drag());
    if sb.is_pointer_button_down_on() {
        if let Some(pos) = sb.interact_pointer_pos() {
            let f = ((pos.y - track.top() - thumb_h / 2.0) / free_v(thumb_h)).clamp(0.0, 1.0);
            doc.scroll_line = f as f64 * max_line;
        }
    }
    let thumb_y = track.top() + (doc.scroll_line / max_line.max(1.0)) as f32 * free_v(thumb_h);
    for d in p.diags.iter().take(400) {
        let y = track.top() + (d.line as f32 / n as f32) * track.height();
        painter.rect_filled(
            Rect::from_min_size(pos2(track.left() + 1.0, y), vec2(SB - 2.0, 2.0)),
            0.0,
            sev_color(t, d.sev),
        );
    }
    painter.rect_filled(
        Rect::from_min_size(pos2(track.left() + 2.0, thumb_y), vec2(SB - 4.0, thumb_h)),
        4.0,
        if sb.hovered() { t.muted } else { t.border },
    );

    let total_w = (doc.max_cols as f32 + 6.0) * cw;
    if total_w > view_w {
        let htrack = Rect::from_min_max(
            pos2(text_x0, rect.bottom() - SB),
            pos2(rect.right() - SB, rect.bottom()),
        );
        painter.rect_filled(htrack, 0.0, t.panel);
        let th = (view_w / total_w * htrack.width()).clamp(28.0, htrack.width());
        let hs = ui.interact(htrack, resp.id.with("hsb"), Sense::click_and_drag());
        if hs.is_pointer_button_down_on() {
            if let Some(pos) = hs.interact_pointer_pos() {
                let f = ((pos.x - htrack.left() - th / 2.0) / (htrack.width() - th).max(1.0))
                    .clamp(0.0, 1.0);
                doc.scroll_x = f * max_x;
            }
        }
        let tx = htrack.left() + (doc.scroll_x / max_x.max(1.0)) * (htrack.width() - th).max(1.0);
        painter.rect_filled(
            Rect::from_min_size(pos2(tx, htrack.top() + 2.0), vec2(th, SB - 4.0)),
            4.0,
            if hs.hovered() { t.muted } else { t.border },
        );
    }
    painter.rect_filled(
        Rect::from_min_max(
            pos2(rect.right() - SB, rect.bottom() - SB),
            rect.right_bottom(),
        ),
        0.0,
        t.panel,
    );
    out
}
