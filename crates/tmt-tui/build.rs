// SPDX-License-Identifier: GPL-3.0-only

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

fn collect_px_files(dir: &Path, out: &mut Vec<PathBuf>) {
    if !dir.try_exists().expect("check sprite directory") {
        return;
    }
    for entry in fs::read_dir(dir).expect("read sprite directory") {
        let entry = entry.expect("read sprite entry");
        let path = entry.path();
        if path.is_dir() {
            collect_px_files(&path, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("px") {
            out.push(path);
        }
    }
}

fn main() {
    let manifest_dir = env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    let sprites_root = Path::new(&manifest_dir).join("../../assets/sprites");
    println!("cargo:rerun-if-changed={}", sprites_root.display());

    let mut files = Vec::new();
    collect_px_files(&sprites_root, &mut files);
    files.sort();

    let mut generated = String::from(
        "// SPDX-License-Identifier: GPL-3.0-only\npub const EMBEDDED_PX3: &[(&str, &str)] = &[\n",
    );
    for path in files {
        println!("cargo:rerun-if-changed={}", path.display());
        let rel = path
            .strip_prefix(&sprites_root)
            .expect("sprite under sprites_root")
            .to_string_lossy()
            .replace('\\', "/");
        let abs = path.to_string_lossy().replace('\\', "/");
        writeln!(generated, "    ({rel:?}, include_str!({abs:?})),").expect("write sprite entry");
    }
    generated.push_str("];\n");

    let out_dir = env::var("OUT_DIR").expect("OUT_DIR");
    let out_file = Path::new(&out_dir).join("embedded_px3.rs");
    fs::write(out_file, generated).expect("write embedded_px3.rs");
}
