use std::{env, fs, path::Path};

fn between<'a>(text: &'a str, from: &str, to: &str) -> &'a str {
    let start = text.find(from).unwrap_or_else(|| panic!("{from} is gone"));
    let end = text[start..].find(to).unwrap_or_else(|| panic!("{to} is gone"));
    &text[start..start + end]
}

fn main() {
    let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/src").canonicalize().unwrap();
    let read = |name: &str| {
        println!("cargo:rerun-if-changed={}", app.join(name).display());
        fs::read_to_string(app.join(name)).unwrap().replace("\r\n", "\n")
    };
    let engines = read("engines/mod.rs");
    let naming = read("naming.rs");
    let levels = between(&engines, "#[derive(Deserialize, Serialize, Clone, Copy, Debug)]\n#[serde(rename_all = \"snake_case\")]\npub enum Level", "thread_local!");
    let areas = between(&engines, "/// An area of a picture to cover", "/// Runs one action on one file");
    let kinds = between(&naming, "#[derive(Clone, Copy, PartialEq, Eq, Debug)]\npub enum Kind", "pub fn kind");
    let kind = between(&naming, "pub fn kind", "\n}\n");
    let say = app.join("engines/say/mod.rs").display().to_string().replace('\\', "/").replace("//?/", "");
    let whole = format!(
        "pub mod naming {{\nuse std::path::Path;\npub fn ext(p: &Path) -> String {{ p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default() }}\n{kinds}{kind}\n}}\n}}\npub mod engines {{\nuse serde::{{Deserialize, Serialize}};\n{levels}{areas}\n#[path = \"{say}\"]\npub mod say;\n}}\n"
    );
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("app.rs"), whole).unwrap();
}
