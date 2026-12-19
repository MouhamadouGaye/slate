use crate::diagnostics::{self, Diag};
use crate::doc::Doc;
use crate::highlight::Hl;
use crate::runner::{self, Handle, OutLine, RunEvent, TaskKind};
use crate::theme::{self, Theme};
use crate::{formatter, lang, search, slate_vcs as svcs, toolchain, vcs, workspace};
use eframe::egui::{self, Key, Modifiers as M};
use serde::{Deserialize, Serialize};
use similar::{ChangeTag, TextDiff};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

pub enum Msg {
    Install(String, Result<String, String>),
    Run(usize, RunEvent),
    Diags(PathBuf, u64, Vec<Diag>),
    Search(Vec<search::Hit>),
}

#[derive(PartialEq, Clone, Copy)]
pub enum Side {
    Files,
    Search,
    Source,
    Timeline,
}
#[derive(PartialEq, Clone, Copy)]
pub enum Bottom {
    Problems,
    Output,
    Terminal,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    OpenFolder,
    QuickOpen,
    Palette,
    Save,
    SaveAll,
    CloseTab,
    Undo,
    Redo,
    Find,
    Replace,
    ProjectSearch,
    GoToLine,
    ToggleComment,
    Format,
    DupLine,
    MoveUp,
    MoveDown,
    DeleteLine,
    SelectAll,
    SelectLine,
    QuickFix,
    FixAll,
    NextProblem,
    PrevProblem,
    RunFile,
    RunProject,
    RunTest,
    RunBuild,
    Stop,
    ToggleSidebar,
    TogglePanel,
    Zen,
    Zoom(i8),
    Theme(usize),
    NewTerminal,
    Shortcuts,
    About,
    AutoSave,
    FormatOnSave,
}

#[derive(Default, Clone)]
pub struct GitInfo {
    pub repo: bool,
    pub remote: Option<String>,
    pub branch: String,
    pub gh: bool,
    pub gitignore: bool,
}

pub enum GitAct {
    Init,
    SetRemote(String),
    CommitPush,
    Push,
    Pull,
    CreateRepo,
    Ignore,
}

fn shq(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

pub struct Session {
    pub lines: Vec<OutLine>,
    pub handle: Option<Handle>,
    pub input: String,
    pub history: Vec<String>,
    pub hist: Option<usize>,
    pub cwd: PathBuf,
    pub started: Option<Instant>,
}
impl Session {
    fn new(cwd: PathBuf) -> Self {
        Session {
            lines: vec![],
            handle: None,
            input: String::new(),
            history: vec![],
            hist: None,
            cwd,
            started: None,
        }
    }
    pub fn push(&mut self, text: impl Into<String>, err: bool) {
        self.lines.push(OutLine {
            text: text.into(),
            err,
            link: None,
        });
    }
    pub fn running(&self) -> bool {
        self.handle.is_some()
    }
}

#[derive(Default)]
pub struct Find {
    pub open: bool,
    pub replace: bool,
    pub query: String,
    pub repl: String,
    pub case: bool,
    pub regex: bool,
    pub matches: Vec<(usize, usize, usize)>,
    pub cur: Option<usize>,
    pub key: Option<(String, bool, bool, u64, usize)>,
    pub err: Option<String>,
    pub focus: bool,
}

pub enum Modal {
    None,
    GoTo(String),
    NewFile(PathBuf, String),
    NewDir(PathBuf, String),
    Rename(PathBuf, String),
    Delete(PathBuf),
    CloseDirty(usize),
    Shortcuts,
    About,
}

pub struct Palette {
    pub commands: bool,
    pub query: String,
    pub files: Vec<PathBuf>,
    pub sel: usize,
}

pub struct Row {
    pub tag: ChangeTag,
    pub old: Option<usize>,
    pub new: Option<usize>,
    pub text: String,
}
pub struct DiffView {
    pub title: String,
    pub rows: Vec<Row>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    pub theme: usize,
    pub font: f32,
    pub auto_save: bool,
    pub format_on_save: bool,
    pub last: Option<String>,
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: 0,
            font: 14.0,
            auto_save: false,
            format_on_save: true,
            last: None,
        }
    }
}
fn settings_path() -> PathBuf {
    PathBuf::from(
        std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .unwrap_or_else(|_| ".".into()),
    )
    .join(".config/slate/settings.json")
}

pub struct SlateApp {
    pub settings: Settings,
    pub themes: Vec<Theme>,
    pub hl: Hl,
    pub root: Option<PathBuf>,
    pub dir_cache: HashMap<PathBuf, Vec<workspace::Entry>>,
    pub expanded: HashSet<PathBuf>,
    pub docs: Vec<Doc>,
    pub active: usize,
    pub side: Side,
    pub show_side: bool,
    pub bottom: Bottom,
    pub show_panel: bool,
    pub zen: bool,
    pub chains: Vec<toolchain::Toolchain>,
    pub versions: HashMap<String, String>,
    pub installing: Option<String>,
    pub install_log: String,
    pub tx: Sender<Msg>,
    pub rx: Receiver<Msg>,
    pub branches: Option<svcs::Branches>,
    pub changes: Vec<svcs::Change>,
    pub log: Vec<svcs::CommitInfo>,
    pub commit_msg: String,
    pub new_branch: String,
    pub timeline: Vec<vcs::Snapshot>,
    pub diff: Option<DiffView>,
    pub find: Find,
    pub palette: Option<Palette>,
    pub modal: Modal,
    pub sessions: [Session; 2],
    pub run_diags: HashMap<PathBuf, Vec<Diag>>,
    pub search_q: String,
    pub search_case: bool,
    pub search_regex: bool,
    pub search_hits: Vec<search::Hit>,
    pub search_busy: bool,
    pub tasks: Vec<(TaskKind, String, String)>,
    pub status: String,
    pub focus_editor: bool,
    pub last_check: Instant,
    pub rects: [egui::Rect; 3],
    pub git: GitInfo,
    pub remote_input: String,
    pub gh_available: Option<bool>,
    pub last_title: String,
}

pub fn ext_of(p: &Path) -> String {
    p.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase()
}
fn analyzable(ext: &str) -> bool {
    matches!(
        ext,
        "rs" | "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "py" | "java" | "css" | "html" | "htm"
    )
}

