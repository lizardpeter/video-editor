use video_editor::{fonts::{self,Library,FUTURA_OTF,FUTURA_ID},text::CaptionRaster,Caption,Word};
#[test]
fn bundled_futura_identity_import_shape_and_raster(){
    let meta=fonts::info(FUTURA_OTF).unwrap();
    assert_eq!(meta.id,FUTURA_ID);
    assert_eq!(meta.glyphs,229);
    assert_eq!(meta.units_per_em,1000);
    let tmp=tempfile::tempdir().unwrap();
    let lib=Library::new(tmp.path().join("fonts"));
    let installed=lib.install_bundled().unwrap();
    assert_eq!(installed.id,FUTURA_ID);
    assert_eq!(lib.install_bundled().unwrap().id,FUTURA_ID);
    assert_eq!(lib.list().unwrap().len(),1);
    assert_eq!(lib.load(FUTURA_ID).unwrap().as_slice(),FUTURA_OTF);
    let glyphs=lib.shape(FUTURA_ID,"FUTURA EXTRA BOLD").unwrap();
    assert!(!glyphs.is_empty());
    assert!(glyphs.iter().all(|g|g.id!=0));
    assert!(glyphs.iter().map(|g|g.x_advance).sum::<i32>()>0);
    let caption=Caption{id:"futura".into(),font_id:Some(FUTURA_ID.into()),words:vec![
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
    lib.set_default(FUTURA_ID).unwrap();
    assert_eq!(lib.default_id().unwrap(),FUTURA_ID);
}
