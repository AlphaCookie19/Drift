//! Gives the program its icon, its manifest and what Explorer says about it.
fn main() {
    println!("cargo:rerun-if-changed=res");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("res/drift.ico")
        .set_manifest_file("res/drift.manifest")
        .set("ProductName", "Drift")
        .set("FileDescription", "Drift")
        .set("CompanyName", "AlphaCookie19")
        .set("OriginalFilename", "drift.exe")
        .set("InternalName", "drift")
        .set("LegalCopyright", "Smooth contributors and AlphaCookie19, GPL-3.0");
    if let Err(e) = r.compile() {
        // The program works without it, for those who build without the resource compiler.
        println!("cargo:warning=no icon: {e}");
    }
}
