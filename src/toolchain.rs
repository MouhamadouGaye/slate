//! Détection (requis vs installé) et installation/activation par projet, via fnm, uv, rustup et SDKMAN.
use serde::Serialize;
use std::fs;
use std::path::Path;
use std::process::Command;

#[derive(Serialize)]
pub struct Toolchain {
    pub id: &'static str,
    pub language: &'static str,
    pub required: Option<String>,
    pub source: Option<String>,
    pub installed: Option<String>,
    pub ok: bool,
}

fn read(root: &str, f: &str) -> Option<String> {
    fs::read_to_string(Path::new(root).join(f)).ok().map(|s| s.trim().to_string())
}

/// Premier jeton ressemblant à un numéro de version dans la sortie de la commande.
fn version_of(cmd: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(cmd).args(args).output().ok()?;
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    text.split_whitespace()
        .map(|t| t.trim_matches(|c: char| c == '"' || c == 'v'))
        .find(|t| t.chars().next().map_or(false, |c| c.is_ascii_digit()))
        .map(|t| t.to_string())
}

/// Version réellement disponible pour la version demandée, via le gestionnaire de l'écosystème.
fn managed(id: &str, req: &str) -> Option<String> {
    match id {
        "node" => version_of("fnm", &["exec", &format!("--using={req}"), "node", "--version"]),
        "python" => {
            let o = Command::new("uv").args(["python", "find", req]).output().ok()?;
            if !o.status.success() { return None; }
            let path = String::from_utf8_lossy(&o.stdout).trim().to_string();
            version_of(&path, &["--version"])
        }
        "rust" => version_of("rustup", &["run", req, "rustc", "--version"]),
        _ => None,
    }
}

fn matches(req: &Option<String>, inst: &Option<String>) -> bool {
    match (req, inst) {
        (Some(r), Some(i)) => {
            let r = r.trim_start_matches(|c: char| !c.is_ascii_digit());
            if r.is_empty() { return true; } // « stable », « lts/* »…
            let (rp, ip): (Vec<&str>, Vec<&str>) = (r.split('.').collect(), i.split('.').collect());
            ip.len() >= rp.len() && rp.iter().zip(ip.iter()).all(|(a, b)| a == b)
        }
        (None, Some(_)) => true,
        _ => false,
    }
}

fn entry(id: &'static str, language: &'static str, req: Option<String>, src: &str, default_cmd: (&str, &[&str])) -> Toolchain {
    let installed = req.as_deref().and_then(|r| managed(id, r)).or_else(|| version_of(default_cmd.0, default_cmd.1));
    Toolchain { id, language, ok: matches(&req, &installed), source: req.as_ref().map(|_| src.to_string()), required: req, installed }
}

pub fn detect_toolchains(root: String) -> Vec<Toolchain> {
    let rust_req = read(&root, "rust-toolchain.toml")
        .and_then(|t| t.lines().find(|l| l.trim_start().starts_with("channel")).and_then(|l| l.split('"').nth(1).map(String::from)));
    let java_req = read(&root, "pom.xml")
        .and_then(|t| t.split("<java.version>").nth(1).and_then(|s| s.split("</java.version>").next()).map(String::from));
    vec![
        entry("node", "Node / JS / TS", read(&root, ".nvmrc"), ".nvmrc", ("node", &["--version"])),
        entry("python", "Python", read(&root, ".python-version"), ".python-version", ("python3", &["--version"])),
        entry("rust", "Rust", rust_req, "rust-toolchain.toml", ("rustc", &["--version"])),
        entry("java", "Java", java_req, "pom.xml", ("java", &["-version"])),
    ]
}

/// Installe la version demandée et l'épingle dans le projet (.nvmrc, .python-version, rust-toolchain.toml).
pub fn install_toolchain(root: String, id: String, version: String) -> Result<String, String> {
    let v = version.trim().trim_start_matches('v').to_string();
    if v.is_empty() || !v.chars().all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c)) {
        return Err("Version invalide".into());
    }
    let script = match id.as_str() {
        "node" => format!("fnm install {v} && echo {v} > .nvmrc"),
        "python" => format!("uv python install {v} && uv python pin {v}"),
        "rust" => format!("rustup toolchain install {v} --profile minimal && printf '[toolchain]\\nchannel = \"{v}\"\\n' > rust-toolchain.toml"),
        "java" => format!("source \"$HOME/.sdkman/bin/sdkman-init.sh\" && yes | sdk install java {v}-tem"),
        _ => return Err("Langage inconnu".into()),
    };
    let out = Command::new("bash").args(["-lc", &script]).current_dir(&root).output().map_err(|e| e.to_string())?;
    let log = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    if out.status.success() { Ok(log) } else { Err(log) }
}
