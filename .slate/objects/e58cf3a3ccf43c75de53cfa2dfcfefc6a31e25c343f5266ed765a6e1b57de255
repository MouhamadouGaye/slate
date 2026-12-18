//! Slate VCS (v0) : snapshots automatiques à chaque sauvegarde, stockés dans `.slate/objects`
//! (contenu adressé par hash SHA-256) avec un index par fichier. Interface volontairement
//! abstraite pour pouvoir basculer le stockage vers Postgres puis DQL.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Serialize, Deserialize, Clone)]
pub struct Snapshot {
    pub id: String,
    pub timestamp: u64,
    pub label: String,
}

fn store(root: &str) -> PathBuf { Path::new(root).join(".slate") }

fn index_path(root: &str, file: &str) -> PathBuf {
    let key = format!("{:x}", Sha256::digest(file.as_bytes()));
    store(root).join("index").join(format!("{key}.json"))
}

pub fn snapshot_file(root: String, file: String, content: String, label: Option<String>) -> Result<Snapshot, String> {
    let id = format!("{:x}", Sha256::digest(content.as_bytes()));
    let obj = store(&root).join("objects").join(&id);
    fs::create_dir_all(obj.parent().unwrap()).map_err(|e| e.to_string())?;
    if !obj.exists() { fs::write(&obj, &content).map_err(|e| e.to_string())?; }

    let idx = index_path(&root, &file);
    fs::create_dir_all(idx.parent().unwrap()).map_err(|e| e.to_string())?;
    let mut list: Vec<Snapshot> = fs::read_to_string(&idx).ok()
        .and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    if list.last().map_or(false, |s| s.id == id) { return Ok(list.pop().unwrap()); }
    let snap = Snapshot {
        id,
        timestamp: SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs(),
        label: label.unwrap_or_else(|| "auto".into()),
    };
    list.push(snap.clone());
    fs::write(&idx, serde_json::to_string(&list).unwrap()).map_err(|e| e.to_string())?;
    Ok(snap)
}

pub fn list_snapshots(root: String, file: String) -> Vec<Snapshot> {
    fs::read_to_string(index_path(&root, &file)).ok()
        .and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn read_snapshot(root: String, id: String) -> Result<String, String> {
    fs::read_to_string(store(&root).join("objects").join(id)).map_err(|e| e.to_string())
}
