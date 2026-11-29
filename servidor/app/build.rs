fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=MOUSEPC_VERSION");
    #[cfg(windows)]
    windows();
}

#[cfg(windows)]
fn windows() {
    use embed_manifest::manifest::{ActiveCodePage, DpiAwareness, ExecutionLevel};
    use embed_manifest::{embed_manifest, new_manifest};
    // Estilos visuales (Common Controls 6), nitidez en pantallas HiDPI y UTF-8.
    let m = new_manifest("MousePC")
        .dpi_awareness(DpiAwareness::PerMonitorV2)
        .active_code_page(ActiveCodePage::Utf8)
        .requested_execution_level(ExecutionLevel::AsInvoker);
    embed_manifest(m).expect("no se pudo incrustar el manifiesto");

    // Icono y datos del .exe: necesitan rc.exe (Windows SDK), que hay en el CI (MSVC).
    #[cfg(target_env = "msvc")]
    {
        println!("cargo:rerun-if-changed=../../servidor_pc/mousepc.ico");
        let version = std::env::var("MOUSEPC_VERSION").unwrap_or_else(|_| std::env::var("CARGO_PKG_VERSION").unwrap());
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../../servidor_pc/mousepc.ico")
            .set("ProductName", "MousePC")
            .set("FileDescription", "MousePC")
            .set("ProductVersion", &version)
            .set("FileVersion", &version);
        res.compile().expect("no se pudo compilar el recurso del icono");
    }
}
