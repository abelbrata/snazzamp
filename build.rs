// Puts the icon and version details into the exe.
fn main() {
    println!("cargo:rerun-if-changed=assets/skin/icon.ico");
    let target = std::env::var("CARGO_CFG_TARGET_OS").expect("target OS");
    match target.as_str() {
        "macos" => {
            println!("cargo:rerun-if-changed=src/desktop/macos.m");
            cc::Build::new()
                .file("src/desktop/macos.m")
                .flag("-fobjc-arc")
                .compile("snazzamp_desktop");
            println!("cargo:rustc-link-lib=framework=AppKit");
        }
        "linux" => {
            println!("cargo:rerun-if-changed=src/desktop/linux.c");
            let gtk = pkg_config::Config::new()
                .cargo_metadata(false)
                .probe("gtk+-3.0")
                .expect("install libgtk-3-dev");
            cc::Build::new()
                .file("src/desktop/linux.c")
                .includes(gtk.include_paths)
                .compile("snazzamp_desktop");
            // GTK must follow the static shim that references its symbols.
            pkg_config::probe_library("gtk+-3.0").expect("install libgtk-3-dev");
        }
        _ => {}
    }
    if target == "windows" {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/skin/icon.ico");
        res.set("ProductName", "SnazzAMP");
        res.set("FileDescription", "SnazzAMP music player");
        res.set("CompanyName", "SnazzySoft");
        res.compile().expect("exe resources");
    }
}
