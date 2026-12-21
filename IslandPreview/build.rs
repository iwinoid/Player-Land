use std::{env, path::PathBuf, process::Command};

fn main() {
    let resource = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("ktp.o");
    // No C headers or macros in ktp.rc. Pass the file to windres verbatim.
    let status = Command::new("windres.exe")
        .current_dir("..")
        .args([
            "--preprocessor=cmd.exe /d /c type",
            "-i",
            r"assets\ktp.rc",
            "-O",
            "coff",
            "-o",
        ])
        .arg(&resource)
        .status()
        .expect("windres.exe is missing. Run tools/build.ps1 first.");
    assert!(
        status.success(),
        "could not compile KTP's Windows resources"
    );
    println!("cargo:rerun-if-changed=../assets/ktp.ico");
    println!("cargo:rerun-if-changed=../assets/ktp.rc");
    println!("cargo:rustc-link-arg={}", resource.display());
}
