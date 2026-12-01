fn main() {
    // Own manifest: Tauri's default lacks the <compatibility> section that Snap Layouts needs
    // (see paperlight.exe.manifest).
    println!("cargo:rerun-if-changed=paperlight.exe.manifest");
    let windows = tauri_build::WindowsAttributes::new().app_manifest(include_str!("paperlight.exe.manifest"));
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows)).expect("failed to run tauri-build");
}
