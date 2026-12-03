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
    let caption=Caption{id:"futura".into(),font_id:Some(futura_id.into()),style:Default::default(),words:vec![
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

#[test]fn word_pop_and_custom_colors(){
    let bytes=BUNDLED_FONTS.iter().find(|(name,_)|name.ends_with("Futura Condensed Extra Bold.otf")).unwrap().1;
    let mut cap=Caption{id:"pop".into(),font_id:None,style:Default::default(),words:vec![Word{text:"HELLO".into(),start:0,end:120000},Word{text:"WORLD".into(),start:120000,end:240000}]};
    cap.style.word_pop=0.35;cap.style.highlight=[0,255,100];cap.style.fill=[225,225,255];cap.style.shadow_opacity=160;
    let raster=CaptionRaster::from_bytes(&cap,bytes,1280,720).unwrap();
    let a=raster.render_at(0);let b=raster.render_at(24000);
    assert_eq!(a.dimensions(),b.dimensions());
    let green=|img:&image::RgbaImage|img.pixels().filter(|p|p.0==[0,255,100,255]).count();
    assert!(green(&a)>0);assert!(green(&b)>green(&a));assert_eq!(b,raster.render_at(24000));
    assert!(b.pixels().any(|p|p.0==[225,225,255,255]));
}

#[test]fn creator_presets_fit_and_highlight_a_single_word(){
    let bytes=BUNDLED_FONTS.iter().find(|(name,_)|name.ends_with("Futura Condensed Extra Bold.otf")).unwrap().1;
    let mut cap=Caption{id:"pill".into(),font_id:None,style:video_editor::CaptionPreset::HighlightPill.style(),words:vec![
        Word{text:"THIS".into(),start:0,end:60000},Word{text:"WORKS".into(),start:60000,end:120000},Word{text:"BEAUTIFULLY".into(),start:120000,end:180000}
    ]};
    cap.style.size_ratio=0.15;cap.style.max_lines=1;
    let raster=CaptionRaster::from_bytes(&cap,bytes,360,640).unwrap();
    assert!(raster.width<=360&&raster.height<150);
    let a=raster.render_at(0);let b=raster.render_at(12000);let c=raster.render_at(60000);
    let yellow=|img:&image::RgbaImage|img.pixels().filter(|p|p.0==[255,224,0,255]).count();
    assert!(yellow(&a)>0&&yellow(&c)>0&&yellow(&b)>yellow(&a));
    assert!(a.pixels().any(|p|p.0==[18,20,24,255]));
    assert_ne!(a,c);assert_eq!(a,raster.render_at(0));assert_eq!(a.dimensions(),c.dimensions());
    assert_eq!(yellow(&raster.render(None)),0);
    cap.style.auto_fit=false;assert!(CaptionRaster::from_bytes(&cap,bytes,360,640).is_err());
}
#[test]fn pulse_envelopes_are_bounded_and_settle(){
    use video_editor::CaptionPop;
    for mode in CaptionPop::ALL{
        assert_eq!(mode.sample(0.0),0.0);assert_eq!(mode.sample(1.0),0.0);
        for i in 0..=100{assert!((-0.18..=1.0).contains(&mode.sample(i as f64/100.0)));}
    }
    assert!(CaptionPop::Punch.sample(0.22)>CaptionPop::Sine.sample(0.22));
    assert_ne!(CaptionPop::Spring.sample(0.4),CaptionPop::Sine.sample(0.4));
}

