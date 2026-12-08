use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let mut out = String::new();
    for (name, file) in [("FLAT", "kosix-logo-flat.svg"), ("SHADED", "kosix-logo-shaded.svg")] {
        let path = root.join(file);
        println!("cargo:rerun-if-changed={}", path.display());
        let svg = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        out.push_str(&svgvec::rust_module(&svgvec::parse(&svg), name));
    }
    fs::write(PathBuf::from(env::var("OUT_DIR").unwrap()).join("logo.rs"), out).unwrap();
}
