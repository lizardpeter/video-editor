use std::{fs,path::{Path,PathBuf},fmt::Write};
fn collect_fonts(dir:&Path,files:&mut Vec<PathBuf>){
    println!("cargo:rerun-if-changed={}",dir.display());
    for entry in fs::read_dir(dir).expect("Read repository fonts directory"){
        let entry=entry.expect("Read font entry");
        let path=entry.path();let ty=entry.file_type().expect("Font entry type");
        if ty.is_dir(){collect_fonts(&path,files);}
        else if ty.is_file()&&path.extension().and_then(|e|e.to_str()).is_some_and(|e|e.eq_ignore_ascii_case("otf")||e.eq_ignore_ascii_case("ttf")){files.push(path);}
    }
}
fn bundle_fonts(){
    let root=PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("fonts");
    let mut files=vec![];collect_fonts(&root,&mut files);files.sort();
    let mut code=String::from("pub static BUNDLED_FONTS: &[(&str, &[u8])] = &[\n");
    for path in files{
        let name=path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\',"/");
        println!("cargo:rerun-if-changed={}",path.display());
        writeln!(&mut code,"({name:?}, include_bytes!({:?})),",path.to_str().expect("UTF-8 font path")).unwrap();
    }
    code.push_str("];\n");
    fs::write(PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("bundled_fonts.rs"),code).unwrap();
}
fn bundle_presets(){
    fn collect(dir:&Path,files:&mut Vec<PathBuf>){
        println!("cargo:rerun-if-changed={}",dir.display());
        for entry in fs::read_dir(dir).expect("Read presets directory"){
            let entry=entry.expect("Read preset entry");let p=entry.path();let t=entry.file_type().unwrap();
            if t.is_dir(){collect(&p,files);}else if t.is_file()&&p.extension().and_then(|e|e.to_str())==Some("json"){files.push(p);}
        }
    }
    let root=PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("presets");
    let mut files=vec![];collect(&root,&mut files);files.sort();
    let mut code=String::from("pub static BUNDLED_PRESETS: &[(&str, &[u8])] = &[\n");
    for path in files{
        let name=path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\',"/");
        println!("cargo:rerun-if-changed={}",path.display());
        writeln!(&mut code,"({name:?}, include_bytes!({:?})),",path.to_str().expect("UTF-8 preset path")).unwrap();
    }
    code.push_str("];\n");
    fs::write(PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("bundled_presets.rs"),code).unwrap();
}
fn main() {
    bundle_fonts();
    bundle_presets();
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
