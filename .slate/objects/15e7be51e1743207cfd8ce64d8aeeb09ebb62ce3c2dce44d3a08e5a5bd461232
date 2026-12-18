//! Slate VCS : commits d'espace de travail, branches, bascule, diff.
//! Stockage : `.slate/{objects,commits,state.json}` (contenu adressé par SHA-256).
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use walkdir::WalkDir;

const IGNORED: &[&str] = &[".git", "node_modules", "target", ".next", ".slate", "__pycache__", ".venv", "out", "dist"];
const MAX_FILE: u64 = 2_000_000;

#[derive(Serialize, Deserialize, Clone)]
pub struct Commit {
    pub id: String,
    pub parent: Option<String>,
    pub branch: String,
    pub label: String,
    pub timestamp: u64,
    pub files: BTreeMap<String, String>, // chemin relatif -> hash du contenu
}

#[derive(Serialize)]
pub struct CommitInfo {
    pub id: String,
    pub parent: Option<String>,
    pub branch: String,
    pub label: String,
    pub timestamp: u64,
    pub files_count: usize,
}

#[derive(Serialize)]
pub struct Branches {
    pub current: String,
    pub branches: Vec<String>,
}

#[derive(Serialize)]
pub struct Change {
    pub path: String,
    pub status: &'static str, // added | modified | deleted
}

#[derive(Serialize, Deserialize)]
struct State {
    pub current: String,
    pub branches: BTreeMap<String, Option<String>>,
}

fn store(root: &str) -> PathBuf { Path::new(root).join(".slate") }
fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() }
fn sha(b: &[u8]) -> String { format!("{:x}", Sha256::digest(b)) }
fn err<E: ToString>(e: E) -> String { e.to_string() }

fn load_state(root: &str) -> State {
    fs::read_to_string(store(root).join("state.json")).ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| {
            let mut b = BTreeMap::new();
            b.insert("main".to_string(), None);
            State { current: "main".into(), branches: b }
        })
}

fn save_state(root: &str, st: &State) -> Result<(), String> {
    fs::create_dir_all(store(root)).map_err(err)?;
    fs::write(store(root).join("state.json"), serde_json::to_string_pretty(st).unwrap()).map_err(err)
}

fn load_commit(root: &str, id: &str) -> Result<Commit, String> {
    let raw = fs::read_to_string(store(root).join("commits").join(format!("{id}.json"))).map_err(err)?;
    serde_json::from_str(&raw).map_err(err)
}

fn head(root: &str, st: &State) -> Option<Commit> {
    st.branches.get(&st.current).cloned().flatten().and_then(|id| load_commit(root, &id).ok())
}

/// Photographie l'espace de travail et stocke chaque contenu dans `.slate/objects`.
fn scan(root: &str) -> Result<BTreeMap<String, String>, String> {
    let base = Path::new(root);
    let objs = store(root).join("objects");
    fs::create_dir_all(&objs).map_err(err)?;
    let mut out = BTreeMap::new();
    let walker = WalkDir::new(base).into_iter().filter_entry(|e| {
        if e.depth() == 0 { return true; }
        let n = e.file_name().to_string_lossy();
        !IGNORED.contains(&&*n)
    });
    for e in walker.filter_map(|e| e.ok()) {
        if !e.file_type().is_file() { continue; }
        if e.metadata().map(|m| m.len() > MAX_FILE).unwrap_or(true) { continue; }
        let Ok(text) = fs::read_to_string(e.path()) else { continue }; // binaires ignorés
        let h = sha(text.as_bytes());
        let o = objs.join(&h);
        if !o.exists() { fs::write(&o, &text).map_err(err)?; }
        let rel = e.path().strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
        out.insert(rel, h);
    }
    Ok(out)
}

fn commit_inner(root: &str, label: String) -> Result<Commit, String> {
    let mut st = load_state(root);
    let files = scan(root)?;
    let h = head(root, &st);
    if let Some(c) = &h {
        if c.files == files { return Err("Aucun changement".into()); }
    }
    let parent = h.map(|c| c.id);
    let ts = now();
    let id = sha(format!("{}|{}|{}|{}", parent.clone().unwrap_or_default(), ts, label, serde_json::to_string(&files).unwrap()).as_bytes());
    let c = Commit { id: id.clone(), parent, branch: st.current.clone(), label, timestamp: ts, files };
    let dir = store(root).join("commits");
    fs::create_dir_all(&dir).map_err(err)?;
    fs::write(dir.join(format!("{id}.json")), serde_json::to_string(&c).unwrap()).map_err(err)?;
    st.branches.insert(st.current.clone(), Some(id));
    save_state(root, &st)?;
    Ok(c)
}

fn restore(root: &str, from: Option<&Commit>, to: &Commit) -> Result<(), String> {
    let base = Path::new(root);
    if let Some(f) = from {
        for p in f.files.keys().filter(|p| !to.files.contains_key(*p)) {
            let _ = fs::remove_file(base.join(p));
        }
    }
    for (p, h) in &to.files {
        if from.map_or(false, |f| f.files.get(p) == Some(h)) { continue; }
        let content = fs::read_to_string(store(root).join("objects").join(h)).map_err(err)?;
        let dest = base.join(p);
        if let Some(par) = dest.parent() { fs::create_dir_all(par).map_err(err)?; }
        fs::write(dest, content).map_err(err)?;
    }
    Ok(())
}

