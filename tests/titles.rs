use video_editor::{Project,Rate,Asset,Edit,Clip,generator::Generator,title::{Title,Reveal,RevealMode}};
#[test]fn title_asset_is_editable_and_self_contained(){
 let bytes=video_editor::fonts::BUNDLED_FONTS.iter().find(|(n,_)|n.contains("Futura")).unwrap().1;
 let id=video_editor::fonts::info(bytes).unwrap().id;
 let g=Generator{width:640,height:240,title:Some(Title{text:"TITLE".into(),font_id:id,font_px:72.0,reveal:Reveal{mode:RevealMode::Word,..Default::default()},..Default::default()}),..Default::default()};
 let mut p=Project::new(640,360,Rate{num:30,den:1},240000);
 p.apply(&[Edit::AddAsset{id:"title".into(),asset:Asset::generated("Title".into(),240000,g.clone())},Edit::AddClip{clip:Clip::new("c".into(),"title".into(),0,0,240000,0)}]).unwrap();
 assert!(p.assets["title"].generator.as_ref().unwrap().animated());
 let json=serde_json::to_string(&p).unwrap();let loaded:Project=serde_json::from_str(&json).unwrap();loaded.validate().unwrap();
 let mut invalid=g.clone();invalid.title.as_mut().unwrap().font_id="bad".into();assert!(p.apply(&[Edit::SetGenerator{id:"title".into(),generator:invalid}]).is_err());assert_eq!(json,serde_json::to_string(&p).unwrap());
}
#[cfg(feature="native-media")]
#[test]fn native_title_composes_and_seeks(){
 let bytes=video_editor::fonts::BUNDLED_FONTS.iter().find(|(n,_)|n.contains("Futura")).unwrap().1;
 let id=video_editor::fonts::info(bytes).unwrap().id;
 let g=Generator{width:320,height:160,title:Some(Title{text:"MOTION".into(),font_id:id,font_px:45.0,reveal:Reveal{mode:RevealMode::Character,..Default::default()},..Default::default()}),..Default::default()};
 let mut p=Project::new(320,160,Rate{num:30,den:1},240000);
 p.apply(&[Edit::AddAsset{id:"title".into(),asset:Asset::generated("Title".into(),240000,g)},Edit::AddClip{clip:Clip::new("c".into(),"title".into(),0,0,240000,0)}]).unwrap();
 let tmp=tempfile::tempdir().unwrap();let mut s=video_editor::native_render::Session::new(&p,&tmp.path().join("p.json"),video_editor::compositor::Acceleration::Cpu).unwrap();
 let first=s.frame(0).unwrap();let mid=s.frame(9).unwrap();let end=s.frame(20).unwrap();assert_ne!(first,mid);assert_ne!(mid,end);assert_eq!(mid,s.frame(9).unwrap());assert!(end.pixels().any(|p|p.0==[255,255,255,255]));
}
