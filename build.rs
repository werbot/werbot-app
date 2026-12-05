fn main() {
    println!("cargo:rerun-if-changed=packaging/windows/werbot-tray.ico");
    #[cfg(windows)]
    {
        let mut res = tauri_winres::WindowsResource::new();
        res.set_icon("packaging/windows/werbot-tray.ico");
        if let Err(err) = res.compile() {
            panic!("windows icon: {err}");
        }
    }
}
