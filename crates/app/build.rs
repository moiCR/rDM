fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-env-changed=RDM_UPDATER_PUBKEY");
    println!("cargo:rerun-if-env-changed=RDM_UPDATER_PUBLIC_KEY");

    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/branding/app.rc");
        println!("cargo:rerun-if-changed=assets/branding/icon.ico");
        embed_resource::compile("assets/branding/app.rc", embed_resource::NONE)
            .manifest_required()
            .map_err(|err| format!("failed to embed Windows app icon resource: {err}"))?;
    }

    gpui_pages::build()
}
