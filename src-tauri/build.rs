fn main() {
    // An app manifest makes every app command opt-in per capability (see capabilities/).
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "secret_status",
            "secret_set",
            "secret_delete",
            "panel_hide",
        ]),
    ))
    .expect("failed to run tauri-build");
}
