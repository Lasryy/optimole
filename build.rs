//! Intègre l'icône (brand/optimole.ico) et les métadonnées dans les .exe Windows.
fn main() {
    println!("cargo:rerun-if-changed=brand/optimole.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("brand/optimole.ico");
        res.set("ProductName", "OptiMole");
        res.set("FileDescription", "OptiMole — Windows cleaner & optimizer");
        res.set("LegalCopyright", "MIT License");
        if let Err(e) = res.compile() {
            println!("cargo:warning=icône non intégrée (rc.exe introuvable ?) : {e}");
        }
    }
}
