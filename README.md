# Slate — The Intelligent IDE (100 % Rust)

Interface native **egui/eframe** (pas de webview, pas de JavaScript), un seul binaire.

## Lancer
    rustup update stable
    cargo run --release

## Raccourcis
⌘O ouvrir un dossier · ⌘P ouvrir un fichier (recherche floue) · ⌘S formater + enregistrer + snapshot · ⌘W fermer l'onglet

## Modules
- `formatter.rs`   formatage natif : Prettier (JS/TS/React/Next/CSS/JSON), Ruff (Python), rustfmt, google-java-format
- `toolchain.rs`   versions requises vs installées + installation/activation par projet (fnm, uv, rustup, SDKMAN)
- `slate_vcs.rs`   Slate VCS : commits, branches, bascule sans perte, diff (testé : `cargo test`)
- `vcs.rs`         timeline : snapshot de chaque fichier à chaque ⌘S
- `app.rs` / `ui.rs`  interface, thème, logo dessiné en Rust
- Stockage dans `.slate/` : seules les fonctions de `slate_vcs.rs` et `vcs.rs` sont à rebrancher sur Postgres puis DQL.
