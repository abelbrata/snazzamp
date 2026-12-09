fn main() {
    println!("cargo:rerun-if-changed=../assets/skin/icon.ico");
    println!("cargo:rerun-if-changed=../target/release/snazzamp.exe");
    let mut res = winresource::WindowsResource::new();
    res.set_icon("../assets/skin/icon.ico");
    res.set("ProductName", "SnazzAMP Setup");
    res.set("FileDescription", "SnazzAMP Setup");
    res.set("CompanyName", "SnazzySoft");
    res.compile().expect("exe resources");
}
