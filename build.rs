// Puts the icon and version details into the exe.
fn main() {
    println!("cargo:rerun-if-changed=assets/skin/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/skin/icon.ico");
        res.set("ProductName", "SnazzAMP");
        res.set("FileDescription", "SnazzAMP music player");
        res.set("CompanyName", "SnazzySoft");
        res.compile().expect("exe resources");
    }
}
