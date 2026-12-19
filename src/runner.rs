//! Exécution de tout : fichier courant, projet, build, tests, terminal.
//! Les sorties sont diffusées ligne par ligne ; les erreurs de compilation / d'exécution sont analysées
//! (rustc, tsc, javac, gcc-like, Python, Node) pour devenir des diagnostics cliquables dans l'éditeur.
use crate::app::Msg;
use crate::diagnostics::{Diag, Sev};
use eframe::egui;
use regex::Regex;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub enum Link {
    File {
        path: PathBuf,
        line: usize,
        col: usize,
    },
    Url(String),
}

#[derive(Clone)]
pub struct OutLine {
    pub text: String,
    pub err: bool,
    pub link: Option<Link>,
}

pub enum RunEvent {
    Line(OutLine),
    Diag(PathBuf, Diag),
    Done { code: Option<i32>, secs: f32 },
}

pub struct Handle {
    child: Arc<Mutex<Option<Child>>>,
    stdin: Arc<Mutex<Option<ChildStdin>>>,
}

impl Handle {
    pub fn kill(&self) {
        if let Ok(mut g) = self.child.lock() {
            if let Some(c) = g.as_mut() {
                #[cfg(unix)]
                {
                    let _ = Command::new("kill")
                        .args(["-TERM", &format!("-{}", c.id())])
                        .status();
                }
                let _ = c.kill();
            }
        }
    }
    pub fn send_line(&self, s: &str) {
        if let Ok(mut g) = self.stdin.lock() {
            if let Some(w) = g.as_mut() {
                let _ = w.write_all(format!("{s}\n").as_bytes());
                let _ = w.flush();
            }
        }
    }
}

pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\x1b' {
            if it.peek() == Some(&'[') {
                it.next();
                for n in it.by_ref() {
                    if ('@'..='~').contains(&n) {
                        break;
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn re(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).unwrap())
}
fn re_colon() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(
        &R,
        r#"(?P<p>(?:[A-Za-z]:)?[^\s:()"'<>\[\]]+\.[A-Za-z0-9]+):(?P<l>\d+)(?::(?P<c>\d+))?"#,
    )
}
fn re_tsc() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"(?P<p>[^\s()]+\.[A-Za-z]+)\((?P<l>\d+),(?P<c>\d+)\)")
}
fn re_py() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r#"File "(?P<p>[^"]+)", line (?P<l>\d+)"#)
}
fn re_url() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r#"https?://[^\s)\]'"<>]+"#)
}
fn re_err_name() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"^[A-Za-z_.]*(Error|Exception)\b.*")
}

fn resolve(cwd: &Path, p: &str) -> Option<PathBuf> {
    let pb = PathBuf::from(p);
    let abs = if pb.is_absolute() { pb } else { cwd.join(pb) };
    abs.is_file().then_some(abs)
}

/// (chemin, ligne 1-based, colonne 1-based ou 0, fin du match dans la ligne)
pub fn locate(line: &str, cwd: &Path) -> Option<(PathBuf, usize, usize, usize)> {
    for r in [re_tsc(), re_py(), re_colon()] {
        for c in r.captures_iter(line) {
            let p = c.name("p").map(|m| m.as_str()).unwrap_or("");
            if let Some(path) = resolve(cwd, p) {
                let l = c["l"].parse().unwrap_or(1);
                let col = c
                    .name("c")
                    .and_then(|m| m.as_str().parse().ok())
                    .unwrap_or(0);
                return Some((path, l, col, c.get(0).unwrap().end()));
            }
        }
    }
    None
}

pub struct OutParser {
    cwd: PathBuf,
    pending: Option<(Sev, String)>,
    py_last: Option<(PathBuf, usize)>,
    first: Option<(PathBuf, usize, usize)>,
}

impl OutParser {
    pub fn new(cwd: PathBuf) -> Self {
        Self {
            cwd,
            pending: None,
            py_last: None,
            first: None,
        }
    }

