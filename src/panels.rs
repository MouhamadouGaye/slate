use crate::app::*;
use crate::diagnostics::{Diag, Sev};
use crate::doc::vis_col;
use crate::runner::{Link, TaskKind};
use crate::{editor, lang, slate_vcs as svcs, theme::Theme, ui as sui, vcs, workspace};
use eframe::egui::{
    self, Align, Align2, Color32, Frame, Key, Label, Layout, Margin, RichText, Sense, TextEdit,
};
use similar::ChangeTag;
use std::path::{Path, PathBuf};

fn sc(s: &str) -> String {
    if cfg!(target_os = "macos") {
        s.to_string()
    } else {
        s.replace('⌘', "Ctrl+")
            .replace('⇧', "Shift+")
            .replace('⌥', "Alt+")
    }
}
fn subseq(q: &str, s: &str) -> bool {
    let mut it = s.chars();
    q.chars().all(|c| it.any(|x| x == c))
}
fn sev_color(t: &Theme, s: Sev) -> Color32 {
    match s {
        Sev::Error => t.danger,
        Sev::Warning => t.warn,
        Sev::Info => t.info,
    }
}
fn sev_icon(s: Sev) -> &'static str {
    match s {
        Sev::Error => "●",
        Sev::Warning => "▲",
        Sev::Info => "◆",
    }
}
fn name_of(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default()
}

enum TreeAct {
    Open(PathBuf),
    NewFile(PathBuf),
    NewDir(PathBuf),
    Rename(PathBuf),
    Delete(PathBuf),
}

impl SlateApp {
    pub fn commands(&self) -> Vec<(String, Cmd, String)> {
        let mut v: Vec<(String, Cmd, String)> = vec![
            ("File: Open Folder…".into(), Cmd::OpenFolder, "⌘O".into()),
            ("File: Quick Open…".into(), Cmd::QuickOpen, "⌘P".into()),
            ("File: Save".into(), Cmd::Save, "⌘S".into()),
            ("File: Save All".into(), Cmd::SaveAll, "⇧⌘S".into()),
            ("File: Close Tab".into(), Cmd::CloseTab, "⌘W".into()),
            ("Edit: Find".into(), Cmd::Find, "⌘F".into()),
            ("Edit: Replace".into(), Cmd::Replace, "⌥⌘F".into()),
            (
                "Edit: Find in Project".into(),
                Cmd::ProjectSearch,
                "⇧⌘F".into(),
            ),
            (
                "Edit: Toggle Comment".into(),
                Cmd::ToggleComment,
                "⌘/".into(),
            ),
            ("Edit: Format Document".into(), Cmd::Format, "⌥⇧F".into()),
            ("Edit: Duplicate Line".into(), Cmd::DupLine, "⇧⌘D".into()),
            ("Edit: Delete Line".into(), Cmd::DeleteLine, "⇧⌘K".into()),
            ("Edit: Move Line Up".into(), Cmd::MoveUp, "⌥↑".into()),
            ("Edit: Move Line Down".into(), Cmd::MoveDown, "⌥↓".into()),
            ("Go: Go to Line…".into(), Cmd::GoToLine, "⌘G".into()),
            ("Go: Next Problem".into(), Cmd::NextProblem, "F8".into()),
            (
                "Go: Previous Problem".into(),
                Cmd::PrevProblem,
                "⇧F8".into(),
            ),
            ("Fix: Quick Fix".into(), Cmd::QuickFix, "⌘.".into()),
            ("Fix: Fix All in File".into(), Cmd::FixAll, "⇧⌘.".into()),
            ("Run: Run File".into(), Cmd::RunFile, "F5".into()),
            ("Run: Run Project".into(), Cmd::RunProject, "F6".into()),
            ("Run: Run Tests".into(), Cmd::RunTest, "F7".into()),
            ("Run: Build".into(), Cmd::RunBuild, String::new()),
            ("Run: Stop".into(), Cmd::Stop, "⇧F5".into()),
            (
                "View: Toggle Sidebar".into(),
                Cmd::ToggleSidebar,
                "⌘B".into(),
            ),
            ("View: Toggle Panel".into(), Cmd::TogglePanel, "⌘J".into()),
            ("View: Zen Mode".into(), Cmd::Zen, String::new()),
            ("View: Zoom In".into(), Cmd::Zoom(1), "⌘=".into()),
            ("View: Zoom Out".into(), Cmd::Zoom(-1), "⌘-".into()),
            ("View: Reset Zoom".into(), Cmd::Zoom(0), "⌘0".into()),
            (
                "Terminal: New Terminal".into(),
                Cmd::NewTerminal,
                "⌘`".into(),
            ),
            (
                "Settings: Toggle Auto Save".into(),
                Cmd::AutoSave,
                String::new(),
            ),
            (
                "Settings: Toggle Format on Save".into(),
                Cmd::FormatOnSave,
                String::new(),
            ),
            (
                "Help: Keyboard Shortcuts".into(),
                Cmd::Shortcuts,
                String::new(),
            ),
            ("Help: About Slate".into(), Cmd::About, String::new()),
        ];
        for (i, t) in self.themes.iter().enumerate() {
            v.push((format!("Theme: {}", t.name), Cmd::Theme(i), String::new()));
        }
        v
    }

