use std::{
    env, fs,
    path::{Path, PathBuf},
};

fn collect(dir: &Path, root: &Path, paths: &mut Vec<String>) {
    for entry in fs::read_dir(dir).expect("Read bundled Spicetify engine") {
        let entry = entry.expect("Read bundled asset");
        let kind = entry.file_type().expect("Read bundled asset type");
        assert!(!kind.is_symlink(), "Bundled assets must not be symlinks");
        if kind.is_dir() {
            collect(&entry.path(), root, paths);
        } else if kind.is_file() {
            paths.push(
                entry
                    .path()
                    .strip_prefix(root)
                    .expect("Asset stays in bundle")
                    .to_string_lossy()
                    .replace('\\', "/"),
            );
        }
    }
}

fn main() {
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Cargo manifest folder"));
    let assets = root.join("vendor/spectra/extension");
    let mut paths = Vec::new();
    collect(&assets, &assets, &mut paths);
    paths.sort();
    let mut output = "pub const ASSETS: &[(&str, &[u8])] = &[\n".to_owned();
    for path in paths {
        let source = format!("vendor/spectra/extension/{path}");
        println!("cargo:rerun-if-changed={source}");
        output.push_str(&format!("({path:?}, include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/\", {source:?}))),\n"));
    }
    output.push_str("];\n");
    println!("cargo:rerun-if-changed=vendor/spectra/extension");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output folder"));
    fs::write(out.join("spicetify_assets.rs"), output).expect("Generate bundled asset list");
}