    fn diag(path: PathBuf, line: usize, col: usize, sev: Sev, msg: String) -> (PathBuf, Diag) {
        let c = col.saturating_sub(1);
        let (col, end_col) = if col > 0 { (c, c + 1) } else { (0, 400) };
        (
            path,
            Diag {
                line: line.saturating_sub(1),
                col,
                end_col,
                sev,
                msg,
                source: "run",
                fix: None,
            },
        )
    }

    pub fn feed(&mut self, text: &str) -> (Option<Link>, Option<(PathBuf, Diag)>) {
        let t = text.trim();
        let loc = locate(text, &self.cwd);
        let mut diag = None;

        // rustc : « error[E0425]: … » puis « --> fichier:l:c »
        let low = t.to_lowercase();
        if low.starts_with("error") || low.starts_with("warning") {
            let sev = if low.starts_with("error") {
                Sev::Error
            } else {
                Sev::Warning
            };
            let msg = t.splitn(2, ": ").nth(1).unwrap_or(t).to_string();
            if loc.is_none() {
                self.pending = Some((sev, msg));
            }
        }
        if let Some((p, l, c, end)) = &loc {
            if t.starts_with("-->") {
                if let Some((sev, msg)) = self.pending.take() {
                    diag = Some(Self::diag(p.clone(), *l, *c, sev, msg));
                }
            } else {
                // tsc / javac / gcc : « fichier:l:c: error: message »
                let rest = text[(*end).min(text.len())..]
                    .trim_start_matches([':', ' ', '-'])
                    .trim();
                let rl = rest.to_lowercase();
                if rl.starts_with("error") || rl.starts_with("warning") || rl.contains("error ts") {
                    let sev = if rl.starts_with("warning") {
                        Sev::Warning
                    } else {
                        Sev::Error
                    };
                    diag = Some(Self::diag(p.clone(), *l, *c, sev, rest.to_string()));
                }
            }
            // Python / Node : mémoriser l'endroit pour l'erreur qui suivra
            let s = p.to_string_lossy();
            if !s.contains("site-packages")
                && !s.contains("/lib/python")
                && !s.contains("node_modules")
            {
                if re_py().is_match(text) {
                    self.py_last = Some((p.clone(), *l));
                }
                if self.first.is_none() {
                    self.first = Some((p.clone(), *l, *c));
                }
            }
        }
        if diag.is_none() && re_err_name().is_match(text) && !text.starts_with(' ') {
            if let Some((p, l)) = self.py_last.take() {
                diag = Some(Self::diag(p, l, 0, Sev::Error, t.to_string()));
            } else if let Some((p, l, c)) = self.first.take() {
                diag = Some(Self::diag(p, l, c, Sev::Error, t.to_string()));
            }
        }
        let link = loc
            .map(|(path, line, col, _)| Link::File { path, line, col })
            .or_else(|| {
                re_url()
                    .find(text)
                    .map(|m| Link::Url(m.as_str().to_string()))
            });
        (link, diag)
    }
}

fn shell(cmd: &str) -> Command {
    #[cfg(windows)]
    {
        let mut c = Command::new("cmd");
        c.args(["/C", cmd]);
        c
    }
    #[cfg(not(windows))]
    {
        let mut c = Command::new("sh");
        c.args(["-lc", cmd]);
        c
    }
}

fn pump<R: Read + Send + 'static>(
    r: R,
    err: bool,
    id: usize,
    cwd: PathBuf,
    tx: Sender<Msg>,
    ctx: egui::Context,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let mut br = BufReader::new(r);
        let mut buf = Vec::new();
        let mut parser = OutParser::new(cwd);
        let mut last = Instant::now();
        loop {
            buf.clear();
            match br.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let s = strip_ansi(&String::from_utf8_lossy(&buf));
                    let s = s.trim_end_matches(['\n', '\r']);
                    let s = s.rsplit('\r').next().unwrap_or("").to_string();
                    let (link, diag) = parser.feed(&s);
                    let _ = tx.send(Msg::Run(id, RunEvent::Line(OutLine { text: s, err, link })));
                    if let Some((p, d)) = diag {
                        let _ = tx.send(Msg::Run(id, RunEvent::Diag(p, d)));
                    }
                    if last.elapsed() > Duration::from_millis(16) {
                        ctx.request_repaint();
                        last = Instant::now();
                    }
                }
            }
        }
        ctx.request_repaint();
    })
}

