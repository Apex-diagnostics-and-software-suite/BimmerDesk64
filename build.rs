use std::path::PathBuf;

fn main() {
    #[cfg(windows)]
    embed_resource::compile("build.rc", embed_resource::NONE);
    println!("cargo:rerun-if-changed=ui/bimmerdesk.slint");
    slint_build::compile("ui/bimmerdesk.slint").expect("Failed to compile BimmerDesk Slint UI");

    // Embed BimmerDesk.exe into OUT_DIR for standalone BimmerDesk-Setup.exe
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let out_bin = out_dir.join("BimmerDesk.exe");
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let candidates = [
        manifest_dir.join("target").join("release").join("BimmerDesk.exe"),
        PathBuf::from(r"C:\EC-APPS\Utils\BimmerDesk64\BimmerDesk.exe"),
    ];
    let mut copied = false;
    for cand in &candidates {
        if cand.exists() && std::fs::copy(cand, &out_bin).is_ok() {
            println!("cargo:rerun-if-changed={}", cand.display());
            copied = true;
            break;
        }
    }
    if !copied && !out_bin.exists() {
        let _ = std::fs::write(&out_bin, b"");
    }
}
