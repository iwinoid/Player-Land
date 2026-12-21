use std::{env, path::PathBuf, process::Command};

fn main() {
    let resource = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("setup.o");
    let status = Command::new("windres.exe")
        .current_dir("../..")
        .args([
            "--preprocessor=cmd.exe /d /c type",
            "-i",
            r"IslandPreview\installer\setup.rc",
            "-O",
            "coff",
            "-o",
        ])
        .arg(&resource)
        .status()
        .expect("windres.exe is missing.");
    assert!(status.success(), "failed to compile setup.rc");
    println!("cargo:rerun-if-changed=../../assets/ktp.ico");
    println!("cargo:rerun-if-changed=setup.rc");
    println!("cargo:rerun-if-changed=setup.manifest");
    println!("cargo:rustc-link-arg={}", resource.display());
}