#[test]fn group_transition_is_seekable_and_preserves_layout(){
    let bytes=BUNDLED_FONTS.iter().find(|(name,_)|name.ends_with("Futura Condensed Extra Bold.otf")).unwrap().1;
    let cap=Caption{id:"creator".into(),font_id:None,style:video_editor::CaptionPreset::Creator.style(),words:vec![
        Word{text:"HELLO".into(),start:0,end:120000},Word{text:"WORLD".into(),start:120000,end:240000}
    ]};
    let r=CaptionRaster::from_bytes(&cap,bytes,1080,1920).unwrap();
    let first=r.render_at(0);let mid=r.render_at(8000);let settled=r.render_at(30000);let exiting=r.render_at(235000);
    assert!(first.pixels().all(|p|p[3]==0));
    assert!(mid.pixels().any(|p|p[3]>0));assert!(mid.pixels().all(|p|p[3]<255));
    assert!(settled.pixels().any(|p|p[3]==255));
    assert!(exiting.pixels().any(|p|p[3]>0));assert!(exiting.pixels().all(|p|p[3]<255));
    assert_eq!(first.dimensions(),settled.dimensions());assert_eq!(mid,r.render_at(8000));
    assert!(r.render_at(240000).pixels().all(|p|p[3]==0));
}

#[test]fn gaming_red_thick_outline_and_keyword_colors(){
    let bytes=BUNDLED_FONTS.iter().find(|(name,_)|name.ends_with("Futura Condensed Extra Bold.otf")).unwrap().1;
    let mut cap=Caption{id:"gaming".into(),font_id:None,style:video_editor::CaptionPreset::GamingRed.style(),words:vec![
        Word{text:"Zombies".into(),start:0,end:120000},Word{text:"RETURN".into(),start:120000,end:240000}
    ]};
    cap.style.word_colors.insert("RETURN".into(),[0,220,255]);
    cap.style.outline_em=0.2;
    let r=CaptionRaster::from_bytes(&cap,bytes,1080,1920).unwrap();
    let a=r.render_at(0);let b=r.render_at(120000);
    assert_eq!(a,b,"keyword override is independent of active-word timing");
    assert!(a.pixels().any(|p|p.0==[255,0,0,255]));
    assert!(a.pixels().any(|p|p.0==[0,220,255,255]));
    let black=a.pixels().filter(|p|p.0==[0,0,0,255]).count();
    assert!(black>1000);
    for x in 0..a.width(){assert_eq!(a.get_pixel(x,0)[3],0);assert_eq!(a.get_pixel(x,a.height()-1)[3],0);}
    for y in 0..a.height(){assert_eq!(a.get_pixel(0,y)[3],0);assert_eq!(a.get_pixel(a.width()-1,y)[3],0);}
    cap.style.outline_em=0.0;let bare=CaptionRaster::from_bytes(&cap,bytes,1080,1920).unwrap().render_at(0);
    assert_eq!(bare.pixels().filter(|p|p.0==[0,0,0,255]).count(),0);
}

#[test]fn caption_glow_and_shadow_follow_word_animation(){
    let bytes=BUNDLED_FONTS.iter().find(|(name,_)|name.ends_with("Futura Condensed Extra Bold.otf")).unwrap().1;
    let mut cap=Caption{id:"glow".into(),font_id:None,style:Default::default(),words:vec![Word{text:"Zombies".into(),start:0,end:240000}]};
    cap.style.word_pop=0.3;cap.style.size_ratio=0.10;cap.style.auto_fit=true;cap.style.glow=[0,180,255,220];cap.style.glow_strength=200;cap.style.glow_blur_em=0.15;
    cap.style.shadow=[120,0,255];cap.style.shadow_opacity=180;cap.style.shadow_blur_em=0.08;cap.style.shadow_x_em=0.10;cap.style.shadow_y_em=0.20;
    let r=CaptionRaster::from_bytes(&cap,bytes,1080,1920).unwrap();
    let a=r.render_at(0);let b=r.render_at(24000);
    let blue=|img:&image::RgbaImage|img.pixels().filter(|p|p[2]>p[0]&&p[3]>0&&p[3]<255).count();
    assert!(blue(&a)>0&&blue(&b)>0);assert_ne!(a,b);assert_eq!(a.dimensions(),b.dimensions());assert_eq!(b,r.render_at(24000));
    cap.style.glow[3]=0;cap.style.shadow_opacity=0;
    let bare=CaptionRaster::from_bytes(&cap,bytes,1080,1920).unwrap().render_at(0);assert_eq!(blue(&bare),0);
}

