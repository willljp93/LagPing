fn main() {
    slint_build::compile("ui/main.slint").expect("Error al compilar interfaz Slint");

    println!("cargo:rerun-if-changed=ui/main.slint");
    println!("cargo:rerun-if-changed=ui/theme.slint");
    println!("cargo:rerun-if-changed=ui/types.slint");
    println!("cargo:rerun-if-changed=assets/lagping_icon.jpg");
    println!("cargo:rerun-if-changed=assets/lagping.ico");
    println!("cargo:rerun-if-changed=assets/icons");

    #[cfg(target_os = "windows")]
    {
        if std::path::Path::new("assets/lagping.ico").exists() {
            let mut res = winres::WindowsResource::new();
            res.set_icon("assets/lagping.ico");
            res.set("ProductName", "LagPing");
            res.set("FileDescription", "LagPing — Monitor de Redes");
            res.set("CompanyName", "LagPing");
            let _ = res.compile();
        }
    }
}
