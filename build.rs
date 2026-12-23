fn main() {
    // The exe icon and the Windows manifest. Does nothing on other systems.
    println!("cargo:rerun-if-changed=manox.rc");
    println!("cargo:rerun-if-changed=manox.manifest");
    println!("cargo:rerun-if-changed=icons/icon.ico");
    embed_resource::compile("manox.rc", embed_resource::NONE)
        .manifest_required()
        .expect("embed manox.rc");
}