    // ---------------- barre de menu ----------------
    fn menus(&mut self, ui: &mut egui::Ui, cmd: &mut Option<Cmd>) {
        let names: Vec<&'static str> = self.themes.iter().map(|t| t.name).collect();
        let cur_theme = self.settings.theme;
        let (auto, fos) = (self.settings.auto_save, self.settings.format_on_save);
        let item = |ui: &mut egui::Ui, label: &str, hint: &str, c: Cmd, cmd: &mut Option<Cmd>| {
            let mut b = egui::Button::new(label);
            if !hint.is_empty() {
                b = b.shortcut_text(sc(hint));
            }
            if ui.add(b).clicked() {
                *cmd = Some(c);
                ui.close_menu();
            }
        };
        ui.menu_button("File", |ui| {
            item(ui, "Open Folder…", "⌘O", Cmd::OpenFolder, cmd);
            item(ui, "Quick Open…", "⌘P", Cmd::QuickOpen, cmd);
            ui.separator();
            item(ui, "Save", "⌘S", Cmd::Save, cmd);
            item(ui, "Save All", "⇧⌘S", Cmd::SaveAll, cmd);
            item(ui, "Close Tab", "⌘W", Cmd::CloseTab, cmd);
            ui.separator();
            if ui.checkbox(&mut { auto }, "Auto Save").clicked() {
                *cmd = Some(Cmd::AutoSave);
                ui.close_menu();
            }
            if ui.checkbox(&mut { fos }, "Format on Save").clicked() {
                *cmd = Some(Cmd::FormatOnSave);
                ui.close_menu();
            }
        });
        ui.menu_button("Edit", |ui| {
            item(ui, "Undo", "⌘Z", Cmd::Undo, cmd);
            item(ui, "Redo", "⇧⌘Z", Cmd::Redo, cmd);
            ui.separator();
            item(ui, "Find", "⌘F", Cmd::Find, cmd);
            item(ui, "Replace", "⌥⌘F", Cmd::Replace, cmd);
            item(ui, "Find in Project", "⇧⌘F", Cmd::ProjectSearch, cmd);
            ui.separator();
            item(ui, "Toggle Comment", "⌘/", Cmd::ToggleComment, cmd);
            item(ui, "Format Document", "⌥⇧F", Cmd::Format, cmd);
            item(ui, "Duplicate Line", "⇧⌘D", Cmd::DupLine, cmd);
            item(ui, "Delete Line", "⇧⌘K", Cmd::DeleteLine, cmd);
            item(ui, "Move Line Up", "⌥↑", Cmd::MoveUp, cmd);
            item(ui, "Move Line Down", "⌥↓", Cmd::MoveDown, cmd);
        });
        ui.menu_button("Selection", |ui| {
            item(ui, "Select All", "⌘A", Cmd::SelectAll, cmd);
            item(ui, "Select Line", "⌘L", Cmd::SelectLine, cmd);
        });
        ui.menu_button("View", |ui| {
            item(ui, "Command Palette…", "⇧⌘P", Cmd::Palette, cmd);
            ui.separator();
            item(ui, "Toggle Sidebar", "⌘B", Cmd::ToggleSidebar, cmd);
            item(ui, "Toggle Panel", "⌘J", Cmd::TogglePanel, cmd);
            item(ui, "Zen Mode", "", Cmd::Zen, cmd);
            ui.separator();
            item(ui, "Zoom In", "⌘=", Cmd::Zoom(1), cmd);
            item(ui, "Zoom Out", "⌘-", Cmd::Zoom(-1), cmd);
            item(ui, "Reset Zoom", "⌘0", Cmd::Zoom(0), cmd);
            ui.separator();
            ui.menu_button("Theme", |ui| {
                for (i, n) in names.iter().enumerate() {
                    if ui.radio(cur_theme == i, *n).clicked() {
                        *cmd = Some(Cmd::Theme(i));
                        ui.close_menu();
                    }
                }
            });
        });
        ui.menu_button("Go", |ui| {
            item(ui, "Go to Line…", "⌘G", Cmd::GoToLine, cmd);
            item(ui, "Next Problem", "F8", Cmd::NextProblem, cmd);
            item(ui, "Previous Problem", "⇧F8", Cmd::PrevProblem, cmd);
            ui.separator();
            item(ui, "Quick Fix", "⌘.", Cmd::QuickFix, cmd);
            item(ui, "Fix All in File", "⇧⌘.", Cmd::FixAll, cmd);
        });
        ui.menu_button("Run", |ui| {
            item(ui, "Run File", "F5", Cmd::RunFile, cmd);
            item(ui, "Run Project", "F6", Cmd::RunProject, cmd);
            item(ui, "Run Tests", "F7", Cmd::RunTest, cmd);
            item(ui, "Build", "", Cmd::RunBuild, cmd);
            ui.separator();
            item(ui, "Stop", "⇧F5", Cmd::Stop, cmd);
        });
        ui.menu_button("Terminal", |ui| {
            item(ui, "New Terminal", "⌘`", Cmd::NewTerminal, cmd);
        });
        ui.menu_button("Help", |ui| {
            item(ui, "Keyboard Shortcuts", "", Cmd::Shortcuts, cmd);
            item(ui, "About Slate", "", Cmd::About, cmd);
        });
    }

