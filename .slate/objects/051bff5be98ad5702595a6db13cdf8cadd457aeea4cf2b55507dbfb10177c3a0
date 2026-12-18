use crate::ui::{self, ACCENT, BG, DANGER, MUTED, OK, PANEL, PANEL2};
use crate::{formatter, lang, slate_vcs as svcs, toolchain, vcs, workspace};
use eframe::egui::{self, Color32, Key, RichText};
use egui_extras::syntax_highlighting::{highlight, CodeTheme};
use similar::{ChangeTag, TextDiff};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

#[derive(PartialEq, Clone, Copy)]
enum Side {
    Files,
    Source,
    Timeline,
}

struct Doc {
    path: PathBuf,
    text: String,
    saved: String,
}

struct Row {
    tag: ChangeTag,
    old: Option<usize>,
    new: Option<usize>,
    text: String,
}

struct DiffView {
    title: String,
    rows: Vec<Row>,
}

struct Palette {
    query: String,
    files: Vec<PathBuf>,
}

enum Msg {
    Install(String, Result<String, String>),
}

enum Act {
    Open(PathBuf),
    Checkout(String),
    NewBranch,
    Commit,
    Diff(String),
    Restore(String),
}

pub struct SlateApp {
    root: Option<PathBuf>,
    dir_cache: HashMap<PathBuf, Vec<workspace::Entry>>,
    expanded: HashSet<PathBuf>,
    docs: Vec<Doc>,
    active: usize,
    side: Side,
    chains: Vec<toolchain::Toolchain>,
    versions: HashMap<String, String>,
    installing: Option<String>,
    install_log: String,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    branches: Option<svcs::Branches>,
    changes: Vec<svcs::Change>,
    log: Vec<svcs::CommitInfo>,
    commit_msg: String,
    new_branch: String,
    timeline: Vec<vcs::Snapshot>,
    diff: Option<DiffView>,
    palette: Option<Palette>,
    status: String,
    theme: CodeTheme,
}

