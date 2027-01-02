fn main() {
    println!("cargo:rerun-if-changed=native/media.c");
    println!("cargo:rustc-check-cfg=cfg(bundled_windows)");
    println!("cargo:rerun-if-env-changed=VE_BUNDLE_DIR");
    if let Some(dir) = std::env::var_os("VE_BUNDLE_DIR") {
        assert_eq!(std::env::var("CARGO_CFG_TARGET_OS").unwrap(), "windows");
        assert!(std::env::var_os("CARGO_FEATURE_DESKTOP").is_some());
        assert!(std::env::var_os("CARGO_FEATURE_NATIVE_MEDIA").is_some());
        let dir = std::path::PathBuf::from(dir);
        assert!(dir.is_absolute() && dir.join("index.rs").is_file());
        println!("cargo:rerun-if-changed={}",dir.display());
        println!("cargo:rustc-cfg=bundled_windows");
        println!("cargo:rustc-env=VE_BUNDLE_DIR={}",dir.display());
        return;
    }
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
