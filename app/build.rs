use std::{env, path::PathBuf, process::Command};

fn main() {
    slint_build::compile("ui/app.slint").expect("Slint-Oberfläche konnte nicht kompiliert werden");

    // Icon + Versionsinfo einbetten (rc.exe aus dem Windows SDK)
    println!("cargo:rerun-if-changed=assets/app.rc");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    let Some(rc) = find_rc() else {
        println!("cargo:warning=rc.exe nicht gefunden – SofaOS.exe bekommt kein Icon");
        return;
    };
    let res = PathBuf::from(env::var("OUT_DIR").unwrap()).join("app.res");
    let ok = Command::new(rc)
        .current_dir("assets")
        .args(["/nologo", "/fo"])
        .arg(&res)
        .arg("app.rc")
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if ok {
        println!("cargo:rustc-link-arg-bins={}", res.display());
    } else {
        println!("cargo:warning=Icon konnte nicht eingebettet werden");
    }
}

/// Neuestes rc.exe (x64) aus den installierten Windows Kits
fn find_rc() -> Option<PathBuf> {
    let base = PathBuf::from(env::var("ProgramFiles(x86)").ok()?).join(r"Windows Kits\10\bin");
    let mut found: Vec<PathBuf> = std::fs::read_dir(&base).ok()?
        .flatten()
        .map(|e| e.path().join(r"x64\rc.exe"))
        .filter(|p| p.exists())
        .collect();
    found.sort();
    found.pop()
}
