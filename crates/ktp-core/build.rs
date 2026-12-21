use std::path::Path;

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.build/mpv");
    println!("cargo:rustc-link-search=native={}", dir.display());
    println!("cargo:rustc-link-lib=dylib=mpv");
    println!(
        "cargo:rerun-if-changed={}",
        dir.join("libmpv.dll.a").display()
    );
}
