use std::path::Path;

fn ext(p: &Path) -> String {
    p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase()
}

/// Identifiant de langage utilisé par les formateurs.
pub fn language(p: &Path) -> &'static str {
    match ext(p).as_str() {
        "ts" | "tsx" => "typescript",
        "js" | "jsx" | "mjs" | "cjs" => "javascript",
        "css" | "scss" => "css",
        "py" => "python",
        "rs" => "rust",
        "java" => "java",
        "json" => "json",
        _ => "text",
    }
}

/// Jeton de coloration syntaxique (syntect n'embarque pas TypeScript : on utilise la grammaire JavaScript).
pub fn syntax_token(p: &Path) -> String {
    match ext(p).as_str() {
        "ts" | "tsx" | "jsx" | "mjs" | "cjs" => "js".into(),
        "" => "txt".into(),
        e => e.to_string(),
    }
}