impl SlateApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        ui::apply_theme(&cc.egui_ctx);
        let (tx, rx) = channel();
        Self {
            root: None,
            dir_cache: HashMap::new(),
            expanded: HashSet::new(),
            docs: vec![],
            active: 0,
            side: Side::Files,
            chains: vec![],
            versions: HashMap::new(),
            installing: None,
            install_log: String::new(),
            tx,
            rx,
            branches: None,
            changes: vec![],
            log: vec![],
            commit_msg: String::new(),
            new_branch: String::new(),
            timeline: vec![],
            diff: None,
            palette: None,
            status: "Ouvrez un dossier pour commencer (⌘O).".into(),
            theme: CodeTheme::dark(),
        }
    }

    fn root_s(&self) -> Option<String> {
        self.root.as_ref().map(|r| r.to_string_lossy().to_string())
    }

    fn open_folder(&mut self, dir: PathBuf) {
        self.root = Some(dir);
        self.dir_cache.clear();
        self.expanded.clear();
        self.docs.clear();
        self.diff = None;
        self.active = 0;
        self.refresh_all();
    }

    fn refresh_all(&mut self) {
        if let Some(r) = self.root_s() {
            self.chains = toolchain::detect_toolchains(r);
            for c in &self.chains {
                if let Some(req) = &c.required {
                    self.versions.entry(c.id.to_string()).or_insert_with(|| req.clone());
                }
            }
        }
        self.refresh_vcs();
    }

    fn refresh_vcs(&mut self) {
        let Some(r) = self.root_s() else { return };
        self.branches = Some(svcs::branches(r.clone()));
        self.changes = svcs::changes(r.clone()).unwrap_or_default();
        self.log = svcs::log(r);
    }

    fn open_file(&mut self, path: PathBuf) {
        self.diff = None;
        if let Some(i) = self.docs.iter().position(|d| d.path == path) {
            self.active = i;
        } else {
            match workspace::read_file(path.to_string_lossy().to_string()) {
                Ok(text) => {
                    self.docs.push(Doc { path, text: text.clone(), saved: text });
                    self.active = self.docs.len() - 1;
                }
                Err(e) => {
                    self.status = format!("Lecture impossible : {e}");
                    return;
                }
            }
        }
        self.load_timeline();
    }

    fn load_timeline(&mut self) {
        self.timeline = match (self.root_s(), self.docs.get(self.active)) {
            (Some(r), Some(d)) => vcs::list_snapshots(r, d.path.to_string_lossy().to_string()),
            _ => vec![],
        };
    }

    /// ⌘S : formatage natif du langage, écriture sur disque, snapshot Slate VCS.
    fn save(&mut self) {
        let Some(root) = self.root_s() else { return };
        let Some(doc) = self.docs.get_mut(self.active) else { return };
        let p = doc.path.to_string_lossy().to_string();
        let mut note = String::new();
        match formatter::format_code(lang::language(&doc.path).to_string(), doc.text.clone(), p.clone()) {
            Ok(out) => {
                doc.text = out;
                note = " · formaté".into();
            }
            Err(e) => {
                let first = e.lines().next().unwrap_or("").chars().take(90).collect::<String>();
                if !first.is_empty() && lang::language(&doc.path) != "text" {
                    note = format!(" · non formaté ({first})");
                }
            }
        }
        match workspace::write_file(p.clone(), doc.text.clone()) {
            Ok(()) => {
                doc.saved = doc.text.clone();
                let _ = vcs::snapshot_file(root, p, doc.text.clone(), None);
                self.status = format!("Enregistré{note}");
            }
            Err(e) => self.status = format!("Écriture impossible : {e}"),
        }
        self.load_timeline();
        self.refresh_vcs();
    }

    fn open_diff(&mut self, rel: &str) {
        let (Some(root), Some(head)) = (self.root_s(), self.log.first().map(|c| c.id.clone())) else {
            self.status = "Aucun commit de référence : validez d'abord un premier commit.".into();
            return;
        };
        let original = svcs::file_at(root.clone(), head, rel.to_string()).unwrap_or_default();
        let modified = std::fs::read_to_string(Path::new(&root).join(rel)).unwrap_or_default();
        let d = TextDiff::from_lines(&original, &modified);
        let rows = d
            .iter_all_changes()
            .map(|c| Row { tag: c.tag(), old: c.old_index().map(|i| i + 1), new: c.new_index().map(|i| i + 1), text: c.value().trim_end_matches('\n').to_string() })
            .collect();
        self.diff = Some(DiffView { title: rel.to_string(), rows });
    }

    fn start_install(&mut self, ctx: &egui::Context, id: String) {
        let (Some(root), Some(v)) = (self.root_s(), self.versions.get(&id).cloned()) else { return };
        self.installing = Some(id.clone());
        self.install_log = format!("Installation de {id} {v}…\n");
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let res = toolchain::install_toolchain(root, id.clone(), v);
            let _ = tx.send(Msg::Install(id, res));
            ctx.request_repaint();
        });
    }

    fn open_palette(&mut self) {
        let Some(root) = self.root.clone() else { return };
        let ignored = ["node_modules", "target", ".git", ".next", ".slate", "dist", "out", "__pycache__"];
        let files = walkdir::WalkDir::new(&root)
            .into_iter()
            .filter_entry(|e| e.depth() == 0 || !ignored.contains(&&*e.file_name().to_string_lossy()))
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_file())
            .take(8000)
            .map(|e| e.path().to_path_buf())
            .collect();
        self.palette = Some(Palette { query: String::new(), files });
    }

    fn handle_act(&mut self, act: Act) {
        let Some(root) = self.root_s() else { return };
        let res: Result<(), String> = match act {
            Act::Open(p) => {
                self.open_file(p);
                Ok(())
            }
            Act::Checkout(name) => svcs::checkout(root.clone(), name).map(|_| {
                self.dir_cache.clear();
                self.diff = None;
                for d in &mut self.docs {
                    if let Ok(t) = std::fs::read_to_string(&d.path) {
                        d.text = t.clone();
                        d.saved = t;
                    }
                }
            }),
            Act::NewBranch => {
                let n = std::mem::take(&mut self.new_branch);
                svcs::create_branch(root.clone(), n)
            }
            Act::Commit => {
                let m = if self.commit_msg.trim().is_empty() { "Mise à jour".to_string() } else { std::mem::take(&mut self.commit_msg) };
                svcs::commit(root.clone(), m).map(|_| ())
            }
            Act::Diff(rel) => {
                self.open_diff(&rel);
                Ok(())
            }
            Act::Restore(id) => vcs::read_snapshot(root.clone(), id).map(|t| {
                if let Some(d) = self.docs.get_mut(self.active) {
                    d.text = t;
                }
            }),
        };
        if let Err(e) = res {
            self.status = e;
        }
        self.refresh_vcs();
    }

    fn tree(&mut self, ui: &mut egui::Ui, dir: &Path, act: &mut Option<Act>) {
        let entries = self
            .dir_cache
            .entry(dir.to_path_buf())
            .or_insert_with(|| workspace::list_dir(dir.to_string_lossy().to_string()).unwrap_or_default())
            .clone();
        for e in entries {
            let p = PathBuf::from(&e.path);
            if e.is_dir {
                let open = self.expanded.contains(&p);
                let label = format!("{} {}", if open { "▾" } else { "▸" }, e.name);
                if ui.selectable_label(false, label).clicked() {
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
                let current = self.docs.get(self.active).map_or(false, |d| d.path == p);
                if ui.selectable_label(current, format!("   {}", e.name)).clicked() {
                    *act = Some(Act::Open(p));
                }
            }
        }
    }
}