pub fn spawn(
    id: usize,
    cmd: &str,
    cwd: &Path,
    tx: Sender<Msg>,
    ctx: egui::Context,
) -> Result<Handle, String> {
    let mut c = shell(cmd);
    c.current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    c.env("GIT_TERMINAL_PROMPT", "0")
        .env("NO_COLOR", "1")
        .env("FORCE_COLOR", "0")
        .env("CARGO_TERM_COLOR", "never")
        .env("PYTHONUNBUFFERED", "1");
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        c.process_group(0);
    }
    let mut child = c
        .spawn()
        .map_err(|e| format!("Impossible de lancer la commande : {e}"))?;
    let (out, err, inp) = (
        child.stdout.take().unwrap(),
        child.stderr.take().unwrap(),
        child.stdin.take(),
    );
    let child = Arc::new(Mutex::new(Some(child)));
    let stdin = Arc::new(Mutex::new(inp));
    let t0 = Instant::now();
    let (h1, h2) = (
        pump(out, false, id, cwd.to_path_buf(), tx.clone(), ctx.clone()),
        pump(err, true, id, cwd.to_path_buf(), tx.clone(), ctx.clone()),
    );
    let (ch, sin) = (child.clone(), stdin.clone());
    thread::spawn(move || {
        let mut code = None;
        loop {
            {
                let mut g = ch.lock().unwrap();
                match g.as_mut().map(|c| c.try_wait()) {
                    Some(Ok(Some(st))) => {
                        code = st.code();
                        *g = None;
                        break;
                    }
                    Some(Ok(None)) => {}
                    _ => break,
                }
            }
            thread::sleep(Duration::from_millis(40));
        }
        let _ = h1.join();
        let _ = h2.join();
        *sin.lock().unwrap() = None;
        let _ = tx.send(Msg::Run(
            id,
            RunEvent::Done {
                code,
                secs: t0.elapsed().as_secs_f32(),
            },
        ));
        ctx.request_repaint();
    });
    Ok(Handle { child, stdin })
}

// ---------------- quoi lancer ----------------
pub fn have(cmd: &str) -> bool {
    Command::new("sh")
        .args(["-lc", &format!("command -v {cmd}")])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_or(false, |s| s.success())
}

fn q(p: &Path) -> String {
    format!("'{}'", p.to_string_lossy().replace('\'', "'\\''"))
}

fn pinned(root: &Path, f: &str) -> Option<String> {
    std::fs::read_to_string(root.join(f))
        .ok()
        .map(|s| s.trim().trim_start_matches('v').to_string())
        .filter(|s| !s.is_empty())
}

fn is_next(root: &Path) -> bool {
    std::fs::read_to_string(root.join("package.json")).map_or(false, |s| s.contains("\"next\""))
}

fn open_cmd(target: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("open {target}")
    } else if cfg!(windows) {
        format!("start \"\" {target}")
    } else {
        format!("xdg-open {target}")
    }
}

