fn main() {
    println!("cargo:rerun-if-changed=assets/logo.ico");

    // Windows needs a .ico to display a correct icon
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/logo.ico");
        resource
            .compile()
            .expect("failed to add the Windows application icon");
    }
}
