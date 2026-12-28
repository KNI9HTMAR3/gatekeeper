fn main() {
    // Built by Vite and not in git. The folder must exist even for a plain
    // `cargo check` on a fresh clone.
    if let Err(e) = std::fs::create_dir_all("../dist") {
        println!("cargo::warning=could not create ../dist: {e}");
    }
    tauri_build::build();
}
