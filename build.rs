fn main() {
    println!("cargo:rerun-if-changed=assets");
    // Only the helper that looks for updates ever loads these.
    for arg in ["/DELAYLOAD:winhttp.dll", "/DELAYLOAD:bcrypt.dll", "delayimp.lib"] {
        println!("cargo:rustc-link-arg={arg}");
    }
    winresource::WindowsResource::new()
        .set_icon("assets/snap.ico")
        .set_manifest_file("assets/snap.manifest")
        .set("FileDescription", "Snap")
        .set("ProductName", "Snap")
        .set("CompanyName", "Kh8da")
        .compile()
        .expect("the icon and manifest should compile");
}