impl SlateApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let settings: Settings = std::fs::read_to_string(settings_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let mut app = Self::with_context(&cc.egui_ctx, settings.clone());
        if let Some(l) = settings
            .last
            .as_ref()
            .map(PathBuf::from)
            .filter(|p| p.is_dir())
        {
            app.open_folder(l);
        }
        app
    }

    pub fn with_context(ctx: &egui::Context, settings: Settings) -> Self {
        let themes = theme::all();
        let ti = settings.theme.min(themes.len() - 1);
        theme::apply(ctx, &themes[ti]);
        let (tx, rx) = channel();
        let home = PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into()));
        let app = SlateApp {
            settings: settings.clone(),
            themes,
            hl: Hl::new(),
            root: None,
            dir_cache: HashMap::new(),
            expanded: HashSet::new(),
            docs: vec![],
            active: 0,
            side: Side::Files,
            show_side: true,
            bottom: Bottom::Problems,
            show_panel: false,
            zen: false,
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
            find: Find::default(),
            palette: None,
            modal: Modal::None,
            sessions: [Session::new(home.clone()), Session::new(home)],
            run_diags: HashMap::new(),
            search_q: String::new(),
            search_case: false,
            search_regex: false,
            search_hits: vec![],
            search_busy: false,
            tasks: vec![],
            status: "Open a folder to start (⌘O).".into(),
            focus_editor: false,
            last_check: Instant::now(),
            rects: [egui::Rect::NOTHING; 3],
            git: GitInfo::default(),
            remote_input: String::new(),
            gh_available: None,
            last_title: String::new(),
        };
        app
    }

    pub fn theme(&self) -> &Theme {
        &self.themes[self.settings.theme.min(self.themes.len() - 1)]
    }
    pub fn save_settings(&self) {
        let p = settings_path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(p, serde_json::to_string_pretty(&self.settings).unwrap());
    }
    pub fn root_s(&self) -> Option<String> {
        self.root.as_ref().map(|r| r.to_string_lossy().to_string())
    }

    // ---------------- workspace ----------------
    pub fn open_folder(&mut self, dir: PathBuf) {
        let dir = dir.canonicalize().unwrap_or(dir);
        self.settings.last = Some(dir.to_string_lossy().to_string());
        self.save_settings();
        for s in &mut self.sessions {
            s.cwd = dir.clone();
        }
        self.root = Some(dir);
        self.dir_cache.clear();
        self.expanded.clear();
        self.docs.clear();
        self.diff = None;
        self.active = 0;
        self.run_diags.clear();
        self.refresh_all();
    }

    pub fn refresh_all(&mut self) {
        if let Some(r) = self.root_s() {
            self.chains = toolchain::detect_toolchains(r);
            for c in &self.chains {
                if let Some(req) = &c.required {
                    self.versions
                        .entry(c.id.to_string())
                        .or_insert_with(|| req.clone());
                }
            }
        }
        if let Some(r) = &self.root {
            self.tasks = runner::tasks(r);
        }
        self.refresh_git();
        self.refresh_vcs();
    }

    pub fn refresh_git(&mut self) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .args(args)
                .current_dir(&root)
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        };
        let repo = git(&["rev-parse", "--is-inside-work-tree"]).as_deref() == Some("true");
        let gh = *self.gh_available.get_or_insert_with(|| runner::have("gh"));
        self.git = GitInfo {
            repo,
            remote: if repo {
                git(&["remote", "get-url", "origin"]).filter(|s| !s.is_empty())
            } else {
                None
            },
            branch: if repo {
                git(&["branch", "--show-current"]).unwrap_or_default()
            } else {
                String::new()
            },
            gh,
            gitignore: root.join(".gitignore").exists(),
        };
    }

    pub fn git_action(&mut self, act: GitAct, ctx: &egui::Context) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let msg = if self.commit_msg.trim().is_empty() {
            "Update from Slate".to_string()
        } else {
            self.commit_msg.trim().to_string()
        };
        let ignore_text = std::fs::read_to_string(root.join(".gitignore")).unwrap_or_default();
        let guard = |app: &mut SlateApp| -> bool {
            // garde-fou : ne jamais pousser un .env non ignoré
            if root.join(".env").exists()
                && !ignore_text.lines().any(|l| l.trim().starts_with(".env"))
            {
                app.status = "Blocked: a .env file exists but is not in .gitignore — create the .gitignore first".into();
                return false;
            }
            true
        };
        let cmd = match act {
            GitAct::Init => "git init -b main".to_string(),
            GitAct::SetRemote(url) => format!(
                "git remote add origin {u} 2>/dev/null || git remote set-url origin {u}",
                u = shq(&url)
            ),
            GitAct::CommitPush => {
                if self.git.remote.is_none() {
                    self.status = "Set a GitHub remote first".into();
                    return;
                }
                if !guard(self) {
                    return;
                }
                format!("git add -A && (git diff --cached --quiet || git commit -m {}) && git push -u origin HEAD", shq(&msg))
            }
            GitAct::Push => "git push -u origin HEAD".to_string(),
            GitAct::Pull => "git pull --rebase".to_string(),
            GitAct::CreateRepo => {
                if !guard(self) {
                    return;
                }
                let name = root
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "project".into());
                format!("git add -A && (git diff --cached --quiet || git commit -m {}) ; gh repo create {} --private --source . --remote origin --push", shq(&msg), shq(&name))
            }
            GitAct::Ignore => {
                let body = ".DS_Store\nnode_modules/\ntarget/\n.next/\nout/\ndist/\n.venv/\n__pycache__/\n*.pyc\n.slate/\n.env\n.env.*\n";
                match std::fs::write(root.join(".gitignore"), body) {
                    Ok(()) => self.status = ".gitignore created".into(),
                    Err(e) => self.status = format!("Cannot write .gitignore: {e}"),
                }
                self.refresh_git();
                self.dir_cache.clear();
                return;
            }
        };
        self.commit_msg.clear();
        self.save_all(false);
        self.start(0, cmd, ctx);
    }

    pub fn refresh_vcs(&mut self) {
        let Some(r) = self.root_s() else { return };
        self.branches = Some(svcs::branches(r.clone()));
        self.changes = svcs::changes(r.clone()).unwrap_or_default();
        self.log = svcs::log(r);
    }

    pub fn open_file(&mut self, path: PathBuf) {
        let path = path.canonicalize().unwrap_or(path);
        self.diff = None;
        if let Some(i) = self.docs.iter().position(|d| d.path == path) {
            self.active = i;
        } else {
            match std::fs::read(&path) {
                Ok(bytes) => {
                    let text = String::from_utf8_lossy(&bytes).to_string();
                    let mut d = Doc::new(path.clone(), &text);
                    d.mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
                    self.docs.push(d);
                    self.active = self.docs.len() - 1;
                }
                Err(e) => {
                    self.status = format!("Cannot read file: {e}");
                    return;
                }
            }
        }
        self.focus_editor = true;
        self.load_timeline();
    }

    pub fn open_at(&mut self, path: PathBuf, line: usize, col: usize) {
        self.open_file(path);
        if let Some(d) = self.docs.get_mut(self.active) {
            d.goto(line, col);
        }
    }

    pub fn load_timeline(&mut self) {
        self.timeline = match (self.root_s(), self.docs.get(self.active)) {
            (Some(r), Some(d)) => vcs::list_snapshots(r, d.path.to_string_lossy().to_string()),
            _ => vec![],
        };
    }

    pub fn close_tab(&mut self, i: usize) {
        if i < self.docs.len() {
            self.docs.remove(i);
            self.active = self.active.min(self.docs.len().saturating_sub(1));
            self.load_timeline();
        }
    }

    // ---------------- sauvegarde & formatage ----------------
    pub fn format_doc(&mut self, i: usize) -> bool {
        let d = &mut self.docs[i];
        let language = lang::language(&d.path);
        if language == "text" || d.lines.len() > 200_000 {
            return false;
        }
        match formatter::format_code(
            language.to_string(),
            d.text(),
            d.path.to_string_lossy().to_string(),
        ) {
            Ok(out) if !out.trim().is_empty() => {
                d.replace_all_text(&out);
                true
            }
            Ok(_) => false,
            Err(e) => {
                self.status = format!(
                    "Not formatted: {}",
                    e.lines()
                        .next()
                        .unwrap_or("")
                        .chars()
                        .take(100)
                        .collect::<String>()
                );
                false
            }
        }
    }

    pub fn save_doc(&mut self, i: usize, fmt: bool) {
        if i >= self.docs.len() {
            return;
        }
        let formatted = fmt && self.settings.format_on_save && self.format_doc(i);
        let root = self.root_s();
        let d = &mut self.docs[i];
        let text = d.text();
        match std::fs::write(&d.path, &text) {
            Ok(()) => {
                d.saved_version = d.version;
                d.mtime = std::fs::metadata(&d.path).and_then(|m| m.modified()).ok();
                if let Some(r) = root {
                    let _ = vcs::snapshot_file(r, d.path.to_string_lossy().to_string(), text, None);
                }
                self.status = format!("Saved{}", if formatted { " · formatted" } else { "" });
            }
            Err(e) => self.status = format!("Cannot write file: {e}"),
        }
        if i == self.active {
            self.load_timeline();
        }
        self.refresh_vcs();
    }

    pub fn save_all(&mut self, fmt: bool) {
        for i in 0..self.docs.len() {
            if self.docs[i].dirty() {
                self.save_doc(i, fmt);
            }
        }
    }

    // ---------------- diagnostics ----------------
    pub fn all_diags(&self, i: usize) -> Vec<Diag> {
        let Some(d) = self.docs.get(i) else {
            return vec![];
        };
        let mut v = d.diags.clone();
        if let Some(r) = self.run_diags.get(&d.path) {
            v.extend(r.iter().cloned());
        }
        v.sort_by_key(|x| (x.line, x.col));
        v
    }

    fn schedule_analysis(&mut self, ctx: &egui::Context) {
        for d in &mut self.docs {
            let ext = ext_of(&d.path);
            if d.diag_off || d.diag_busy || d.diag_version == d.version {
                continue;
            }
            if !analyzable(&ext) {
                d.diag_version = d.version;
                continue;
            }
            let wait = Duration::from_millis(350);
            let el = d.last_edit.elapsed();
            if el < wait && d.diag_version != u64::MAX {
                ctx.request_repaint_after(wait - el);
                continue;
            }
            d.diag_busy = true;
            let (text, ver, path, tx, ctx2) = (
                d.text(),
                d.version,
                d.path.clone(),
                self.tx.clone(),
                ctx.clone(),
            );
            std::thread::spawn(move || {
                let ds = diagnostics::analyze(&ext, &text);
                let _ = tx.send(Msg::Diags(path, ver, ds));
                ctx2.request_repaint();
            });
        }
    }

    pub fn quick_fix(&mut self) {
        let ds = self.all_diags(self.active);
        let Some(d) = self.docs.get_mut(self.active) else {
            return;
        };
        let (l, c) = d.cursor;
        let best = ds
            .iter()
            .filter(|x| x.line == l && x.fix.is_some())
            .min_by_key(|x| {
                if c >= x.col && c <= x.end_col {
                    0
                } else {
                    1 + x.col.abs_diff(c)
                }
            });
        match best.and_then(|x| x.fix.clone()) {
            Some(f) => {
                d.apply_fix(&f);
                self.status = f.title;
            }
            None => self.status = "No quick fix on this line".into(),
        }
    }

    pub fn fix_all(&mut self) {
        let Some(d) = self.docs.get_mut(self.active) else {
            return;
        };
        let mut fixes: Vec<_> = d.diags.iter().filter_map(|x| x.fix.clone()).collect();
        fixes.sort_by_key(|f| std::cmp::Reverse((f.line, f.col)));
        fixes.dedup_by_key(|f| (f.line, f.col));
        let n = fixes.len();
        d.begin_group();
        for f in &fixes {
            d.edit((f.line, f.col), (f.line, f.end_col), &f.text);
        }
        d.end_group();
        self.status = format!("{n} fix(es) applied");
    }

    pub fn jump_problem(&mut self, forward: bool) {
        let ds = self.all_diags(self.active);
        let Some(d) = self.docs.get_mut(self.active) else {
            return;
        };
        if ds.is_empty() {
            self.status = "No problems in this file".into();
            return;
        }
        let cur = d.cursor;
        let pick = if forward {
            ds.iter().find(|x| (x.line, x.col) > cur).or(ds.first())
        } else {
            ds.iter()
                .rev()
                .find(|x| (x.line, x.col) < cur)
                .or(ds.last())
        };
        if let Some(x) = pick {
            let (l, c) = (x.line, x.col);
            d.goto(l, c);
            self.status = x.msg.clone();
        }
    }

    // ---------------- recherche dans le fichier ----------------
    pub fn find_refresh(&mut self) {
        if !self.find.open || self.docs.is_empty() {
            return;
        }
        let d = &self.docs[self.active];
        let key = (
            self.find.query.clone(),
            self.find.case,
            self.find.regex,
            d.version,
            self.active,
        );
        if self.find.key.as_ref() == Some(&key) {
            return;
        }
        let q_changed = self.find.key.as_ref().map_or(true, |k| {
            k.0 != key.0 || k.1 != key.1 || k.2 != key.2 || k.4 != key.4
        });
        self.find.key = Some(key);
        self.find.err = None;
        self.find.matches.clear();
        if self.find.query.is_empty() {
            self.find.cur = None;
            return;
        }
        match search::build(&self.find.query, self.find.case, self.find.regex) {
            Ok(re) => {
                self.find.matches = search::find_in_lines(&d.lines, &re);
                if q_changed {
                    let c = d.cursor;
                    self.find.cur = if self.find.matches.is_empty() {
                        None
                    } else {
                        Some(
                            self.find
                                .matches
                                .iter()
                                .position(|m| (m.0, m.1) >= c)
                                .unwrap_or(0),
                        )
                    };
                } else {
                    self.find.cur = self.find.cur.filter(|i| *i < self.find.matches.len());
                }
            }
            Err(e) => self.find.err = Some(e),
        }
    }

    pub fn select_match(&mut self, idx: usize) {
        let Some(m) = self.find.matches.get(idx).copied() else {
            return;
        };
        self.find.cur = Some(idx);
        if let Some(d) = self.docs.get_mut(self.active) {
            d.anchor = Some((m.0, m.1));
            d.cursor = (m.0, m.2);
            if (m.0 as f64) < d.scroll_line - 2.0 || (m.0 as f64) > d.scroll_line + 40.0 {
                d.scroll_line = (m.0 as f64 - 10.0).max(0.0);
            }
            d.reveal = true;
        }
    }

    pub fn find_step(&mut self, dir: i32) {
        self.find_refresh();
        let n = self.find.matches.len();
        if n == 0 {
            return;
        }
        let i = match self.find.cur {
            Some(c) => (c as i32 + dir).rem_euclid(n as i32) as usize,
            None => 0,
        };
        self.select_match(i);
    }

    fn replacement_for(&self, matched: &str) -> String {
        if self.find.regex {
            if let Ok(re) = search::build(&self.find.query, self.find.case, true) {
                return re.replace(matched, self.find.repl.as_str()).to_string();
            }
        }
        self.find.repl.clone()
    }

    pub fn replace_current(&mut self) {
        self.find_refresh();
        let Some(i) = self.find.cur else { return };
        let Some(m) = self.find.matches.get(i).copied() else {
            return;
        };
        let matched = self.docs[self.active].text_range((m.0, m.1), (m.0, m.2));
        let rep = self.replacement_for(&matched);
        let d = &mut self.docs[self.active];
        let end = d.edit((m.0, m.1), (m.0, m.2), &rep);
        d.cursor = end;
        d.anchor = None;
        self.find.key = None;
        self.find_refresh();
        self.find_step(0);
    }

    pub fn replace_all(&mut self) {
        self.find_refresh();
        let ms = self.find.matches.clone();
        if ms.is_empty() {
            return;
        }
        let reps: Vec<String> = ms
            .iter()
            .map(|m| {
                self.replacement_for(&self.docs[self.active].text_range((m.0, m.1), (m.0, m.2)))
            })
            .collect();
        let d = &mut self.docs[self.active];
        d.begin_group();
        for (m, r) in ms.iter().zip(reps.iter()).rev() {
            d.edit((m.0, m.1), (m.0, m.2), r);
        }
        d.end_group();
        self.status = format!("{} replacement(s)", ms.len());
        self.find.key = None;
    }

    // ---------------- exécution ----------------
    pub fn start(&mut self, sess: usize, cmd: String, ctx: &egui::Context) {
        let cwd = if sess == 1 {
            Some(self.sessions[1].cwd.clone())
        } else {
            self.root.clone()
        };
        let Some(cwd) = cwd else {
            self.status = "Open a folder first".into();
            return;
        };
        if let Some(h) = self.sessions[sess].handle.take() {
            h.kill();
        }
        if sess == 0 {
            self.sessions[0].lines.clear();
            self.run_diags.clear();
        }
        self.sessions[sess].push(format!("$ {cmd}"), false);
        self.sessions[sess].started = Some(Instant::now());
        match runner::spawn(sess, &cmd, &cwd, self.tx.clone(), ctx.clone()) {
            Ok(h) => self.sessions[sess].handle = Some(h),
            Err(e) => self.sessions[sess].push(e, true),
        }
        self.bottom = if sess == 0 {
            Bottom::Output
        } else {
            Bottom::Terminal
        };
        self.show_panel = true;
    }

    pub fn run_task(&mut self, kind: TaskKind, ctx: &egui::Context) {
        let Some(root) = self.root.clone() else {
            self.status = "Open a folder first".into();
            return;
        };
        self.save_all(false);
        match runner::first_task(&root, kind) {
            Some(c) => self.start(0, c, ctx),
            None => self.status = "No matching task found in this project".into(),
        }
    }

    pub fn run_file(&mut self, ctx: &egui::Context) {
        let (Some(root), Some(d)) = (self.root.clone(), self.docs.get(self.active)) else {
            self.status = "Open a folder and a file first".into();
            return;
        };
        let path = d.path.clone();
        self.save_all(false);
        match runner::file_cmd(&path, &root) {
            Ok(c) => self.start(0, c, ctx),
            Err(e) => self.status = e,
        }
    }

    fn on_run(&mut self, id: usize, ev: RunEvent) {
        match ev {
            RunEvent::Line(l) => {
                let s = &mut self.sessions[id];
                s.lines.push(l);
                if s.lines.len() > 60_000 {
                    s.lines.drain(0..10_000);
                }
            }
            RunEvent::Diag(p, d) => {
                let p = p.canonicalize().unwrap_or(p);
                self.run_diags.entry(p).or_default().push(d);
            }
            RunEvent::Done { code, secs } => {
                let s = &mut self.sessions[id];
                s.handle = None;
                let ok = code == Some(0);
                s.push(
                    format!(
                        "{} exit {} · {:.1}s",
                        if ok { "✔" } else { "✘" },
                        code.map(|c| c.to_string()).unwrap_or("signal".into()),
                        secs
                    ),
                    !ok,
                );
                if id == 0 {
                    self.refresh_git();
                    let n: usize = self.run_diags.values().map(|v| v.len()).sum();
                    self.status = if ok {
                        format!("Run finished in {secs:.1}s")
                    } else {
                        format!("Run failed ({n} problem(s) found)")
                    };
                    if !ok && n > 0 {
                        self.bottom = Bottom::Problems;
                    }
                }
            }
        }
    }

    fn pump(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Install(id, res) => {
                    self.installing = None;
                    match res {
                        Ok(log) => {
                            self.install_log = format!(
                                "{id}: OK\n{}",
                                log.lines()
                                    .rev()
                                    .take(6)
                                    .collect::<Vec<_>>()
                                    .into_iter()
                                    .rev()
                                    .collect::<Vec<_>>()
                                    .join("\n")
                            );
                            self.status = format!("{id} installed and pinned in the project");
                        }
                        Err(e) => {
                            self.install_log = format!(
                                "{id}: FAILED\n{}",
                                e.lines()
                                    .rev()
                                    .take(8)
                                    .collect::<Vec<_>>()
                                    .into_iter()
                                    .rev()
                                    .collect::<Vec<_>>()
                                    .join("\n")
                            );
                            self.status = format!("Install failed ({id})");
                        }
                    }
                    self.refresh_all();
                }
                Msg::Run(id, ev) => self.on_run(id, ev),
                Msg::Diags(path, ver, ds) => {
                    if let Some(d) = self.docs.iter_mut().find(|d| d.path == path) {
                        d.diag_busy = false;
                        d.diag_version = ver;
                        d.diags = ds;
                    }
                }
                Msg::Search(h) => {
                    self.search_hits = h;
                    self.search_busy = false;
                }
            }
        }
    }

    pub fn start_search(&mut self, ctx: &egui::Context) {
        let Some(root) = self.root.clone() else {
            return;
        };
        if self.search_q.is_empty() {
            return;
        }
        match search::build(&self.search_q, self.search_case, self.search_regex) {
            Ok(re) => {
                self.search_busy = true;
                let (tx, ctx) = (self.tx.clone(), ctx.clone());
                std::thread::spawn(move || {
                    let _ = tx.send(Msg::Search(search::project(&root, &re)));
                    ctx.request_repaint();
                });
            }
            Err(e) => self.status = format!("Invalid pattern: {e}"),
        }
    }

    pub fn start_install(&mut self, ctx: &egui::Context, id: String) {
        let (Some(root), Some(v)) = (self.root_s(), self.versions.get(&id).cloned()) else {
            return;
        };
        self.installing = Some(id.clone());
        self.install_log = format!("Installing {id} {v}…");
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let res = toolchain::install_toolchain(root, id.clone(), v);
            let _ = tx.send(Msg::Install(id, res));
            ctx.request_repaint();
        });
    }

    pub fn open_diff(&mut self, rel: &str) {
        let (Some(root), Some(head)) = (self.root_s(), self.log.first().map(|c| c.id.clone()))
        else {
            self.status = "No reference commit yet: make a first commit.".into();
            return;
        };
        let original = svcs::file_at(root.clone(), head, rel.to_string()).unwrap_or_default();
        let modified = std::fs::read_to_string(Path::new(&root).join(rel)).unwrap_or_default();
        let rows = TextDiff::from_lines(&original, &modified)
            .iter_all_changes()
            .map(|c| Row {
                tag: c.tag(),
                old: c.old_index().map(|i| i + 1),
                new: c.new_index().map(|i| i + 1),
                text: c.value().trim_end_matches('\n').to_string(),
            })
            .collect();
        self.diff = Some(DiffView {
            title: rel.to_string(),
            rows,
        });
    }

    pub fn open_palette(&mut self, commands: bool) {
        let mut files = vec![];
        if !commands {
            if let Some(root) = &self.root {
                let ignored = [
                    "node_modules",
                    "target",
                    ".git",
                    ".next",
                    ".slate",
                    "dist",
                    "out",
                    "__pycache__",
                ];
                files = walkdir::WalkDir::new(root)
                    .into_iter()
                    .filter_entry(|e| {
                        e.depth() == 0 || !ignored.contains(&&*e.file_name().to_string_lossy())
                    })
                    .filter_map(|e| e.ok())
                    .filter(|e| e.file_type().is_file())
                    .take(20_000)
                    .map(|e| e.path().to_path_buf())
                    .collect();
            }
        }
        self.palette = Some(Palette {
            commands,
            query: String::new(),
            files,
            sel: 0,
        });
    }

    // ---------------- commandes ----------------
    pub fn exec(&mut self, cmd: Cmd, ctx: &egui::Context) {
        let has_doc = !self.docs.is_empty();
        let lang_id = self
            .docs
            .get(self.active)
            .map(|d| lang::language(&d.path))
            .unwrap_or("text");
        match cmd {
            Cmd::OpenFolder => {
                if let Some(d) = rfd::FileDialog::new().pick_folder() {
                    self.open_folder(d);
                }
            }
            Cmd::QuickOpen => self.open_palette(false),
            Cmd::Palette => self.open_palette(true),
            Cmd::Save => self.save_doc(self.active, true),
            Cmd::SaveAll => self.save_all(true),
            Cmd::CloseTab => {
                if has_doc {
                    if self.docs[self.active].dirty() {
                        self.modal = Modal::CloseDirty(self.active);
                    } else {
                        self.close_tab(self.active);
                    }
                }
            }
            Cmd::Undo => {
                if let Some(d) = self.docs.get_mut(self.active) {
                    d.undo();
                }
            }
            Cmd::Redo => {
                if let Some(d) = self.docs.get_mut(self.active) {
                    d.redo();
                }
            }
            Cmd::Find | Cmd::Replace => {
                self.find.open = true;
                self.find.replace = cmd == Cmd::Replace;
                self.find.focus = true;
                if let Some(s) = self
                    .docs
                    .get(self.active)
                    .and_then(|d| d.selected_text())
                    .filter(|s| !s.contains('\n'))
                {
                    self.find.query = s;
                }
                self.find.key = None;
            }
            Cmd::ProjectSearch => {
                self.side = Side::Search;
                self.show_side = true;
            }
            Cmd::GoToLine => self.modal = Modal::GoTo(String::new()),
            Cmd::ToggleComment => {
                if let Some(d) = self.docs.get_mut(self.active) {
                    d.toggle_comment(lang_id);
                }
            }
            Cmd::Format => {
                if has_doc {
                    let ok = self.format_doc(self.active);
                    if ok {
                        self.status = "Document formatted".into();
                    }
                }
            }
            Cmd::DupLine => self
                .docs
                .get_mut(self.active)
                .map(|d| d.duplicate_line())
                .unwrap_or(()),
            Cmd::MoveUp => self
                .docs
                .get_mut(self.active)
                .map(|d| d.move_lines(false))
                .unwrap_or(()),
            Cmd::MoveDown => self
                .docs
                .get_mut(self.active)
                .map(|d| d.move_lines(true))
                .unwrap_or(()),
            Cmd::DeleteLine => self
                .docs
                .get_mut(self.active)
                .map(|d| d.delete_line())
                .unwrap_or(()),
            Cmd::SelectAll => self
                .docs
                .get_mut(self.active)
                .map(|d| d.select_all())
                .unwrap_or(()),
            Cmd::SelectLine => self
                .docs
                .get_mut(self.active)
                .map(|d| d.select_line())
                .unwrap_or(()),
            Cmd::QuickFix => self.quick_fix(),
            Cmd::FixAll => self.fix_all(),
            Cmd::NextProblem => self.jump_problem(true),
            Cmd::PrevProblem => self.jump_problem(false),
            Cmd::RunFile => self.run_file(ctx),
            Cmd::RunProject => self.run_task(TaskKind::Run, ctx),
            Cmd::RunTest => self.run_task(TaskKind::Test, ctx),
            Cmd::RunBuild => self.run_task(TaskKind::Build, ctx),
            Cmd::Stop => {
                if let Some(h) = &self.sessions[0].handle {
                    h.kill();
                    self.status = "Stopped".into();
                }
            }
            Cmd::ToggleSidebar => self.show_side = !self.show_side,
            Cmd::TogglePanel => self.show_panel = !self.show_panel,
            Cmd::Zen => {
                self.zen = !self.zen;
                self.show_side = !self.zen;
                self.show_panel = !self.zen && self.show_panel;
            }
            Cmd::Zoom(d) => {
                self.settings.font = if d == 0 {
                    14.0
                } else {
                    (self.settings.font + d as f32).clamp(9.0, 32.0)
                };
                self.save_settings();
            }
            Cmd::Theme(i) => {
                self.settings.theme = i.min(self.themes.len() - 1);
                theme::apply(ctx, &self.themes[self.settings.theme]);
                self.save_settings();
            }
            Cmd::NewTerminal => {
                self.bottom = Bottom::Terminal;
                self.show_panel = true;
            }
            Cmd::Shortcuts => self.modal = Modal::Shortcuts,
            Cmd::About => self.modal = Modal::About,
            Cmd::AutoSave => {
                self.settings.auto_save = !self.settings.auto_save;
                self.save_settings();
            }
            Cmd::FormatOnSave => {
                self.settings.format_on_save = !self.settings.format_on_save;
                self.save_settings();
            }
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) -> Vec<Cmd> {
        let mut out = vec![];
        ctx.input_mut(|i| {
            let mut hit = |m: M, k: Key, c: Cmd| {
                if i.consume_key(m, k) {
                    out.push(c);
                }
            };
            let (cs, ca, as_) = (
                M::COMMAND | M::SHIFT,
                M::COMMAND | M::ALT,
                M::ALT | M::SHIFT,
            );
            hit(cs, Key::P, Cmd::Palette);
            hit(cs, Key::S, Cmd::SaveAll);
            hit(cs, Key::F, Cmd::ProjectSearch);
            hit(cs, Key::D, Cmd::DupLine);
            hit(cs, Key::K, Cmd::DeleteLine);
            hit(cs, Key::Period, Cmd::FixAll);
            hit(ca, Key::F, Cmd::Replace);
            hit(as_, Key::F, Cmd::Format);
            hit(M::ALT, Key::ArrowUp, Cmd::MoveUp);
            hit(M::ALT, Key::ArrowDown, Cmd::MoveDown);
            hit(M::COMMAND, Key::O, Cmd::OpenFolder);
            hit(M::COMMAND, Key::P, Cmd::QuickOpen);
            hit(M::COMMAND, Key::S, Cmd::Save);
            hit(M::COMMAND, Key::W, Cmd::CloseTab);
            hit(M::COMMAND, Key::F, Cmd::Find);
            hit(M::COMMAND, Key::G, Cmd::GoToLine);
            hit(M::COMMAND, Key::L, Cmd::SelectLine);
            hit(M::COMMAND, Key::B, Cmd::ToggleSidebar);
            hit(M::COMMAND, Key::J, Cmd::TogglePanel);
            hit(M::COMMAND, Key::Slash, Cmd::ToggleComment);
            hit(M::COMMAND, Key::Period, Cmd::QuickFix);
            hit(M::COMMAND, Key::Backtick, Cmd::NewTerminal);
            hit(M::COMMAND, Key::Equals, Cmd::Zoom(1));
            hit(M::COMMAND, Key::Minus, Cmd::Zoom(-1));
            hit(M::COMMAND, Key::Num0, Cmd::Zoom(0));
            hit(M::COMMAND, Key::Enter, Cmd::RunFile);
            hit(M::NONE, Key::F5, Cmd::RunFile);
            hit(M::SHIFT, Key::F5, Cmd::Stop);
            hit(M::NONE, Key::F6, Cmd::RunProject);
            hit(M::NONE, Key::F7, Cmd::RunTest);
            hit(M::NONE, Key::F8, Cmd::NextProblem);
            hit(M::SHIFT, Key::F8, Cmd::PrevProblem);
        });
        out
    }

    fn housekeeping(&mut self, ctx: &egui::Context) {
        if self.settings.auto_save {
            let due: Vec<usize> = self
                .docs
                .iter()
                .enumerate()
                .filter(|(_, d)| d.dirty() && d.last_edit.elapsed() > Duration::from_millis(1200))
                .map(|(i, _)| i)
                .collect();
            for i in due {
                self.save_doc(i, false);
            }
            if self.docs.iter().any(|d| d.dirty()) {
                ctx.request_repaint_after(Duration::from_millis(600));
            }
        }
        if self.last_check.elapsed() > Duration::from_secs(2) {
            self.last_check = Instant::now();
            for d in &mut self.docs {
                let m = std::fs::metadata(&d.path).and_then(|m| m.modified()).ok();
                if m.is_some() && m != d.mtime && !d.dirty() {
                    if let Ok(t) = std::fs::read_to_string(&d.path) {
                        let (c, a) = (d.cursor, d.anchor);
                        let (sl, sx) = (d.scroll_line, d.scroll_x);
                        let mut n = Doc::new(d.path.clone(), &t);
                        n.mtime = m;
                        n.cursor = n.clamp(c);
                        n.anchor = a.map(|p| n.clamp(p));
                        n.scroll_line = sl;
                        n.scroll_x = sx;
                        *d = n;
                    }
                }
            }
            ctx.request_repaint_after(Duration::from_secs(2));
        }
    }
}

