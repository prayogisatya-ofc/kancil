fn main() {
    println!("cargo:rerun-if-changed=assets/icons/kancil.ico");
    #[cfg(windows)]
    windows();
    #[cfg(not(windows))]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        windows();
    }
}
fn windows() {
    let mut r = winresource::WindowsResource::new();
    r.set_icon("assets/icons/kancil.ico").set("ProductName", "Kancil").set("FileDescription", "Kancil API client");
    if let Err(e) = r.compile() {
        println!("cargo:warning=ikon exe tidak terpasang: {e}");
    }
}
