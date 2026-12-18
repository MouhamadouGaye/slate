//! Formatage natif : Slate pilote les formateurs de chaque langage (aucune extension).
//! Le code passe par stdin, le résultat revient par stdout ; le fichier n'est jamais modifié ici.
use std::io::Write;
use std::process::{Command, Stdio};

fn run(cmd: &str, args: &[&str], input: &str, cwd: Option<&str>) -> Result<String, String> {
    let mut c = Command::new(cmd);
    c.args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(d) = cwd { c.current_dir(d); }
    let mut child = c.spawn().map_err(|e| format!("`{cmd}` introuvable : {e}"))?;
    child.stdin.take().unwrap().write_all(input.as_bytes()).map_err(|e| e.to_string())?;
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).into_owned())
    }
}

/// `language` : id Monaco (typescript, javascript, css, python, rust, java…)
/// `file_path` sert à résoudre la config du projet (.prettierrc, pyproject.toml, rustfmt.toml…).
pub fn format_code(language: String, code: String, file_path: String) -> Result<String, String> {
    let dir = std::path::Path::new(&file_path).parent().and_then(|p| p.to_str());
    match language.as_str() {
        "typescript" | "javascript" | "typescriptreact" | "javascriptreact" | "css" | "scss" | "json" => {
            run("npx", &["--no-install", "prettier", "--stdin-filepath", &file_path], &code, dir)
        }
        "python" => run("ruff", &["format", "--stdin-filename", &file_path, "-"], &code, dir),
        "rust" => run("rustfmt", &["--emit", "stdout", "--edition", "2021"], &code, dir),
        "java" => run("google-java-format", &["-"], &code, dir),
        other => Err(format!("Pas de formateur pour « {other} »")),
    }
}