    pub fn draw_top(&mut self, ctx: &egui::Context) {
        let t = self.theme().clone();
        let mut cmd: Option<Cmd> = None;
        let running = self.sessions[0].running();
        let r = egui::TopBottomPanel::top("top")
            .frame(
                Frame::none()
                    .fill(t.panel)
                    .inner_margin(Margin::symmetric(10.0, 6.0)),
            )
            .show(ctx, |ui| {
                egui::menu::bar(ui, |ui| {
                    sui::logo(ui, 24.0, &t);
                    ui.label(RichText::new("Slate").strong().size(15.0));
                    ui.add_space(10.0);
                    self.menus(ui, &mut cmd);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add_enabled(
                                running,
                                egui::Button::new(RichText::new("■ Stop").color(t.danger)),
                            )
                            .clicked()
                        {
                            cmd = Some(Cmd::Stop);
                        }
                        if ui
                            .add(egui::Button::new(RichText::new("▶ Project").color(t.ok)))
                            .on_hover_text("Run project (F6)")
                            .clicked()
                        {
                            cmd = Some(Cmd::RunProject);
                        }
                        if ui
                            .add(egui::Button::new(RichText::new("▶ Run").color(t.ok)))
                            .on_hover_text("Run file (F5)")
                            .clicked()
                        {
                            cmd = Some(Cmd::RunFile);
                        }
                    });
                });
            });
        self.rects[0] = r.response.rect;
        if let Some(c) = cmd {
            self.exec(c, ctx);
        }
    }

    // ---------------- barre d'état ----------------
    pub fn draw_status(&mut self, ctx: &egui::Context) {
        let t = self.theme().clone();
        let ds = self.all_diags(self.active);
        let (errs, warns) = (
            ds.iter().filter(|d| d.sev == Sev::Error).count(),
            ds.iter().filter(|d| d.sev == Sev::Warning).count(),
        );
        let mut toggle_problems = false;
        egui::TopBottomPanel::bottom("status")
            .frame(
                Frame::none()
                    .fill(t.panel)
                    .inner_margin(Margin::symmetric(12.0, 3.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if let Some(b) = &self.branches {
                        ui.label(
                            RichText::new(format!("⎇ {}", b.current))
                                .color(t.accent)
                                .small(),
                        );
                    }
                    if ui
                        .add(
                            Label::new(
                                RichText::new(format!("● {errs}  ▲ {warns}")).small().color(
                                    if errs > 0 {
                                        t.danger
                                    } else if warns > 0 {
                                        t.warn
                                    } else {
                                        t.muted
                                    },
                                ),
                            )
                            .sense(Sense::click()),
                        )
                        .clicked()
                    {
                        toggle_problems = true;
                    }
                    if self.sessions[0].running() {
                        ui.spinner();
                        ui.label(RichText::new("running…").small().color(t.ok));
                    }
                    ui.label(RichText::new(&self.status).small().color(t.muted));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(t.name).small().color(t.muted));
                        if let Some(d) = self.docs.get(self.active) {
                            ui.label(
                                RichText::new(lang::language(&d.path))
                                    .small()
                                    .color(t.muted),
                            );
                            ui.label(
                                RichText::new(if d.crlf { "CRLF" } else { "LF" })
                                    .small()
                                    .color(t.muted),
                            );
                            ui.label(
                                RichText::new(if d.indent_unit() == "\t" {
                                    "Tabs".to_string()
                                } else {
                                    format!("Spaces: {}", d.indent_unit().len())
                                })
                                .small()
                                .color(t.muted),
                            );
                            let sel = d
                                .selected_text()
                                .map(|s| format!(" ({} selected)", s.chars().count()))
                                .unwrap_or_default();
                            ui.label(
                                RichText::new(format!(
                                    "Ln {}, Col {}{} · {} lines",
                                    d.cursor.0 + 1,
                                    vis_col(
                                        &d.lines[d.cursor.0.min(d.lines.len() - 1)],
                                        d.cursor.1
                                    ) + 1,
                                    sel,
                                    d.lines.len()
                                ))
                                .small()
                                .color(t.muted),
                            );
                        }
                        for c in self.chains.iter().filter(|c| c.required.is_some()) {
                            let col = if c.ok { t.ok } else { t.danger };
                            ui.label(
                                RichText::new(format!(
                                    "● {} {}",
                                    c.language.split(' ').next().unwrap_or(""),
                                    c.installed.clone().unwrap_or("—".into())
                                ))
                                .small()
                                .color(col),
                            );
                        }
                    });
                });
            });
        if toggle_problems {
            self.bottom = Bottom::Problems;
            self.show_panel = true;
        }
    }

    // ---------------- panneau du bas ----------------
    fn collect_problems(&self) -> Vec<(PathBuf, Diag)> {
        let mut rows = vec![];
        for i in 0..self.docs.len() {
            for d in self.all_diags(i) {
                rows.push((self.docs[i].path.clone(), d));
            }
        }
        for (p, v) in &self.run_diags {
            if !self.docs.iter().any(|d| &d.path == p) {
                rows.extend(v.iter().cloned().map(|d| (p.clone(), d)));
            }
        }
        rows.sort_by_key(|(p, d)| (d.sev as u8, p.clone(), d.line));
        rows
    }

    pub fn draw_bottom(&mut self, ctx: &egui::Context) {
        if !self.show_panel {
            self.rects[2] = egui::Rect::NOTHING;
            return;
        }
        let t = self.theme().clone();
        let rows = self.collect_problems();
        let mut open: Option<(PathBuf, usize, usize)> = None;
        let mut link: Option<Link> = None;
        let mut submit: Option<usize> = None;
        let mut close = false;
        let r = egui::TopBottomPanel::bottom("panel")
            .resizable(true)
            .default_height(230.0)
            .min_height(110.0)
            .frame(
                Frame::none()
                    .fill(t.panel)
                    .inner_margin(Margin::symmetric(10.0, 6.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(
                        &mut self.bottom,
                        Bottom::Problems,
                        format!("Problems ({})", rows.len()),
                    );
                    ui.selectable_value(&mut self.bottom, Bottom::Output, "Output");
                    ui.selectable_value(&mut self.bottom, Bottom::Terminal, "Terminal");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("✕").clicked() {
                            close = true;
                        }
                        if ui.small_button("Clear").clicked() {
                            match self.bottom {
                                Bottom::Output => {
                                    self.sessions[0].lines.clear();
                                    self.run_diags.clear();
                                }
                                Bottom::Terminal => self.sessions[1].lines.clear(),
                                Bottom::Problems => self.run_diags.clear(),
                            }
                        }
                    });
                });
                ui.separator();
                let rh = ui.text_style_height(&egui::TextStyle::Monospace) + 4.0;
                match self.bottom {
                    Bottom::Problems => {
                        if rows.is_empty() {
                            ui.label(RichText::new("No problems detected. ✔").color(t.ok));
                        }
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show_rows(ui, rh, rows.len(), |ui, range| {
                                for i in range {
                                    let (p, d) = &rows[i];
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(sev_icon(d.sev))
                                                .color(sev_color(&t, d.sev)),
                                        );
                                        let txt =
                                            format!("{}   {}:{}", d.msg, name_of(p), d.line + 1);
                                        if ui
                                            .add(
                                                Label::new(txt)
                                                    .sense(Sense::click())
                                                    .truncate(true),
                                            )
                                            .clicked()
                                        {
                                            open = Some((p.clone(), d.line, d.col));
                                        }
                                        ui.label(RichText::new(d.source).small().color(t.muted));
                                    });
                                }
                            });
                    }
                    Bottom::Output | Bottom::Terminal => {
                        let idx = if self.bottom == Bottom::Output { 0 } else { 1 };
                        let show_input = idx == 1 || self.sessions[0].running();
                        let avail = ui.available_height() - if show_input { 34.0 } else { 0.0 };
                        let s = &self.sessions[idx];
                        egui::ScrollArea::vertical()
                            .stick_to_bottom(true)
                            .auto_shrink([false, false])
                            .max_height(avail.max(40.0))
                            .show_rows(ui, rh, s.lines.len(), |ui, range| {
                                for i in range {
                                    let l = &s.lines[i];
                                    let rt = RichText::new(&l.text).monospace().color(if l.err {
                                        t.danger
                                    } else {
                                        t.text
                                    });
                                    if l.link.is_some() {
                                        let r = ui.add(
                                            Label::new(rt.underline())
                                                .sense(Sense::click())
                                                .truncate(true),
                                        );
                                        if r.hovered() {
                                            ui.ctx()
                                                .set_cursor_icon(egui::CursorIcon::PointingHand);
                                        }
                                        if r.clicked() {
                                            link = l.link.clone();
                                        }
                                    } else {
                                        ui.add(Label::new(rt).truncate(true));
                                    }
                                }
                            });
                        if show_input {
                            ui.horizontal(|ui| {
                                let prompt = if idx == 1 {
                                    format!("{} $", name_of(&self.sessions[1].cwd))
                                } else {
                                    "stdin ›".to_string()
                                };
                                ui.label(RichText::new(prompt).monospace().color(t.accent));
                                let s = &mut self.sessions[idx];
                                let r = ui.add(
                                    TextEdit::singleline(&mut s.input)
                                        .font(egui::TextStyle::Monospace)
                                        .desired_width(f32::INFINITY),
                                );
                                if r.has_focus() && !s.history.is_empty() {
                                    let (up, down) = ui.input(|i| {
                                        (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown))
                                    });
                                    if up {
                                        let n = s
                                            .hist
                                            .map_or(s.history.len() - 1, |h| h.saturating_sub(1));
                                        s.hist = Some(n);
                                        s.input = s.history[n].clone();
                                    } else if down {
                                        match s.hist {
                                            Some(h) if h + 1 < s.history.len() => {
                                                s.hist = Some(h + 1);
                                                s.input = s.history[h + 1].clone();
                                            }
                                            _ => {
                                                s.hist = None;
                                                s.input.clear();
                                            }
                                        }
                                    }
                                }
                                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                    submit = Some(idx);
                                    r.request_focus();
                                }
                            });
                        }
                    }
                }
            });
        self.rects[2] = r.response.rect;
        if close {
            self.show_panel = false;
        }
        if let Some((p, l, c)) = open {
            self.open_at(p, l, c);
        }
        match link {
            Some(Link::File { path, line, col }) => {
                self.open_at(path, line.saturating_sub(1), col.saturating_sub(1))
            }
            Some(Link::Url(u)) => ctx.open_url(egui::OpenUrl::new_tab(u)),
            None => {}
        }
        if let Some(i) = submit {
            self.submit_input(i, ctx);
        }
    }

    fn submit_input(&mut self, idx: usize, ctx: &egui::Context) {
        let line = std::mem::take(&mut self.sessions[idx].input)
            .trim()
            .to_string();
        if line.is_empty() {
            return;
        }
        let s = &mut self.sessions[idx];
        s.hist = None;
        if s.running() {
            if let Some(h) = &s.handle {
                h.send_line(&line);
            }
            s.push(format!("› {line}"), false);
            return;
        }
        if idx == 0 {
            return;
        }
        s.history.push(line.clone());
        if line == "clear" {
            s.lines.clear();
        } else if line == "cd" || line.starts_with("cd ") {
            let target = line[2..].trim();
            let home = PathBuf::from(std::env::var("HOME").unwrap_or_default());
            let p = if target.is_empty() {
                home
            } else if target.starts_with('/') {
                PathBuf::from(target)
            } else {
                s.cwd.join(target)
            };
            match p.canonicalize() {
                Ok(c) if c.is_dir() => s.cwd = c,
                _ => s.push(format!("cd: {target}: no such directory"), true),
            }
        } else {
            self.start(1, line, ctx);
        }
    }

    // ---------------- panneau latéral ----------------
    fn tree(&mut self, ui: &mut egui::Ui, dir: &Path, act: &mut Option<TreeAct>) {
        let entries = self
            .dir_cache
            .entry(dir.to_path_buf())
            .or_insert_with(|| {
                workspace::list_dir(dir.to_string_lossy().to_string()).unwrap_or_default()
            })
            .clone();
        for e in entries {
            let p = PathBuf::from(&e.path);
            let r;
            if e.is_dir {
                let open = self.expanded.contains(&p);
                r = ui.selectable_label(
                    false,
                    format!("{} {}", if open { "▾" } else { "▸" }, e.name),
                );
                if r.clicked() {
                    if open {
                        self.expanded.remove(&p);
                    } else {
                        self.expanded.insert(p.clone());
                    }
                }
                if open {
                    ui.indent(&e.path, |ui| self.tree(ui, &p, act));
                }
            } else {
                let cur = self
                    .docs
                    .get(self.active)
                    .map_or(false, |d| d.path == p.canonicalize().unwrap_or(p.clone()));
                let txt = RichText::new(format!("{} {}", if cur { "▸" } else { " " }, e.name));
                r = ui.selectable_label(cur, if cur { txt.strong() } else { txt });
                if r.clicked() {
                    *act = Some(TreeAct::Open(p.clone()));
                }
            }
            let target_dir = if e.is_dir {
                p.clone()
            } else {
                p.parent().map(|x| x.to_path_buf()).unwrap_or(p.clone())
            };
            r.context_menu(|ui| {
                if ui.button("New File…").clicked() {
                    *act = Some(TreeAct::NewFile(target_dir.clone()));
                    ui.close_menu();
                }
                if ui.button("New Folder…").clicked() {
                    *act = Some(TreeAct::NewDir(target_dir.clone()));
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Rename…").clicked() {
                    *act = Some(TreeAct::Rename(p.clone()));
                    ui.close_menu();
                }
                if ui.button("Delete…").clicked() {
                    *act = Some(TreeAct::Delete(p.clone()));
                    ui.close_menu();
                }
            });
        }
    }

    pub fn draw_side(&mut self, ctx: &egui::Context) {
        if !self.show_side {
            self.rects[1] = egui::Rect::NOTHING;
            return;
        }
        let t = self.theme().clone();
        let mut tree_act: Option<TreeAct> = None;
        let mut cmd_start: Option<String> = None;
        let mut install: Option<String> = None;
        let mut do_search = false;
        let mut open_hit: Option<(PathBuf, usize, usize)> = None;
        let mut open_diff: Option<String> = None;
        let mut checkout: Option<String> = None;
        let mut create_branch = false;
        let mut commit = false;
        let mut restore: Option<String> = None;
        let mut git_act: Option<GitAct> = None;
        let r = egui::SidePanel::left("side").resizable(true).default_width(290.0).frame(Frame::none().fill(t.panel)).show(ctx, |ui| {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.selectable_value(&mut self.side, Side::Files, "Files");
                ui.selectable_value(&mut self.side, Side::Search, "Search");
                let n = self.changes.len();
                ui.selectable_value(&mut self.side, Side::Source, if n > 0 { format!("Source ({n})") } else { "Source".into() });
                ui.selectable_value(&mut self.side, Side::Timeline, "Timeline");
            });
            ui.separator();
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.add_space(4.0);
                match self.side {
                    Side::Files => {
                        if let Some(root) = self.root.clone() {
                            ui.label(RichText::new(name_of(&root).to_uppercase()).small().color(t.muted));
                            self.tree(ui, &root, &mut tree_act);
                        } else {
                            ui.label(RichText::new("No workspace open").color(t.muted));
                            if ui.button("Open Folder…").clicked() {
                                tree_act = None;
                                self.exec(Cmd::OpenFolder, ctx);
                            }
                        }
                        if !self.tasks.is_empty() {
                            ui.add_space(12.0);
                            ui.separator();
                            ui.label(RichText::new("TASKS").small().color(t.muted));
                            for (k, label, cmd) in &self.tasks {
                                let col = match k { TaskKind::Run => t.ok, TaskKind::Test => t.info, TaskKind::Build => t.warn, TaskKind::Other => t.muted };
                                if ui.add(egui::Button::new(RichText::new(format!("▶ {label}")).color(col)).frame(false)).clicked() {
                                    cmd_start = Some(cmd.clone());
                                }
                            }
                        }
                        if !self.chains.is_empty() {
                            ui.add_space(12.0);
                            ui.separator();
                            ui.label(RichText::new("VERSIONS").small().color(t.muted));
                            let rows: Vec<_> = self.chains.iter().map(|c| (c.id.to_string(), c.language, c.ok, c.installed.clone(), c.required.clone(), c.source.clone())).collect();
                            for (id, language, ok, installed, required, source) in rows {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("●").color(if ok { t.ok } else { t.danger }));
                                    ui.label(language);
                                });
                                ui.label(RichText::new(format!("installed {}{}", installed.unwrap_or("—".into()), required.map(|r| format!(" · required {r} ({})", source.unwrap_or_default())).unwrap_or_default())).small().color(t.muted));
                                ui.horizontal(|ui| {
                                    let busy = self.installing.is_some();
                                    let v = self.versions.entry(id.clone()).or_default();
                                    ui.add(TextEdit::singleline(v).desired_width(70.0).hint_text("version"));
                                    if ui.add_enabled(!busy && !v.trim().is_empty(), egui::Button::new("Install & activate")).clicked() {
                                        install = Some(id.clone());
                                    }
                                    if self.installing.as_deref() == Some(id.as_str()) {
                                        ui.spinner();
                                    }
                                });
                            }
                            if !self.install_log.is_empty() {
                                ui.label(RichText::new(&self.install_log).monospace().small().color(t.muted));
                            }
                        }
                    }
                    Side::Search => {
                        let r = ui.add(TextEdit::singleline(&mut self.search_q).desired_width(f32::INFINITY).hint_text("Search in project…"));
                        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            do_search = true;
                        }
                        ui.horizontal(|ui| {
                            ui.toggle_value(&mut self.search_case, "Aa");
                            ui.toggle_value(&mut self.search_regex, ".*");
                            if ui.button("Search").clicked() {
                                do_search = true;
                            }
                            if self.search_busy {
                                ui.spinner();
                            }
                        });
                        ui.label(RichText::new(format!("{} result(s)", self.search_hits.len())).small().color(t.muted));
                        let root = self.root.clone().unwrap_or_default();
                        let mut last: Option<&Path> = None;
                        for h in &self.search_hits {
                            if last != Some(h.path.as_path()) {
                                ui.add_space(4.0);
                                ui.label(RichText::new(h.path.strip_prefix(&root).unwrap_or(&h.path).to_string_lossy()).strong().small());
                                last = Some(h.path.as_path());
                            }
                            if ui.add(Label::new(RichText::new(format!("{:>4}  {}", h.line + 1, h.text)).monospace().small()).sense(Sense::click()).truncate(true)).clicked() {
                                open_hit = Some((h.path.clone(), h.line, h.col));
                            }
                        }
                    }
                    Side::Source => {
                        if let Some(b) = self.branches.as_ref().map(|b| (b.current.clone(), b.branches.clone())) {
                            ui.horizontal(|ui| {
                                ui.label("Branch");
                                let mut sel = b.0.clone();
                                egui::ComboBox::from_id_source("branch").selected_text(&sel).show_ui(ui, |ui| {
                                    for n in &b.1 {
                                        ui.selectable_value(&mut sel, n.clone(), n);
                                    }
                                });
                                if sel != b.0 {
                                    checkout = Some(sel);
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.add(TextEdit::singleline(&mut self.new_branch).desired_width(140.0).hint_text("new branch"));
                                if ui.add_enabled(!self.new_branch.trim().is_empty(), egui::Button::new("＋ Create")).clicked() {
                                    create_branch = true;
                                }
                            });
                        }
                        ui.add_space(6.0);
                        ui.add(TextEdit::singleline(&mut self.commit_msg).desired_width(f32::INFINITY).hint_text("Commit message"));
                        if ui.add_enabled(!self.changes.is_empty() || self.log.is_empty(), egui::Button::new("Commit")).clicked() {
                            commit = true;
                        }
                        ui.add_space(8.0);
                        ui.label(RichText::new(format!("CHANGES ({})", self.changes.len())).small().color(t.muted));
                        for c in &self.changes {
                            let (l, col) = match c.status { "added" => ("A", t.ok), "deleted" => ("D", t.danger), _ => ("M", t.accent) };
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(l).monospace().color(col));
                                if ui.selectable_label(false, &c.path).clicked() {
                                    open_diff = Some(c.path.clone());
                                }
                            });
                        }
                        ui.add_space(8.0);
                        ui.label(RichText::new("HISTORY").small().color(t.muted));
                        for c in &self.log {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&c.id[..7]).monospace().color(t.muted));
                                ui.label(&c.label);
                                ui.label(RichText::new(sui::ago(c.timestamp)).small().color(t.muted));
                            });
                        }
                        ui.add_space(12.0);
                        ui.separator();
                        ui.label(RichText::new("GITHUB").small().color(t.muted));
                        let g = self.git.clone();
                        if !g.repo {
                            ui.label(RichText::new("Not a Git repository yet").color(t.muted));
                            if ui.button("Initialize Git (branch main)").clicked() {
                                git_act = Some(GitAct::Init);
                            }
                        } else {
                            ui.label(RichText::new(format!("branch {}  ·  remote {}", g.branch, g.remote.clone().unwrap_or_else(|| "none".into()))).small());
                            ui.horizontal(|ui| {
                                ui.add(TextEdit::singleline(&mut self.remote_input).desired_width(170.0).hint_text("git@github.com:you/repo.git"));
                                if ui.add_enabled(!self.remote_input.trim().is_empty(), egui::Button::new("Set remote")).clicked() {
                                    git_act = Some(GitAct::SetRemote(self.remote_input.trim().to_string()));
                                }
                            });
                            if !g.gitignore {
                                ui.colored_label(t.warn, "No .gitignore — secrets or node_modules could be pushed");
                                if ui.button("Create .gitignore").clicked() {
                                    git_act = Some(GitAct::Ignore);
                                }
                            }
                            ui.horizontal(|ui| {
                                if ui.add(egui::Button::new(RichText::new("Commit & Push").color(t.accent))).clicked() {
                                    git_act = Some(GitAct::CommitPush);
                                }
                                if ui.button("Push").clicked() {
                                    git_act = Some(GitAct::Push);
                                }
                                if ui.button("Pull").clicked() {
                                    git_act = Some(GitAct::Pull);
                                }
                            });
                            if g.gh && g.remote.is_none() && ui.button("Create private GitHub repo (gh) & push").clicked() {
                                git_act = Some(GitAct::CreateRepo);
                            }
                        }
                        ui.label(RichText::new("Uses your Git / GitHub CLI login. Output appears in the Output panel.").small().color(t.muted));
                    }
                    Side::Timeline => {
                        ui.label(RichText::new("FILE SNAPSHOTS (auto on every save)").small().color(t.muted));
                        if self.timeline.is_empty() {
                            ui.label(RichText::new("No snapshots yet.").color(t.muted));
                        }
                        for s in self.timeline.iter().rev() {
                            if ui.selectable_label(false, format!("{}  {}", &s.id[..7], sui::ago(s.timestamp))).clicked() {
                                restore = Some(s.id.clone());
                            }
                        }
                    }
                }
            });
        });
        self.rects[1] = r.response.rect;

        // actions différées
        match tree_act {
            Some(TreeAct::Open(p)) => self.open_file(p),
            Some(TreeAct::NewFile(d)) => self.modal = Modal::NewFile(d, String::new()),
            Some(TreeAct::NewDir(d)) => self.modal = Modal::NewDir(d, String::new()),
            Some(TreeAct::Rename(p)) => {
                let n = name_of(&p);
                self.modal = Modal::Rename(p, n)
            }
            Some(TreeAct::Delete(p)) => self.modal = Modal::Delete(p),
            None => {}
        }
        if let Some(c) = cmd_start {
            self.save_all(false);
            self.start(0, c, ctx);
        }
        if let Some(id) = install {
            self.start_install(ctx, id);
        }
        if let Some(a) = git_act {
            self.git_action(a, ctx);
        }
        if do_search {
            self.start_search(ctx);
        }
        if let Some((p, l, c)) = open_hit {
            self.open_at(p, l, c);
        }
        if let Some(rel) = open_diff {
            self.open_diff(&rel);
        }
        let Some(root) = self.root_s() else { return };
        let mut res: Result<(), String> = Ok(());
        if let Some(name) = checkout {
            res = svcs::checkout(root.clone(), name).map(|_| {
                self.dir_cache.clear();
                self.diff = None;
                for d in &mut self.docs {
                    if let Ok(t) = std::fs::read_to_string(&d.path) {
                        let mut n = crate::doc::Doc::new(d.path.clone(), &t);
                        n.cursor = n.clamp(d.cursor);
                        *d = n;
                    }
                }
            });
        }
        if create_branch {
            let n = std::mem::take(&mut self.new_branch);
            res = svcs::create_branch(root.clone(), n);
        }
        if commit {
            self.save_all(false);
            let m = if self.commit_msg.trim().is_empty() {
                "Update".to_string()
            } else {
                std::mem::take(&mut self.commit_msg)
            };
            res = svcs::commit(root.clone(), m).map(|_| ());
        }
        if let Some(id) = restore {
            if let (Ok(t), Some(d)) = (
                vcs::read_snapshot(root.clone(), id),
                self.docs.get_mut(self.active),
            ) {
                d.replace_all_text(&t);
            }
        }
        if let Err(e) = res {
            self.status = e;
        }
        self.refresh_vcs();
    }

    // ---------------- zone centrale ----------------
    pub fn draw_central(&mut self, ctx: &egui::Context) {
        let t = self.theme().clone();
        let mut switch: Option<usize> = None;
        let mut close_req: Option<usize> = None;
        egui::CentralPanel::default()
            .frame(Frame::none().fill(t.bg))
            .show(ctx, |ui| {
                Frame::none()
                    .fill(t.panel)
                    .inner_margin(Margin::symmetric(8.0, 4.0))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        egui::ScrollArea::horizontal()
                            .id_source("tabs")
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    for (i, d) in self.docs.iter().enumerate() {
                                        let dirty = if d.dirty() { " ●" } else { "" };
                                        let has_err =
                                            self.all_diags(i).iter().any(|x| x.sev == Sev::Error);
                                        let is_active = i == self.active && self.diff.is_none();
                                        let mut txt =
                                            RichText::new(format!("{}{dirty}", name_of(&d.path)));
                                        txt = if has_err {
                                            txt.color(t.danger)
                                        } else if is_active {
                                            txt.strong().color(t.text)
                                        } else {
                                            txt.color(t.muted)
                                        };
                                        let r = ui
                                            .selectable_label(is_active, txt)
                                            .on_hover_text(d.path.to_string_lossy());
                                        if is_active {
                                            ui.painter().line_segment(
                                                [
                                                    r.rect.left_bottom() + egui::vec2(0.0, 3.0),
                                                    r.rect.right_bottom() + egui::vec2(0.0, 3.0),
                                                ],
                                                egui::Stroke::new(2.5_f32, t.accent),
                                            );
                                        }
                                        if r.clicked() {
                                            switch = Some(i);
                                        }
                                        if ui.small_button("✕").clicked() {
                                            close_req = Some(i);
                                        }
                                        ui.add_space(6.0);
                                    }
                                    if let Some(d) = &self.diff {
                                        ui.label(
                                            RichText::new(format!("Δ {}", d.title)).color(t.accent),
                                        );
                                    }
                                });
                            });
                    });

                if let Some(d) = &self.diff {
                    let mut close = false;
                    ui.horizontal(|ui| {
                        if ui.button("Close diff").clicked() {
                            close = true;
                        }
                        ui.label(RichText::new("HEAD → working file").small().color(t.muted));
                    });
                    egui::ScrollArea::both()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            for r in &d.rows {
                                let (bg, sign) = match r.tag {
                                    ChangeTag::Delete => {
                                        (Color32::from_rgba_unmultiplied(248, 113, 113, 38), "-")
                                    }
                                    ChangeTag::Insert => {
                                        (Color32::from_rgba_unmultiplied(74, 222, 128, 38), "+")
                                    }
                                    ChangeTag::Equal => (Color32::TRANSPARENT, " "),
                                };
                                Frame::none().fill(bg).show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    let n = |o: Option<usize>| {
                                        o.map(|v| format!("{v:>5}")).unwrap_or("     ".into())
                                    };
                                    ui.label(
                                        RichText::new(format!(
                                            "{} {} {sign} {}",
                                            n(r.old),
                                            n(r.new),
                                            r.text
                                        ))
                                        .monospace(),
                                    );
                                });
                            }
                        });
                    if close {
                        self.diff = None;
                    }
                    return;
                }
                if self.docs.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(ui.available_height() * 0.25);
                        sui::logo(ui, 96.0, &t);
                        ui.add_space(10.0);
                        ui.label(RichText::new("Slate").size(34.0).strong());
                        ui.label(RichText::new("The intelligent IDE — 100 % Rust").color(t.muted));
                        ui.add_space(18.0);
                        for (l, c) in [
                            ("Open Folder…   ⌘O", Cmd::OpenFolder),
                            ("Quick Open…   ⌘P", Cmd::QuickOpen),
                            ("Command Palette…   ⇧⌘P", Cmd::Palette),
                        ] {
                            if ui
                                .add(egui::Button::new(sc(l)).min_size(egui::vec2(260.0, 30.0)))
                                .clicked()
                            {
                                switch = None;
                                self.exec(c, ctx);
                            }
                        }
                    });
                    return;
                }

                // fil d'Ariane
                let d = &self.docs[self.active];
                let rel = self
                    .root
                    .as_ref()
                    .and_then(|r| d.path.strip_prefix(r).ok())
                    .unwrap_or(&d.path)
                    .to_string_lossy()
                    .replace('/', "  ›  ");
                ui.label(RichText::new(format!(" {rel}")).small().color(t.muted));

                let editor_rect = ui.available_rect_before_wrap();
                self.find_overlay(ctx, editor_rect, &t);

                let diags = self.all_diags(self.active);
                let matches = std::mem::take(&mut self.find.matches);
                let cur = if self.find.open { self.find.cur } else { None };
                let (path, font) = (self.docs[self.active].path.clone(), self.settings.font);
                let token = lang::syntax_token(&path);
                let lang_id = lang::language(&path);
                let focus = std::mem::take(&mut self.focus_editor) && !self.find.focus;
                let params = editor::Params {
                    theme: &t,
                    hl: &self.hl,
                    font_size: font,
                    diags: &diags,
                    matches: if self.find.open { &matches } else { &[] },
                    cur_match: cur,
                    token: &token,
                    lang: lang_id,
                    focus,
                };
                let fix = editor::show(ui, &mut self.docs[self.active], &params);
                self.find.matches = matches;
                if let Some(f) = fix {
                    self.docs[self.active].apply_fix(&f);
                }
            });
        if let Some(i) = switch {
            self.active = i;
            self.diff = None;
            self.focus_editor = true;
            self.load_timeline();
        }
        if let Some(i) = close_req {
            if self.docs[i].dirty() {
                self.modal = Modal::CloseDirty(i);
            } else {
                self.close_tab(i);
            }
        }
    }

    fn find_overlay(&mut self, ctx: &egui::Context, rect: egui::Rect, t: &Theme) {
        if !self.find.open {
            return;
        }
        let mut step = 0i32;
        let mut close = false;
        let (mut do_replace, mut do_all) = (false, false);
        egui::Area::new("find_area".into())
            .fixed_pos(egui::pos2(
                (rect.right() - 480.0).max(rect.left() + 10.0),
                rect.top() + 6.0,
            ))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                Frame::popup(&ctx.style())
                    .inner_margin(Margin::same(8.0))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let r = ui.add(
                                TextEdit::singleline(&mut self.find.query)
                                    .desired_width(200.0)
                                    .hint_text("Find"),
                            );
                            if self.find.focus {
                                r.request_focus();
                                self.find.focus = false;
                            }
                            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                                step = if ui.input(|i| i.modifiers.shift) {
                                    -1
                                } else {
                                    1
                                };
                                r.request_focus();
                            }
                            ui.toggle_value(&mut self.find.case, "Aa")
                                .on_hover_text("Match case");
                            ui.toggle_value(&mut self.find.regex, ".*")
                                .on_hover_text("Regular expression");
                            let n = self.find.matches.len();
                            let label = if let Some(e) = &self.find.err {
                                RichText::new("invalid regex").color(t.danger)
                            } else if self.find.query.is_empty() {
                                RichText::new("")
                            } else if n == 0 {
                                RichText::new("No results").color(t.danger)
                            } else {
                                RichText::new(format!(
                                    "{}/{}",
                                    self.find.cur.map_or(0, |c| c + 1),
                                    n
                                ))
                                .color(t.muted)
                            };
                            let _ = self.find.err.as_ref();
                            ui.label(label);
                            if ui.small_button("↑").clicked() {
                                step = -1;
                            }
                            if ui.small_button("↓").clicked() {
                                step = 1;
                            }
                            if ui.small_button("✕").clicked() {
                                close = true;
                            }
                        });
                        if self.find.replace {
                            ui.horizontal(|ui| {
                                ui.add(
                                    TextEdit::singleline(&mut self.find.repl)
                                        .desired_width(200.0)
                                        .hint_text("Replace"),
                                );
                                if ui.button("Replace").clicked() {
                                    do_replace = true;
                                }
                                if ui.button("All").clicked() {
                                    do_all = true;
                                }
                            });
                        }
                    });
            });
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            close = true;
        }
        if step != 0 {
            self.find_step(step);
        }
        if do_replace {
            self.replace_current();
        }
        if do_all {
            self.replace_all();
        }
        if close {
            self.find.open = false;
            self.focus_editor = true;
        }
    }

    pub fn draw_shadows(&mut self, ctx: &egui::Context) {
        let p = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Middle,
            egui::Id::new("slate_shadows"),
        ));
        if self.rects[0] != egui::Rect::NOTHING {
            sui::shadow_below(&p, self.rects[0], 9.0, 70);
        }
        if self.show_side && self.rects[1] != egui::Rect::NOTHING {
            sui::shadow_right(&p, self.rects[1], 9.0, 70);
        }
        if self.show_panel && self.rects[2] != egui::Rect::NOTHING {
            sui::shadow_above(&p, self.rects[2], 8.0, 60);
        }
    }

    // ---------------- palette ----------------
    pub fn draw_palette(&mut self, ctx: &egui::Context) {
        let Some(mut p) = self.palette.take() else {
            return;
        };
        let t = self.theme().clone();
        let root = self.root.clone().unwrap_or_default();
        let cmds = if p.commands { self.commands() } else { vec![] };
        let mut chosen_file: Option<PathBuf> = None;
        let mut chosen_cmd: Option<Cmd> = None;
        let mut close = false;
        egui::Window::new("palette")
            .title_bar(false)
            .resizable(false)
            .anchor(Align2::CENTER_TOP, [0.0, 70.0])
            .fixed_size([580.0, 0.0])
            .frame(Frame::popup(&ctx.style()).inner_margin(Margin::same(10.0)))
            .show(ctx, |ui| {
                let before = p.query.clone();
                let r = ui.add(
                    TextEdit::singleline(&mut p.query)
                        .desired_width(f32::INFINITY)
                        .hint_text(if p.commands {
                            "Type a command…"
                        } else {
                            "Go to file…"
                        }),
                );
                r.request_focus();
                if p.query != before {
                    p.sel = 0;
                }
                let q = p.query.to_lowercase();
                let mut items: Vec<(String, String, Option<PathBuf>, Option<Cmd>)> = vec![];
                if p.commands {
                    for (l, c, h) in &cmds {
                        if subseq(&q, &l.to_lowercase()) {
                            items.push((l.clone(), sc(h), None, Some(*c)));
                        }
                    }
                } else {
                    let mut fs: Vec<(String, &PathBuf)> = p
                        .files
                        .iter()
                        .map(|f| {
                            (
                                f.strip_prefix(&root)
                                    .unwrap_or(f)
                                    .to_string_lossy()
                                    .to_string(),
                                f,
                            )
                        })
                        .filter(|(rel, _)| subseq(&q, &rel.to_lowercase()))
                        .collect();
                    fs.sort_by_key(|(rel, _)| (!rel.to_lowercase().contains(&q), rel.len()));
                    for (rel, f) in fs.into_iter().take(14) {
                        items.push((rel, String::new(), Some(f.clone()), None));
                    }
                }
                items.truncate(14);
                let (down, up, enter, esc) = ctx.input(|i| {
                    (
                        i.key_pressed(Key::ArrowDown),
                        i.key_pressed(Key::ArrowUp),
                        i.key_pressed(Key::Enter),
                        i.key_pressed(Key::Escape),
                    )
                });
                if down && p.sel + 1 < items.len() {
                    p.sel += 1;
                }
                if up && p.sel > 0 {
                    p.sel -= 1;
                }
                ui.add_space(6.0);
                for (i, (label, hint, f, c)) in items.iter().enumerate() {
                    let mut clicked = false;
                    ui.horizontal(|ui| {
                        clicked = ui.selectable_label(i == p.sel, label).clicked();
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(hint).small().color(t.muted));
                        });
                    });
                    if clicked || (enter && i == p.sel) {
                        chosen_file = f.clone();
                        chosen_cmd = *c;
                    }
                }
                if items.is_empty() {
                    ui.label(RichText::new("No matches").color(t.muted));
                }
                if esc {
                    close = true;
                }
            });
        if let Some(f) = chosen_file {
            self.open_file(f);
        } else if let Some(c) = chosen_cmd {
            self.exec(c, ctx);
        } else if !close {
            self.palette = Some(p);
        }
    }

    // ---------------- fenêtres modales ----------------
    pub fn draw_modal(&mut self, ctx: &egui::Context) {
        let m = std::mem::replace(&mut self.modal, Modal::None);
        let t = self.theme().clone();
        let win = |title: &str| {
            egui::Window::new(title.to_string())
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, [0.0, -40.0])
        };
        let esc = ctx.input(|i| i.key_pressed(Key::Escape));
        match m {
            Modal::None => {}
            Modal::GoTo(mut s) => {
                let mut keep = true;
                win("Go to line").show(ctx, |ui| {
                    ui.add(
                        TextEdit::singleline(&mut s)
                            .hint_text("line[:column]")
                            .desired_width(220.0),
                    )
                    .request_focus();
                    if ui.input(|i| i.key_pressed(Key::Enter)) {
                        let mut it = s.split(':');
                        let l: usize = it.next().and_then(|x| x.trim().parse().ok()).unwrap_or(1);
                        let c: usize = it.next().and_then(|x| x.trim().parse().ok()).unwrap_or(1);
                        if let Some(d) = self.docs.get_mut(self.active) {
                            d.goto(l.saturating_sub(1), c.saturating_sub(1));
                        }
                        self.focus_editor = true;
                        keep = false;
                    }
                    if esc {
                        keep = false;
                    }
                });
                if keep {
                    self.modal = Modal::GoTo(s);
                }
            }
            Modal::NewFile(dir, mut name) => {
                let (mut keep, mut go) = (true, false);
                win("New file").show(ctx, |ui| {
                    ui.label(format!("in {}", name_of(&dir)));
                    ui.add(
                        TextEdit::singleline(&mut name)
                            .hint_text("name.ext")
                            .desired_width(280.0),
                    )
                    .request_focus();
                    ui.horizontal(|ui| {
                        if ui.button("Create").clicked() || ui.input(|i| i.key_pressed(Key::Enter))
                        {
                            go = true;
                            keep = false;
                        }
                        if ui.button("Cancel").clicked() || esc {
                            keep = false;
                        }
                    });
                });
                if go && !name.trim().is_empty() {
                    let p = dir.join(name.trim());
                    if let Some(par) = p.parent() {
                        let _ = std::fs::create_dir_all(par);
                    }
                    match std::fs::write(&p, "") {
                        Ok(()) => {
                            self.dir_cache.clear();
                            self.expanded.insert(dir.clone());
                            self.open_file(p);
                            self.refresh_vcs();
                        }
                        Err(e) => self.status = format!("Cannot create file: {e}"),
                    }
                }
                if keep {
                    self.modal = Modal::NewFile(dir, name);
                }
            }
            Modal::NewDir(dir, mut name) => {
                let (mut keep, mut go) = (true, false);
                win("New folder").show(ctx, |ui| {
                    ui.label(format!("in {}", name_of(&dir)));
                    ui.add(
                        TextEdit::singleline(&mut name)
                            .hint_text("folder name")
                            .desired_width(280.0),
                    )
                    .request_focus();
                    ui.horizontal(|ui| {
                        if ui.button("Create").clicked() || ui.input(|i| i.key_pressed(Key::Enter))
                        {
                            go = true;
                            keep = false;
                        }
                        if ui.button("Cancel").clicked() || esc {
                            keep = false;
                        }
                    });
                });
                if go && !name.trim().is_empty() {
                    match std::fs::create_dir_all(dir.join(name.trim())) {
                        Ok(()) => {
                            self.dir_cache.clear();
                            self.expanded.insert(dir.clone());
                        }
                        Err(e) => self.status = format!("Cannot create folder: {e}"),
                    }
                }
                if keep {
                    self.modal = Modal::NewDir(dir, name);
                }
            }
            Modal::Rename(path, mut name) => {
                let (mut keep, mut go) = (true, false);
                win("Rename").show(ctx, |ui| {
                    ui.add(TextEdit::singleline(&mut name).desired_width(280.0))
                        .request_focus();
                    ui.horizontal(|ui| {
                        if ui.button("Rename").clicked() || ui.input(|i| i.key_pressed(Key::Enter))
                        {
                            go = true;
                            keep = false;
                        }
                        if ui.button("Cancel").clicked() || esc {
                            keep = false;
                        }
                    });
                });
                if go && !name.trim().is_empty() {
                    let new = path
                        .parent()
                        .map(|p| p.join(name.trim()))
                        .unwrap_or_else(|| PathBuf::from(name.trim()));
                    match std::fs::rename(&path, &new) {
                        Ok(()) => {
                            for d in &mut self.docs {
                                if d.path == path {
                                    d.path = new.clone();
                                } else if let Ok(rest) = d.path.strip_prefix(&path) {
                                    d.path = new.join(rest);
                                }
                            }
                            self.dir_cache.clear();
                            self.refresh_vcs();
                        }
                        Err(e) => self.status = format!("Rename failed: {e}"),
                    }
                }
                if keep {
                    self.modal = Modal::Rename(path, name);
                }
            }
            Modal::Delete(path) => {
                let (mut keep, mut go) = (true, false);
                win("Delete").show(ctx, |ui| {
                    ui.label(format!(
                        "Delete “{}”? This cannot be undone.",
                        name_of(&path)
                    ));
                    ui.horizontal(|ui| {
                        if ui
                            .add(egui::Button::new(RichText::new("Delete").color(t.danger)))
                            .clicked()
                        {
                            go = true;
                            keep = false;
                        }
                        if ui.button("Cancel").clicked() || esc {
                            keep = false;
                        }
                    });
                });
                if go {
                    let r = if path.is_dir() {
                        std::fs::remove_dir_all(&path)
                    } else {
                        std::fs::remove_file(&path)
                    };
                    match r {
                        Ok(()) => {
                            let idx: Vec<usize> = self
                                .docs
                                .iter()
                                .enumerate()
                                .filter(|(_, d)| d.path.starts_with(&path))
                                .map(|(i, _)| i)
                                .collect();
                            for i in idx.into_iter().rev() {
                                self.docs.remove(i);
                            }
                            self.active = self.active.min(self.docs.len().saturating_sub(1));
                            self.dir_cache.clear();
                            self.refresh_vcs();
                        }
                        Err(e) => self.status = format!("Delete failed: {e}"),
                    }
                }
                if keep {
                    self.modal = Modal::Delete(path);
                }
            }
            Modal::CloseDirty(i) => {
                if i >= self.docs.len() {
                    return;
                }
                let name = name_of(&self.docs[i].path);
                let (mut keep, mut save, mut discard) = (true, false, false);
                win("Unsaved changes").show(ctx, |ui| {
                    ui.label(format!("“{name}” has unsaved changes."));
                    ui.horizontal(|ui| {
                        if ui.button("Save").clicked() {
                            save = true;
                            keep = false;
                        }
                        if ui.button("Don't save").clicked() {
                            discard = true;
                            keep = false;
                        }
                        if ui.button("Cancel").clicked() || esc {
                            keep = false;
                        }
                    });
                });
                if save {
                    self.save_doc(i, true);
                    self.close_tab(i);
                }
                if discard {
                    self.close_tab(i);
                }
                if keep {
                    self.modal = Modal::CloseDirty(i);
                }
            }
            Modal::Shortcuts => {
                let cmds = self.commands();
                let mut keep = true;
                win("Keyboard shortcuts").show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(420.0)
                        .show(ui, |ui| {
                            egui::Grid::new("sc")
                                .num_columns(2)
                                .spacing([40.0, 4.0])
                                .show(ui, |ui| {
                                    for (l, _, h) in cmds.iter().filter(|c| !c.2.is_empty()) {
                                        ui.label(l);
                                        ui.label(RichText::new(sc(h)).monospace().color(t.accent));
                                        ui.end_row();
                                    }
                                });
                        });
                    if ui.button("Close").clicked() || esc {
                        keep = false;
                    }
                });
                if keep {
                    self.modal = Modal::Shortcuts;
                }
            }
            Modal::About => {
                let mut keep = true;
                win("About Slate").show(ctx, |ui| {
                    ui.vertical_centered(|ui| {
                        sui::logo(ui, 64.0, &t);
                        ui.label(RichText::new("Slate").size(22.0).strong());
                        ui.label(RichText::new("The intelligent IDE — written in Rust").color(t.muted));
                        ui.label(RichText::new("Virtualized editor · native diagnostics · built-in formatters · Slate VCS").small().color(t.muted));
                        if ui.button("Close").clicked() || esc { keep = false; }
                    });
                });
                if keep {
                    self.modal = Modal::About;
                }
            }
        }
    }
}
