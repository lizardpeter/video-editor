fn main() {
    println!("cargo:rerun-if-changed=native/media.c");
    if std::env::var_os("CARGO_FEATURE_NATIVE_MEDIA").is_none() { return; }
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref()==Ok("wasm32"){return;}
    let mut build=cc::Build::new();
    build.file("native/media.c");
    let names=["libavformat","libavcodec","libswscale","libswresample","libavutil"];
    for name in names {
        let lib=pkg_config::Config::new().cargo_metadata(false).probe(name).unwrap_or_else(|e|panic!("Build bundled FFmpeg SDK first: {name}: {e}"));
        for p in lib.include_paths {build.include(p);}
    }
    build.compile("editor_media");
    for name in names {pkg_config::Config::new().probe(name).unwrap();}
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref()==Ok("linux") {
        println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN/media/lib");
        println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN/../media/lib");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref()==Ok("macos"){println!("cargo:rustc-link-arg=-Wl,-rpath,@loader_path/media/lib");}
}
