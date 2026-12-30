fn main() {
    println!("cargo:rerun-if-changed=assets");
    winresource::WindowsResource::new()
        .set_icon("assets/snap.ico")
        .set_manifest_file("assets/snap.manifest")
        .set("FileDescription", "Snap")
        .set("ProductName", "Snap")
        .compile()
        .expect("the icon and manifest should compile");
}
