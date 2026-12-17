use std::path::PathBuf;

fn main() {
    // Copia WinDivert junto al ejecutable (target/debug o target/release).
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    if let Some(target_dir) = out.ancestors().nth(3) {
        for f in ["WinDivert.dll", "WinDivert64.sys"] {
            let src = PathBuf::from("windivert").join(f);
            let _ = std::fs::copy(&src, target_dir.join(f));
            println!("cargo:rerun-if-changed={}", src.display());
        }
    }
    println!("cargo:rerun-if-changed=app.manifest");

    // En release el programa pide permisos de administrador (WinDivert los necesita).
    // En debug no, para que `cargo test` y `tauri dev` funcionen sin elevar.
    let mut attrs = tauri_build::Attributes::new();
    if std::env::var("PROFILE").as_deref() == Ok("release") {
        attrs = attrs.windows_attributes(tauri_build::WindowsAttributes::new().app_manifest(include_str!("app.manifest")));
    }
    tauri_build::try_build(attrs).expect("error en tauri-build");
}