/// Commande pour exécuter le fichier ouvert, en respectant les versions épinglées dans le projet.
pub fn file_cmd(path: &Path, root: &Path) -> Result<String, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    let f = q(path);
    // Projet Next.js : un fichier de l'app (page, composant, style) se lance via le serveur de dev
    if is_next(root)
        && matches!(ext.as_str(), "ts" | "tsx" | "js" | "jsx" | "css" | "mjs")
        && path.starts_with(root)
    {
        if let Some(dev) = first_task(root, TaskKind::Run) {
            let pm = pkg_manager(root);
            return Ok(if root.join("node_modules").exists() {
                dev
            } else {
                format!("{pm} install && {dev}")
            });
        }
    }
    Ok(match ext.as_str() {
        "css" | "scss" => {
            // une feuille de style ne s'exécute pas : on l'affiche dans la page HTML voisine
            let dir = path.parent().unwrap_or(root);
            let page = ["index.html", "index.htm"]
                .iter()
                .map(|n| dir.join(n))
                .chain(
                    root.join("index.html")
                        .exists()
                        .then(|| root.join("index.html")),
                )
                .find(|p| p.exists());
            match page {
                Some(p) => open_cmd(&q(&p)),
                None => return Err("A CSS file cannot run alone — open an HTML page that uses it, or run the project (F6)".into()),
            }
        }
        "py" => match pinned(root, ".python-version") {
            Some(v) if have("uv") => format!("uv run --python {v} {f}"),
            _ => format!("python3 {f}"),
        },
        "js" | "mjs" | "cjs" => match pinned(root, ".nvmrc") {
            Some(v) if have("fnm") => format!("fnm exec --using={v} node {f}"),
            _ => format!("node {f}"),
        },
        "ts" | "tsx" => format!("npx --yes tsx {f}"),
        "rs" => {
            if root.join("Cargo.toml").exists() {
                match path
                    .strip_prefix(root.join("src").join("bin"))
                    .ok()
                    .and_then(|p| p.file_stem())
                {
                    Some(n) => format!("cargo run --bin {}", n.to_string_lossy()),
                    None => "cargo run".to_string(),
                }
            } else {
                let tmp = std::env::temp_dir().join(format!(
                    "slate_run_{}",
                    path.file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_default()
                ));
                format!("rustc {f} -o {t} && {t}", t = q(&tmp))
            }
        }
        "java" => format!("java {f}"),
        "sh" => format!("bash {f}"),
        "html" | "htm" => open_cmd(&f),
        other => return Err(format!("Je ne sais pas exécuter les fichiers .{other}")),
    })
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TaskKind {
    Run,
    Build,
    Test,
    Other,
}

fn pkg_manager(root: &Path) -> &'static str {
    if root.join("pnpm-lock.yaml").exists() {
        "pnpm"
    } else if root.join("yarn.lock").exists() {
        "yarn"
    } else if root.join("bun.lockb").exists() {
        "bun"
    } else {
        "npm"
    }
}

/// Tâches détectées dans le projet (Cargo, npm/pnpm/yarn, Maven, Gradle, Python).
pub fn tasks(root: &Path) -> Vec<(TaskKind, String, String)> {
    let mut v: Vec<(TaskKind, String, String)> = vec![];
    let mut add = |k: TaskKind, l: &str, c: &str| v.push((k, l.to_string(), c.to_string()));
    if root.join("Cargo.toml").exists() {
        add(TaskKind::Run, "cargo run", "cargo run");
        add(TaskKind::Build, "cargo build", "cargo build");
        add(TaskKind::Test, "cargo test", "cargo test");
        add(TaskKind::Other, "cargo clippy", "cargo clippy");
    }
    if root.join("Cargo.toml").exists() {
        add(TaskKind::Other, "cargo fmt", "cargo fmt");
    }
    if root.join("package.json").exists() {
        add(
            TaskKind::Other,
            "format (prettier)",
            "npx --no-install prettier --write .",
        );
    }
    if root.join("pyproject.toml").exists() || root.join("requirements.txt").exists() {
        add(TaskKind::Other, "format (ruff)", "ruff format .");
    }
    if let Ok(s) = std::fs::read_to_string(root.join("package.json")) {
        if let Ok(j) = serde_json::from_str::<serde_json::Value>(&s) {
            let pm = pkg_manager(root);
            if !root.join("node_modules").exists() {
                add(
                    TaskKind::Other,
                    &format!("{pm} install"),
                    &format!("{pm} install"),
                );
            }
            if let Some(sc) = j.get("scripts").and_then(|x| x.as_object()) {
                for name in sc.keys() {
                    let kind = match name.as_str() {
                        "dev" | "start" | "serve" => TaskKind::Run,
                        "build" => TaskKind::Build,
                        "test" => TaskKind::Test,
                        _ => TaskKind::Other,
                    };
                    add(
                        kind,
                        &format!("{pm} run {name}"),
                        &format!("{pm} run {name}"),
                    );
                }
            }
        }
    }
    if let Ok(pom) = std::fs::read_to_string(root.join("pom.xml")) {
        if pom.contains("spring-boot") {
            add(TaskKind::Run, "mvn spring-boot:run", "mvn spring-boot:run");
        }
        add(TaskKind::Build, "mvn package", "mvn -q package");
        add(TaskKind::Test, "mvn test", "mvn test");
    }
    if root.join("build.gradle").exists() || root.join("build.gradle.kts").exists() {
        let g = if root.join("gradlew").exists() {
            "./gradlew"
        } else {
            "gradle"
        };
        add(TaskKind::Run, &format!("{g} run"), &format!("{g} run"));
        add(
            TaskKind::Build,
            &format!("{g} build"),
            &format!("{g} build"),
        );
        add(TaskKind::Test, &format!("{g} test"), &format!("{g} test"));
    }
    if root.join("pyproject.toml").exists() || root.join("requirements.txt").exists() {
        if root.join("main.py").exists() {
            add(TaskKind::Run, "python main.py", "python3 main.py");
        }
        add(TaskKind::Test, "pytest", "python3 -m pytest");
    }
    v
}

