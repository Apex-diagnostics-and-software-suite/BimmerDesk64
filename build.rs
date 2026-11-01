fn main() {
    #[cfg(windows)]
    embed_resource::compile("build.rc", embed_resource::NONE);
    slint_build::compile("ui/bimmerdesk.slint").expect("Failed to compile BimmerDesk Slint UI");
}
