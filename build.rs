fn main() {
    println!("cargo:rerun-if-changed=native/media.c");
    if std::env::var_os("CARGO_FEATURE_NATIVE_MEDIA").is_none() { return; }
    let mut build=cc::Build::new();
    build.file("native/media.c");
    for name in ["libavformat","libavcodec","libswscale","libswresample","libavutil"] {
        let lib=pkg_config::Config::new().probe(name).unwrap_or_else(|e|panic!("Build bundled FFmpeg SDK first: {name}: {e}"));
        for p in lib.include_paths {build.include(p);}
    }
    build.compile("editor_media");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref()==Ok("linux") {
        println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN/media/lib");
        println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN/../media/lib");
    }
}