#[test]fn caption_tracking_and_word_spacing_preserve_timing_and_expand_layout(){
    let bytes=BUNDLED_FONTS.iter().find(|(name,_)|name.ends_with("Futura Condensed Extra Bold.otf")).unwrap().1;
    let mut cap=Caption{id:"spacing".into(),font_id:None,style:Default::default(),words:vec![
        Word{text:"Zombies".into(),start:0,end:120000},Word{text:"RETURN".into(),start:120000,end:240000}
    ]};
    cap.style.size_ratio=0.08;cap.style.outline_em=0.12;
    let base=CaptionRaster::from_bytes(&cap,bytes,1920,1080).unwrap();
    cap.style.tracking_em=0.12;
    let tracked=CaptionRaster::from_bytes(&cap,bytes,1920,1080).unwrap();
    assert!(tracked.width>base.width+80);
    cap.style.word_spacing_em=0.65;
    let spaced=CaptionRaster::from_bytes(&cap,bytes,1920,1080).unwrap();
    assert!(spaced.width>tracked.width+20);
    assert_eq!(spaced.height,tracked.height);
    let a=spaced.render_at(0);let b=spaced.render_at(120000);
    assert_ne!(a,b);assert_eq!(a,spaced.render_at(0));assert_eq!(a.dimensions(),b.dimensions());
    cap.style.auto_fit=true;cap.style.max_lines=1;
    let portrait=CaptionRaster::from_bytes(&cap,bytes,360,640).unwrap();
    assert!(portrait.width<=360);
    let default:video_editor::CaptionStyle=serde_json::from_str("{}").unwrap();
    assert_eq!(default.tracking_em,0.0);assert_eq!(default.word_spacing_em,0.30);
    cap.style.tracking_em=0.6;assert!(!cap.style.valid());
}

