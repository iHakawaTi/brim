fn main() {
    // Embed the icon and version info when building on Windows for Windows.
    #[cfg(windows)]
    {
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
            embed_resource::compile("res/brim.rc", embed_resource::NONE)
                .manifest_optional()
                .ok();
        }
    }
    println!("cargo:rerun-if-changed=res/brim.rc");
    println!("cargo:rerun-if-changed=res/brim.ico");
    println!("cargo:rerun-if-changed=res/brim.manifest");
}
