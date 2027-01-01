//! Gives `anygeard.exe` a name, maker, version and icon, like any Windows program. Without them it
//! is an anonymous background program, both to people looking in Task Manager and to antivirus.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../src-tauri/icons/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // The name, version and description start as the crate's own.
    tauri_winres::WindowsResource::new()
        .set_icon("../../src-tauri/icons/icon.ico")
        .set("ProductName", "AnyGear")
        .set("FileDescription", "AnyGear background service")
        .set("CompanyName", "AnyGear")
        .set("OriginalFilename", "anygeard.exe")
        .set("LegalCopyright", "AnyGear contributors, GPL-3.0-or-later")
        .compile()
        .expect("could not add the service's Windows program details");
}
