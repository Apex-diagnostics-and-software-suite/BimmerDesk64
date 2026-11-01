fn main() {
    #[cfg(windows)]
    embed_resource::compile("build.rc", embed_resource::NONE);
}