pub fn first_task(root: &Path, kind: TaskKind) -> Option<String> {
    let t = tasks(root);
    // `dev` avant `start` pour Run
    if kind == TaskKind::Run {
        if let Some(x) = t.iter().find(|(k, l, _)| *k == kind && l.ends_with(" dev")) {
            return Some(x.2.clone());
        }
    }
    t.into_iter()
        .find(|(k, _, _)| *k == kind)
        .map(|(_, _, c)| c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_commands_per_language() {
        let d = std::env::temp_dir().join(format!("slate_cmd_test_{}", std::process::id()));
        std::fs::create_dir_all(d.join("app")).unwrap();
        std::fs::write(d.join("index.html"), "<p>x</p>").unwrap();
        std::fs::write(d.join("style.css"), "p{}").unwrap();
        for f in ["a.py", "a.js", "A.java", "a.rs", "a.ts"] {
            std::fs::write(d.join(f), "").unwrap();
        }
        let c = |f: &str| file_cmd(&d.join(f), &d).unwrap();
        assert!(
            c("a.py").contains("a.py")
                && (c("a.py").contains("python3") || c("a.py").contains("uv run"))
        );
        assert!(c("a.js").contains("node"));
        assert!(c("A.java").starts_with("java "));
        assert!(c("a.rs").contains("rustc"));
        assert!(c("a.ts").contains("tsx"));
        assert!(c("style.css").contains("index.html"));
        assert!(c("index.html").contains("index.html"));
        // projet Next.js
        std::fs::write(d.join("package.json"), r#"{"dependencies":{"next":"14.0.0"},"scripts":{"dev":"next dev","build":"next build"}}"#).unwrap();
        std::fs::write(d.join("app/page.tsx"), "").unwrap();
        let n = c("app/page.tsx");
        assert!(n.contains("run dev"), "{n}");
        assert!(n.contains("install"), "{n}"); // pas de node_modules
        std::fs::create_dir_all(d.join("node_modules")).unwrap();
        assert_eq!(c("app/page.tsx"), "npm run dev");
        assert!(tasks(&d).iter().any(|t| t.1.contains("prettier")));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn parses_rustc_and_python() {
        let d = std::env::temp_dir().join(format!("slate_run_test_{}", std::process::id()));
        std::fs::create_dir_all(d.join("src")).unwrap();
        std::fs::write(d.join("src/main.rs"), "fn main(){}").unwrap();
        std::fs::write(d.join("x.py"), "1/0").unwrap();
        let mut p = OutParser::new(d.clone());
        assert!(p
            .feed("error[E0425]: cannot find value `y` in this scope")
            .1
            .is_none());
        let (link, diag) = p.feed(" --> src/main.rs:3:5");
        assert!(matches!(
            link,
            Some(Link::File {
                line: 3,
                col: 5,
                ..
            })
        ));
        let (_, dg) = diag.expect("diag rustc");
        assert_eq!((dg.line, dg.col), (2, 4));
        let mut p = OutParser::new(d.clone());
        p.feed("  File \"x.py\", line 1, in <module>");
        let (_, dg) = p.feed("ZeroDivisionError: division by zero");
        assert_eq!(dg.unwrap().1.line, 0);
        assert_eq!(strip_ansi("\x1b[31mred\x1b[0m"), "red");
        let _ = std::fs::remove_dir_all(&d);
    }
}
