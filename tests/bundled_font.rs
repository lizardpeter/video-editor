use video_editor::{fonts::{self,Library,BUNDLED_FONTS},text::CaptionRaster,Caption,Word};
#[test]
fn bundled_futura_identity_import_shape_and_raster(){
    let futura_otf=BUNDLED_FONTS.iter().find(|(name,_)|name.ends_with("Futura Condensed Extra Bold.otf")).unwrap().1;
    let futura_id="7b2a2ee8f09aa0b57ad689dac5a64efc4a04fc367684fce1600986d138619ef6";
    let meta=fonts::info(futura_otf).unwrap();
    assert_eq!(meta.id,futura_id);
    assert_eq!(meta.glyphs,229);
    assert_eq!(meta.units_per_em,1000);
    let tmp=tempfile::tempdir().unwrap();
    let lib=Library::new(tmp.path().join("fonts"));
    assert!(lib.list().unwrap().is_empty());
    let dir=tmp.path().join("fonts").join("extra");std::fs::create_dir_all(&dir).unwrap();
    let path=dir.join("Futura.OTF");std::fs::write(&path,futura_otf).unwrap();
    assert_eq!(lib.default_id().unwrap(),futura_id);
    std::fs::write(dir.join("duplicate.otf"),futura_otf).unwrap();
    assert_eq!(lib.list().unwrap().len(),1);
    assert_eq!(lib.load(futura_id).unwrap().as_slice(),futura_otf);
    let glyphs=lib.shape(futura_id,"FUTURA EXTRA BOLD").unwrap();
    assert!(!glyphs.is_empty());
    assert!(glyphs.iter().all(|g|g.id!=0));
    assert!(glyphs.iter().map(|g|g.x_advance).sum::<i32>()>0);
    let caption=Caption{id:"futura".into(),font_id:Some(futura_id.into()),words:vec![
        Word{text:"FUTURA".into(),start:0,end:120000},
        Word{text:"BOLD".into(),start:120000,end:240000}
    ]};
    let raster=CaptionRaster::new(&caption,&lib,1280,720).unwrap();
    let a=raster.render(Some(0));let b=raster.render(Some(1));
    assert_ne!(a,b);
    for img in [&a,&b]{
        assert!(img.pixels().any(|p|p.0==[255,224,0,255]),"missing yellow highlight");
        assert!(img.pixels().any(|p|p.0==[255,255,255,255]),"missing white text");
        assert!(img.pixels().any(|p|p.0[3]==0),"missing transparent background");
    }
    lib.set_default(futura_id).unwrap();
    assert_eq!(lib.default_id().unwrap(),futura_id);
    std::fs::remove_file(path).unwrap();std::fs::remove_file(dir.join("duplicate.otf")).unwrap();
    assert!(lib.list().unwrap().is_empty());assert!(lib.load(futura_id).is_err());
    assert!(Library::portable().unwrap().list().unwrap().iter().any(|f|f.id==futura_id));
}