impl eframe::App for SlateApp {
    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        while let Ok(Msg::Install(id, res)) = self.rx.try_recv() {
            self.installing = None;
            match res {
                Ok(log) => {
                    self.install_log = format!("{id} : OK\n{}", log.lines().rev().take(8).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n"));
                    self.status = format!("{id} installé et épinglé dans le projet");
                }
                Err(e) => {
                    self.install_log = format!("{id} : ÉCHEC\n{e}");
                    self.status = format!("Échec d'installation ({id})");
                }
            }
            self.refresh_all();
        }

        let (cmd_s, cmd_p, cmd_o, cmd_w) = ctx.input(|i| {
            let c = i.modifiers.command;
            (c && i.key_pressed(Key::S), c && i.key_pressed(Key::P), c && i.key_pressed(Key::O), c && i.key_pressed(Key::W))
        });
        if cmd_s {
            self.save();
        }
        if cmd_p {
            self.open_palette();
        }
        if cmd_o {
            if let Some(d) = rfd::FileDialog::new().pick_folder() {
                self.open_folder(d);
            }
        }
        if cmd_w && !self.docs.is_empty() {
            self.docs.remove(self.active);
            self.active = self.active.min(self.docs.len().saturating_sub(1));
        }

        let mut act: Option<Act> = None;

        // ---- barre du haut
        egui::TopBottomPanel::top("top").frame(egui::Frame::none().fill(PANEL).inner_margin(egui::Margin::symmetric(12.0, 8.0))).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui::logo(ui, 26.0);
                ui.label(RichText::new("Slate").strong().size(16.0));
                ui.add_space(12.0);
                if ui.button("Ouvrir un dossier").clicked() {
                    if let Some(d) = rfd::FileDialog::new().pick_folder() {
                        self.open_folder(d);
                    }
                }
                if let Some(r) = &self.root {
                    ui.label(RichText::new(r.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()).color(MUTED));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(b) = &self.branches {
                        ui.label(RichText::new(format!("⎇ {}", b.current)).color(ACCENT));
                    }
                    ui.label(RichText::new("⌘P ouvrir · ⌘S formater+snapshot").color(MUTED).small());
                });
            });
        });

        // ---- barre d'état
        egui::TopBottomPanel::bottom("status").frame(egui::Frame::none().fill(PANEL).inner_margin(egui::Margin::symmetric(12.0, 4.0))).show(ctx, |ui| {
            ui.horizontal(|ui| {
                if let Some(d) = self.docs.get(self.active) {
                    ui.label(RichText::new(lang::language(&d.path)).color(MUTED).small());
                    ui.separator();
                }
                ui.label(RichText::new(&self.status).color(MUTED).small());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    for c in &self.chains {
                        if c.required.is_some() {
                            let col = if c.ok { OK } else { DANGER };
                            ui.label(RichText::new(format!("● {} {}", c.language.split(' ').next().unwrap_or(""), c.installed.clone().unwrap_or("—".into()))).color(col).small());
                        }
                    }
                });
            });
        });

        // ---- panneau latéral
        egui::SidePanel::left("side").default_width(300.0).frame(egui::Frame::none().fill(PANEL)).show(ctx, |ui| {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                ui.selectable_value(&mut self.side, Side::Files, "Fichiers");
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
                            self.tree(ui, &root, &mut act);
                        } else {
                            ui.label(RichText::new("Aucun workspace").color(MUTED));
                        }
                        if !self.chains.is_empty() {
                            ui.add_space(12.0);
                            ui.separator();
                            ui.label(RichText::new("VERSIONS").small().color(MUTED));
                            let ids: Vec<_> = self.chains.iter().map(|c| (c.id.to_string(), c.language, c.ok, c.installed.clone(), c.required.clone(), c.source.clone())).collect();
                            for (id, language, ok, installed, required, source) in ids {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("●").color(if ok { OK } else { DANGER }));
                                    ui.label(language);
                                });
                                ui.label(RichText::new(format!("installée {}{}", installed.unwrap_or("—".into()), required.map(|r| format!(" · requise {r} ({})", source.unwrap_or_default())).unwrap_or_default())).small().color(MUTED));
                                ui.horizontal(|ui| {
                                    let v = self.versions.entry(id.clone()).or_default();
                                    ui.add(egui::TextEdit::singleline(v).desired_width(70.0).hint_text("version"));
                                    let busy = self.installing.is_some();
                                    if ui.add_enabled(!busy && !v.trim().is_empty(), egui::Button::new("Installer & activer")).clicked() {
                                        let id2 = id.clone();
                                        self.start_install(ctx, id2);
                                    }
                                    if self.installing.as_deref() == Some(id.as_str()) {
                                        ui.spinner();
                                    }
                                });
                            }
                            if !self.install_log.is_empty() {
                                ui.add_space(6.0);
                                ui.label(RichText::new(&self.install_log).monospace().small().color(MUTED));
                            }
                        }
                    }
                    Side::Source => {
                        if let Some(b) = self.branches.as_ref().map(|b| (b.current.clone(), b.branches.clone())) {
                            ui.horizontal(|ui| {
                                ui.label("Branche");
                                let mut sel = b.0.clone();
                                egui::ComboBox::from_id_source("branch").selected_text(&sel).show_ui(ui, |ui| {
                                    for n in &b.1 {
                                        ui.selectable_value(&mut sel, n.clone(), n);
                                    }
                                });
                                if sel != b.0 {
                                    act = Some(Act::Checkout(sel));
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(&mut self.new_branch).desired_width(140.0).hint_text("nouvelle branche"));
                                if ui.add_enabled(!self.new_branch.trim().is_empty(), egui::Button::new("＋ Créer")).clicked() {
                                    act = Some(Act::NewBranch);
                                }
                            });
                        }
                        ui.add_space(6.0);
                        ui.add(egui::TextEdit::singleline(&mut self.commit_msg).desired_width(f32::INFINITY).hint_text("Message du commit"));
                        let can = !self.changes.is_empty() || self.log.is_empty();
                        if ui.add_enabled(can, egui::Button::new("Valider (commit)")).clicked() {
                            act = Some(Act::Commit);
                        }
                        ui.add_space(8.0);
                        ui.label(RichText::new(format!("CHANGEMENTS ({})", self.changes.len())).small().color(MUTED));
                        for c in &self.changes {
                            let (l, col) = match c.status {
                                "added" => ("A", OK),
                                "deleted" => ("D", DANGER),
                                _ => ("M", ACCENT),
                            };
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(l).monospace().color(col));
                                if ui.selectable_label(false, &c.path).clicked() {
                                    act = Some(Act::Diff(c.path.clone()));
                                }
                            });
                        }
                        ui.add_space(8.0);
                        ui.label(RichText::new("HISTORIQUE").small().color(MUTED));
                        for c in &self.log {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&c.id[..7]).monospace().color(MUTED));
                                ui.label(&c.label);
                                ui.label(RichText::new(ui::ago(c.timestamp)).small().color(MUTED));
                            });
                        }
                    }
                    Side::Timeline => {
                        ui.label(RichText::new("SNAPSHOTS DU FICHIER (auto à chaque ⌘S)").small().color(MUTED));
                        if self.timeline.is_empty() {
                            ui.label(RichText::new("Aucun snapshot.").color(MUTED));
                        }
                        for s in self.timeline.iter().rev() {
                            ui.horizontal(|ui| {
                                if ui.selectable_label(false, format!("{}  {}", &s.id[..7], ui::ago(s.timestamp))).clicked() {
                                    act = Some(Act::Restore(s.id.clone()));
                                }
                            });
                        }
                    }
                }
            });
        });

        // ---- zone centrale
        egui::CentralPanel::default().frame(egui::Frame::none().fill(BG)).show(ctx, |ui| {
            // onglets
            egui::Frame::none().fill(PANEL).inner_margin(egui::Margin::symmetric(8.0, 4.0)).show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    let mut close = None;
                    for (i, d) in self.docs.iter().enumerate() {
                        let name = d.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                        let dirty = if d.text != d.saved { " ●" } else { "" };
                        if ui.selectable_label(i == self.active && self.diff.is_none(), format!("{name}{dirty}")).clicked() {
                            self.active = i;
                            self.diff = None;
                        }
                        if ui.small_button("✕").clicked() {
                            close = Some(i);
                        }
                        ui.add_space(6.0);
                    }
                    if let Some(i) = close {
                        self.docs.remove(i);
                        self.active = self.active.min(self.docs.len().saturating_sub(1));
                    }
                    if let Some(d) = &self.diff {
                        ui.label(RichText::new(format!("Δ {}", d.title)).color(ACCENT));
                    }
                });
            });

            if let Some(d) = &self.diff {
                let mut close = false;
                ui.horizontal(|ui| {
                    if ui.button("Fermer le diff").clicked() {
                        close = true;
                    }
                    ui.label(RichText::new("HEAD → fichier de travail").small().color(MUTED));
                });
                egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for r in &d.rows {
                        let (bg, sign) = match r.tag {
                            ChangeTag::Delete => (Color32::from_rgba_unmultiplied(248, 113, 113, 38), "-"),
                            ChangeTag::Insert => (Color32::from_rgba_unmultiplied(74, 222, 128, 38), "+"),
                            ChangeTag::Equal => (Color32::TRANSPARENT, " "),
                        };
                        egui::Frame::none().fill(bg).show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            let n = |o: Option<usize>| o.map(|v| format!("{v:>4}")).unwrap_or("    ".into());
                            ui.label(RichText::new(format!("{} {} {sign} {}", n(r.old), n(r.new), r.text)).monospace());
                        });
                    }
                });
                if close {
                    self.diff = None;
                }
            } else if let Some(doc) = self.docs.get_mut(self.active) {
                let token = lang::syntax_token(&doc.path);
                let theme = self.theme.clone();
                let mut layouter = |ui: &egui::Ui, text: &str, wrap: f32| {
                    let mut job = highlight(ui.ctx(), &theme, text, &token);
                    job.wrap.max_width = wrap;
                    ui.fonts(|f| f.layout_job(job))
                };
                egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        let n = doc.text.split('\n').count().max(1);
                        let gutter = (1..=n).map(|i| i.to_string()).collect::<Vec<_>>().join("\n");
                        ui.allocate_ui_with_layout(egui::vec2(44.0, 0.0), egui::Layout::top_down(egui::Align::Max), |ui| {
                            ui.add_space(2.0);
                            ui.label(RichText::new(gutter).monospace().color(MUTED));
                        });
                        ui.add(
                            egui::TextEdit::multiline(&mut doc.text)
                                .code_editor()
                                .frame(false)
                                .lock_focus(true)
                                .desired_width(f32::INFINITY)
                                .layouter(&mut layouter),
                        );
                    });
                });
            } else {
                ui.centered_and_justified(|ui| {
                    ui.label(RichText::new("Ouvrez un dossier (⌘O), puis un fichier (⌘P).").color(MUTED));
                });
            }
        });

        // ---- palette de fichiers ⌘P
        let mut open_from_palette = None;
        let mut close_palette = false;
        if let Some(p) = &mut self.palette {
            egui::Window::new("Ouvrir un fichier").title_bar(false).anchor(egui::Align2::CENTER_TOP, [0.0, 80.0]).fixed_size([520.0, 0.0]).show(ctx, |ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut p.query).desired_width(f32::INFINITY).hint_text("Rechercher un fichier…"));
                r.request_focus();
                let q = p.query.to_lowercase();
                let root = self.root.clone().unwrap_or_default();
                let hits: Vec<&PathBuf> = p
                    .files
                    .iter()
                    .filter(|f| {
                        let rel = f.strip_prefix(&root).unwrap_or(f).to_string_lossy().to_lowercase();
                        let mut it = rel.chars();
                        q.chars().all(|c| it.any(|x| x == c)) // sous-séquence
                    })
                    .take(12)
                    .collect();
                for (i, f) in hits.iter().enumerate() {
                    let rel = f.strip_prefix(&root).unwrap_or(f).to_string_lossy().to_string();
                    if ui.selectable_label(i == 0, rel).clicked() {
                        open_from_palette = Some((*f).clone());
                    }
                }
                if ctx.input(|i| i.key_pressed(Key::Enter)) {
                    open_from_palette = hits.first().map(|f| (*f).clone());
                }
                if ctx.input(|i| i.key_pressed(Key::Escape)) {
                    close_palette = true;
                }
            });
        }
        if let Some(f) = open_from_palette {
            self.palette = None;
            self.open_file(f);
        } else if close_palette {
            self.palette = None;
        }

        if let Some(a) = act {
            self.handle_act(a);
        }
        let _ = PANEL2;
    }
}