fn info(c: &Commit) -> CommitInfo {
    CommitInfo { id: c.id.clone(), parent: c.parent.clone(), branch: c.branch.clone(), label: c.label.clone(), timestamp: c.timestamp, files_count: c.files.len() }
}

pub fn commit(root: String, label: String) -> Result<CommitInfo, String> {
    commit_inner(&root, label).map(|c| info(&c))
}

pub fn log(root: String) -> Vec<CommitInfo> {
    let st = load_state(&root);
    let mut cur = head(&root, &st);
    let mut out = vec![];
    while let Some(c) = cur {
        let next = c.parent.as_ref().and_then(|p| load_commit(&root, p).ok());
        out.push(info(&c));
        if out.len() >= 100 { break; }
        cur = next;
    }
    out
}

pub fn branches(root: String) -> Branches {
    let st = load_state(&root);
    Branches { current: st.current.clone(), branches: st.branches.keys().cloned().collect() }
}

pub fn changes(root: String) -> Result<Vec<Change>, String> {
    let st = load_state(&root);
    let files = scan(&root)?;
    let base = head(&root, &st).map(|c| c.files).unwrap_or_default();
    let mut out = vec![];
    for (p, h) in &files {
        match base.get(p) {
            None => out.push(Change { path: p.clone(), status: "added" }),
            Some(b) if b != h => out.push(Change { path: p.clone(), status: "modified" }),
            _ => {}
        }
    }
    for p in base.keys().filter(|p| !files.contains_key(*p)) {
        out.push(Change { path: p.clone(), status: "deleted" });
    }
    Ok(out)
}

pub fn create_branch(root: String, name: String) -> Result<(), String> {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || "-_/.".contains(c)) {
        return Err("Nom de branche invalide".into());
    }
    if load_state(&root).branches.contains_key(&name) { return Err("Cette branche existe déjà".into()); }
    let _ = commit_inner(&root, "état avant création de branche".into()); // sans changement : ignoré
    let mut st = load_state(&root);
    let id = st.branches.get(&st.current).cloned().flatten();
    st.branches.insert(name.clone(), id);
    st.current = name;
    save_state(&root, &st)
}

/// Bascule de branche : l'état en cours est d'abord sauvegardé (jamais de perte), puis les fichiers sont restaurés.
pub fn checkout(root: String, name: String) -> Result<(), String> {
    let st = load_state(&root);
    if !st.branches.contains_key(&name) { return Err("Branche inconnue".into()); }
    if st.current == name { return Ok(()); }
    let _ = commit_inner(&root, format!("auto : avant bascule vers {name}"));
    let mut st = load_state(&root);
    let from = head(&root, &st);
    match st.branches.get(&name).cloned().flatten() {
        Some(tid) => restore(&root, from.as_ref(), &load_commit(&root, &tid)?)?,
        None => {
            if let Some(f) = &from {
                for p in f.files.keys() { let _ = fs::remove_file(Path::new(&root).join(p)); }
            }
        }
    }
    st.current = name;
    save_state(&root, &st)
}

pub fn file_at(root: String, commit: String, file: String) -> Result<String, String> {
    let c = load_commit(&root, &commit)?;
    match c.files.get(&file) {
        Some(h) => fs::read_to_string(store(&root).join("objects").join(h)).map_err(err),
        None => Ok(String::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commits_branches_checkout() {
        let d = std::env::temp_dir().join(format!("slate_vcs_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("src")).unwrap();
        let r = d.to_string_lossy().to_string();
        let w = |f: &str, c: &str| fs::write(d.join(f), c).unwrap();
        let rd = |f: &str| fs::read_to_string(d.join(f)).unwrap();

        w("a.txt", "one\n");
        w("src/b.rs", "fn main(){}\n");
        assert_eq!(commit(r.clone(), "init".into()).unwrap().files_count, 2);
        assert!(commit(r.clone(), "vide".into()).is_err()); // pas de commit sans changement

        create_branch(r.clone(), "feature".into()).unwrap();
        w("a.txt", "two\n");
        w("c.txt", "new\n");
        assert_eq!(changes(r.clone()).unwrap().len(), 2);
        commit(r.clone(), "feat".into()).unwrap();

        checkout(r.clone(), "main".into()).unwrap();
        assert_eq!(rd("a.txt"), "one\n");
        assert!(!d.join("c.txt").exists());

        w("a.txt", "dirty\n"); // modification non validée : sauvegardée automatiquement
        checkout(r.clone(), "feature".into()).unwrap();
        assert_eq!(rd("a.txt"), "two\n");
        checkout(r.clone(), "main".into()).unwrap();
        assert_eq!(rd("a.txt"), "dirty\n");

        let l = log(r.clone());
        assert_eq!(file_at(r.clone(), l[1].id.clone(), "a.txt".into()).unwrap(), "one\n");
        let _ = fs::remove_dir_all(&d);
    }
}
