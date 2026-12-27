fn main() {
    println!("cargo:rerun-if-changed=packaging/glyphlens.ico");
    #[cfg(windows)]
    {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("packaging/glyphlens.ico");
        r.set("ProductName", "Glyphlens").set("FileDescription", "Glyphlens").set("LegalCopyright", "Megh Badonia, MIT licence");
        r.compile().expect("Windows resources");
    }
}
