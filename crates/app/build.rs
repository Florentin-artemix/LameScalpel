use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn find_rc_exe() -> Option<PathBuf> {
    if let Ok(output) = Command::new("where.exe").arg("rc.exe").output()
        && output.status.success()
    {
        let stdout = String::from_utf8_lossy(&output.stdout);
        if let Some(first) = stdout.lines().next().map(str::trim)
            && !first.is_empty()
        {
            return Some(PathBuf::from(first));
        }
    }

    let kits_root = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    if let Ok(entries) = std::fs::read_dir(kits_root) {
        let mut versions: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|v| v.path().join("x64").join("rc.exe")))
            .filter(|p| p.is_file())
            .collect();
        versions.sort();
        return versions.pop();
    }

    None
}

fn main() {
    println!("cargo:rerun-if-changed=ui/main.slint");
    println!("cargo:rerun-if-changed=ui/components.slint");
    println!("cargo:rerun-if-changed=ui/theme.slint");
    println!("cargo:rerun-if-changed=ui/types.slint");
    println!("cargo:rerun-if-changed=ui/screen_overlay.slint");
    println!("cargo:rerun-if-changed=ui/views");
    println!("cargo:rerun-if-changed=resources/app.rc");
    println!("cargo:rerun-if-changed=../../assets/icons/lame-scalpel.ico");

    slint_build::compile("ui/main.slint").expect("Compilation de l'interface Slint échouée");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let manifest_dir =
            PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR missing"));
        let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR missing"));
        let rc_path = manifest_dir.join("resources").join("app.rc");
        let res_path = out_dir.join("lame_scalpel_app.res");

        let rc_exe = find_rc_exe().expect("rc.exe introuvable dans le Windows SDK");
        let status = Command::new(rc_exe)
            .current_dir(&manifest_dir)
            .arg("/nologo")
            .arg("/c")
            .arg("65001")
            .arg("/fo")
            .arg(&res_path)
            .arg(&rc_path)
            .status()
            .expect("Échec d'exécution de rc.exe");

        assert!(status.success(), "rc.exe a retourné une erreur");
        println!(
            "cargo:rustc-link-arg-bin=lame-scalpel={}",
            res_path.display()
        );
    }
}
