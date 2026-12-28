//! The icon, and the name Windows shows for the program (the UAC prompt, Task Manager).

fn main() {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    println!("cargo:rerun-if-changed={}", assets.display());
    let version = env!("CARGO_PKG_VERSION");
    let icon = assets.join("rustyglow.ico").display().to_string().replace('\\', "/");
    let text = std::fs::read_to_string(assets.join("program.rc"))
        .expect("read program.rc")
        .replace("@ICON@", &icon)
        .replace("@COMMAS@", &format!("{},0", version.replace('.', ",")))
        .replace("@VERSION@", version)
        .replace("@DESCRIPTION@", "rustyglow memory lighting")
        .replace("@NAME@", env!("CARGO_PKG_NAME"));
    let rc = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("program.rc");
    std::fs::write(&rc, text).expect("write program.rc");
    embed_resource::compile(&rc, embed_resource::NONE).manifest_optional().expect("embed the resources");
}