#[test]fn neon_presets_render_two_halos_with_bundled_font(){
    use video_editor::CaptionPreset;
    let bytes=BUNDLED_FONTS.iter().find(|(name,_)|name.ends_with("Futura Condensed Extra Bold.otf")).unwrap().1;
    let presets=[CaptionPreset::NeonCyan,CaptionPreset::NeonMagenta,CaptionPreset::NeonRed,CaptionPreset::SynthwavePurple,CaptionPreset::ToxicGreen];
    let mut images=Vec::new();
    for preset in presets{
        let mut style=preset.style();assert!(style.valid());assert_eq!(style.glow_flicker,0.0);
        style.word_pop=0.0;style.shadow_opacity=0;
        let mut cap=Caption{id:"neon".into(),font_id:None,style,words:vec![Word{text:"NEON".into(),start:0,end:240000}]};
        let r=CaptionRaster::from_bytes(&cap,bytes,1080,1920).unwrap();
        let img=r.render_at(12000);
        assert_eq!(img,r.render_at(12000));
        assert!(img.pixels().any(|p|p.0==[cap.style.highlight[0],cap.style.highlight[1],cap.style.highlight[2],255]));
        assert!(img.pixels().filter(|p|p[3]>0&&p[3]<255).count()>1000);
        let rgba=img.as_raw().clone();
        cap.style.core_glow[3]=0;
        let outer=CaptionRaster::from_bytes(&cap,bytes,1080,1920).unwrap().render_at(12000);
        assert_ne!(img,outer);
        cap.style.glow[3]=0;
        let bare=CaptionRaster::from_bytes(&cap,bytes,1080,1920).unwrap().render_at(12000);
        assert!(img.pixels().filter(|p|p[3]>0).count()>bare.pixels().filter(|p|p[3]>0).count());
        images.push(rgba);
    }
    for i in 0..images.len(){for j in 0..i{assert_ne!(images[i],images[j]);}}
}
#[test]fn spoken_word_neon_boost_and_flicker_are_seekable(){
    let bytes=BUNDLED_FONTS.iter().find(|(name,_)|name.ends_with("Futura Condensed Extra Bold.otf")).unwrap().1;
    let mut style=video_editor::CaptionPreset::NeonCyan.style();
    style.size_ratio=0.07;style.word_pop=0.0;style.fill=style.highlight;style.shadow_opacity=0;style.active_glow_boost=0;
    let mut cap=Caption{id:"neon-words".into(),font_id:None,style,words:vec![Word{text:"NEON".into(),start:0,end:120000},Word{text:"GLOW".into(),start:120000,end:240000}]};
    let base=CaptionRaster::from_bytes(&cap,bytes,1920,1080).unwrap();
    let a=base.render_at(10000);assert_eq!(a,base.render_at(150000));
    cap.style.active_glow_boost=100;
    let boosted=CaptionRaster::from_bytes(&cap,bytes,1920,1080).unwrap();
    let b=boosted.render_at(10000);let c=boosted.render_at(150000);
    assert_eq!(a.dimensions(),b.dimensions());
    let alpha=|img:&image::RgbaImage|img.pixels().map(|p|u64::from(p[3])).sum::<u64>();
    assert!(alpha(&b)>alpha(&a));assert!(alpha(&c)>alpha(&a));assert_ne!(b,c);
    assert_eq!(b,boosted.render_at(10000));
    cap.style.glow_flicker=0.4;
    let flicker=CaptionRaster::from_bytes(&cap,bytes,1920,1080).unwrap();
    let d=flicker.render_at(0);let e=flicker.render_at(20000);
    assert_ne!(d,e);assert_eq!(e,flicker.render_at(20000));
    assert!((0.6..=1.0).contains(&cap.style.glow_modulation(20000)));
    assert_eq!(video_editor::CaptionStyle::default().core_glow[3],0);
}

#[test]fn light_spill_brightens_video_without_replacing_pixels(){
    use video_editor::{color::BlendMode,compositor::{cpu,Layer,ROT_Q}};
    let bytes=BUNDLED_FONTS.iter().find(|(name,_)|name.ends_with("Futura Condensed Extra Bold.otf")).unwrap().1;
    let mut style=video_editor::CaptionPreset::NeonCyan.style();style.spill_strength=100;style.word_pop=0.0;
    let mut cap=Caption{id:"spill".into(),font_id:None,style,words:vec![Word{text:"NEON".into(),start:0,end:240000}]};
    let r=CaptionRaster::from_bytes(&cap,bytes,1280,720).unwrap();
    let emission=r.light_spill_at(12000).unwrap();
    assert_eq!(emission,r.light_spill_at(12000).unwrap());assert!(r.light_spill_at(240000).is_none());
    let w=emission.width();let h=emission.height();
    let backdrop=image::RgbaImage::from_pixel(w,h,image::Rgba([64,80,100,255]));
    let layer=|image,blend|Layer{image,x:0,y:0,width:w,height:h,opacity:255,cos_q:ROT_Q,sin_q:0,color:Default::default(),blend,raster:Default::default()};
    let lit=cpu(w,h,&[layer(&backdrop,BlendMode::Normal),layer(&emission,BlendMode::LinearAdd)]).unwrap();
    assert!(lit.pixels().all(|p|p[0]>=64&&p[1]>=80&&p[2]>=100));
    assert!(lit.pixels().zip(emission.pixels()).any(|(p,e)|e[3]>0&&e[3]<64&&p[2]>100));
    assert!(lit.pixels().zip(emission.pixels()).all(|(p,e)|e[3]!=0||p.0==[64,80,100,255]));
    cap.style.spill_strength=0;
    assert!(CaptionRaster::from_bytes(&cap,bytes,1280,720).unwrap().light_spill_at(12000).is_none());
}