impl eframe::App for SlateApp {
    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        self.ui_frame(ctx);
    }
}

impl SlateApp {
    pub fn ui_frame(&mut self, ctx: &egui::Context) {
        self.pump();
        let title = match self.docs.get(self.active) {
            Some(d) => format!(
                "{}{} — Slate",
                d.path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default(),
                if d.dirty() { " ●" } else { "" }
            ),
            None => "Slate".to_string(),
        };
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
        let palette_open = self.palette.is_some() || !matches!(self.modal, Modal::None);
        if !palette_open {
            for c in self.shortcuts(ctx) {
                self.exec(c, ctx);
            }
        }
        self.schedule_analysis(ctx);
        self.housekeeping(ctx);
        self.find_refresh();

        self.draw_top(ctx);
        self.draw_status(ctx);
        self.draw_bottom(ctx);
        self.draw_side(ctx);
        self.draw_central(ctx);
        self.draw_shadows(ctx);
        self.draw_palette(ctx);
        self.draw_modal(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, Event, Modifiers, RawInput, Rect};

    fn frame(app: &mut SlateApp, ctx: &egui::Context, events: Vec<Event>) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_max(pos2(0.0, 0.0), pos2(1400.0, 900.0))),
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |c| app.ui_frame(c));
    }
    fn key(k: Key, m: Modifiers) -> Event {
        Event::Key {
            key: k,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: m,
        }
    }
    fn frames(app: &mut SlateApp, ctx: &egui::Context, n: usize) {
        for _ in 0..n {
            frame(app, ctx, vec![]);
        }
    }
    fn wait_until(
        app: &mut SlateApp,
        ctx: &egui::Context,
        secs: u64,
        f: impl Fn(&SlateApp) -> bool,
    ) -> bool {
        let t0 = Instant::now();
        while t0.elapsed() < Duration::from_secs(secs) {
            frame(app, ctx, vec![]);
            if f(app) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        false
    }

    #[test]
    fn smoke_whole_app() {
        let home = std::env::temp_dir().join(format!("slate_home_{}", std::process::id()));
        let proj = home.join("proj");
        std::fs::create_dir_all(&proj).unwrap();
        std::env::set_var("HOME", &home);
        let w = |f: &str, c: &str| std::fs::write(proj.join(f), c).unwrap();
        w("a.py", "name = 'x'\nprint(name)\n");
        w("run.py", "print('hello from python')\n");
        w(
            "b.js",
            "function foo() {\n  return 1;\n}\nconsol.log(foo());\n",
        );
        w("index.html", "<div><dvi>x</dvi></div>\n");
        w("style.css", "p { colr: red; }\n");
        w("main.rs", "fn main() {\n    println!(\"hello rust\");\n}\n");

        let ctx = egui::Context::default();
        let mut app = SlateApp::with_context(&ctx, Settings::default());
        app.open_folder(proj.clone());
        frames(&mut app, &ctx, 2);
        assert!(!app.tasks.is_empty() || app.tasks.is_empty()); // pas de panique

        // ouverture, frappe, commentaire, annulation
        app.open_file(proj.join("a.py"));
        frames(&mut app, &ctx, 3);
        frame(&mut app, &ctx, vec![Event::Text("x".into())]);
        assert!(
            app.docs[0].lines[0].starts_with("xname"),
            "{:?}",
            app.docs[0].lines
        );
        frame(&mut app, &ctx, vec![key(Key::Slash, Modifiers::COMMAND)]);
        assert!(
            app.docs[0].lines[0].starts_with("# "),
            "{:?}",
            app.docs[0].lines
        );
        frame(&mut app, &ctx, vec![key(Key::Slash, Modifiers::COMMAND)]);
        assert!(
            app.docs[0].lines[0].starts_with("xname"),
            "décommenter : {:?}",
            app.docs[0].lines
        );
        frame(&mut app, &ctx, vec![key(Key::Z, Modifiers::COMMAND)]);
        frame(&mut app, &ctx, vec![key(Key::Z, Modifiers::COMMAND)]);
        frame(&mut app, &ctx, vec![key(Key::Z, Modifiers::COMMAND)]);
        assert_eq!(app.docs[0].lines[0], "name = 'x'", "annulation complète");

        // diagnostics : JS, HTML, CSS
        for (f, needle) in [
            ("b.js", "console"),
            ("index.html", "<div>"),
            ("style.css", "color"),
        ] {
            app.open_file(proj.join(f));
            let ok = wait_until(&mut app, &ctx, 10, |a| {
                a.docs
                    .iter()
                    .find(|d| d.path.ends_with(f))
                    .map_or(false, |d| {
                        d.diag_version == d.version
                            && d.diags.iter().any(|x| x.msg.contains(needle))
                    })
            });
            assert!(
                ok,
                "diagnostic attendu pour {f}: {:?}",
                app.docs
                    .iter()
                    .find(|d| d.path.ends_with(f))
                    .map(|d| d.diags.clone())
            );
        }
        // correction rapide
        app.open_file(proj.join("b.js"));
        frames(&mut app, &ctx, 2);
        let d = app
            .docs
            .iter_mut()
            .find(|d| d.path.ends_with("b.js"))
            .unwrap();
        d.cursor = (3, 2);
        app.exec(Cmd::QuickFix, &ctx);
        assert!(app
            .docs
            .iter()
            .find(|d| d.path.ends_with("b.js"))
            .unwrap()
            .lines[3]
            .starts_with("console.log"));

        // exécution Python
        app.open_file(proj.join("run.py"));
        frames(&mut app, &ctx, 2);
        app.exec(Cmd::RunFile, &ctx);
        assert!(
            wait_until(&mut app, &ctx, 30, |a| !a.sessions[0].running()
                && a.sessions[0]
                    .lines
                    .iter()
                    .any(|l| l.text.starts_with("✔") || l.text.starts_with("✘"))),
            "python n'a pas fini"
        );
        assert!(
            app.sessions[0]
                .lines
                .iter()
                .any(|l| l.text.contains("hello from python")),
            "{:?}",
            app.sessions[0]
                .lines
                .iter()
                .map(|l| l.text.clone())
                .collect::<Vec<_>>()
        );

        // exécution Rust (si rustc est visible depuis un shell de login)
        if runner::have("rustc") {
            app.open_file(proj.join("main.rs"));
            frames(&mut app, &ctx, 2);
            app.exec(Cmd::RunFile, &ctx);
            assert!(wait_until(&mut app, &ctx, 90, |a| {
                !a.sessions[0].running()
                    && a.sessions[0]
                        .lines
                        .iter()
                        .any(|l| l.text.starts_with("✔") || l.text.starts_with("✘"))
            }));
            assert!(
                app.sessions[0]
                    .lines
                    .iter()
                    .any(|l| l.text.contains("hello rust")),
                "{:?}",
                app.sessions[0]
                    .lines
                    .iter()
                    .map(|l| l.text.clone())
                    .collect::<Vec<_>>()
            );
        }

        // recherche / remplacement
        app.open_file(proj.join("run.py"));
        frames(&mut app, &ctx, 2);
        app.exec(Cmd::Replace, &ctx);
        app.find.query = "hello".into();
        app.find.repl = "bye".into();
        frames(&mut app, &ctx, 2);
        app.replace_all();
        frames(&mut app, &ctx, 2);
        assert!(
            app.docs[app.active].lines[0].contains("bye from python"),
            "{:?}",
            app.docs[app.active].lines
        );

        // palettes, modales, thèmes, panneaux, zoom
        for c in [
            Cmd::Palette,
            Cmd::QuickOpen,
            Cmd::Shortcuts,
            Cmd::About,
            Cmd::GoToLine,
            Cmd::NewTerminal,
            Cmd::ProjectSearch,
            Cmd::Zen,
            Cmd::Zen,
            Cmd::Zoom(2),
            Cmd::Zoom(0),
            Cmd::TogglePanel,
        ] {
            app.exec(c, &ctx);
            frames(&mut app, &ctx, 2);
            app.palette = None;
            app.modal = Modal::None;
        }
        for i in 0..4 {
            app.exec(Cmd::Theme(i), &ctx);
            frames(&mut app, &ctx, 2);
        }
        app.bottom = Bottom::Problems;
        app.show_panel = true;
        frames(&mut app, &ctx, 2);
        app.bottom = Bottom::Output;
        frames(&mut app, &ctx, 2);

        // source / git
        app.side = Side::Source;
        frames(&mut app, &ctx, 2);
        app.git_action(GitAct::Ignore, &ctx);
        assert!(proj.join(".gitignore").exists());
        if std::process::Command::new("git")
            .arg("--version")
            .output()
            .is_ok()
        {
            app.git_action(GitAct::Init, &ctx);
            assert!(
                wait_until(&mut app, &ctx, 20, |a| a.git.repo
                    && !a.sessions[0].running()),
                "git init"
            );
            std::fs::write(proj.join(".env"), "SECRET=1").unwrap();
            std::fs::write(proj.join(".gitignore"), "node_modules/\n").unwrap(); // .env non ignoré
            app.git.remote = Some("x".into());
            let before = app.sessions[0].lines.len();
            app.git_action(GitAct::CommitPush, &ctx); // doit être bloqué : .env non ignoré
            assert!(app.status.contains("Blocked"), "{}", app.status);
            assert_eq!(app.sessions[0].lines.len(), before);
        }
        // fenêtre fermée proprement : fermer les onglets
        while !app.docs.is_empty() {
            app.close_tab(0);
        }
        frames(&mut app, &ctx, 2);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn huge_file_stays_responsive() {
        let home = std::env::temp_dir().join(format!("slate_home_big_{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let ctx = egui::Context::default();
        let mut app = SlateApp::with_context(&ctx, Settings::default());
        let mut text = String::new();
        for i in 0..1_000_000 {
            text.push_str(&format!("fn f{i}() {{ let x = {i}; }} // line {i}\n"));
        }
        let t0 = Instant::now();
        let mut d = Doc::new(home.join("big.rs"), &text);
        println!("chargement 1M lignes : {:?}", t0.elapsed());
        d.diag_off = true;
        d.scroll_line = 900_000.0;
        d.cursor = (900_000, 0);
        app.docs.push(d);
        app.focus_editor = true;
        frames(&mut app, &ctx, 2);
        let t = Instant::now();
        frame(&mut app, &ctx, vec![Event::Text("zz".into())]);
        let typing = t.elapsed();
        let d = &app.docs[0];
        assert!(
            d.lines[900_000].starts_with("zz"),
            "{:?}",
            &d.lines[900_000]
        );
        // coloration au milieu du fichier, saut de défilement, annulation
        app.docs[0].scroll_line = 400_000.0;
        let t = Instant::now();
        frames(&mut app, &ctx, 2);
        let jump = t.elapsed();
        frame(&mut app, &ctx, vec![key(Key::Z, Modifiers::COMMAND)]);
        assert!(!app.docs[0].lines[900_000].starts_with("zz"));
        println!("frappe: {typing:?} · saut au milieu: {jump:?}");
        assert!(typing < Duration::from_secs(5) && jump < Duration::from_secs(10));
        let _ = std::fs::remove_dir_all(&home);
    }
}
