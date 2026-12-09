fn main() {
    println!("cargo:rerun-if-changed=assets/sapphire.rc");
    println!("cargo:rerun-if-changed=assets/sapphire.ico");
    #[cfg(windows)]
    if std::env::var_os("CARGO_FEATURE_DESKTOP").is_some()
        && std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
    {
        embed_resource::compile_for("assets/sapphire.rc", ["sapphire"], embed_resource::NONE)
            .manifest_optional()
            .expect("compile Sapphire's Windows icon resource");
    }
}
