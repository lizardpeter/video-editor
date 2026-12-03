use video_editor::{Project,Rate,Asset,Edit,Clip,generator::{Generator,FillKind,Shape}};
#[test]fn generated_assets_are_self_contained_and_transactional(){
 let mut p=Project::new(160,90,Rate{num:30,den:1},240000);
 let g=Generator{width:32,height:16,shape:Shape::RoundedRectangle,fill:FillKind::LinearGradient,..Default::default()};
 p.apply(&[Edit::AddAsset{id:"g".into(),asset:Asset::generated("Title background".into(),240000,g.clone())},Edit::AddClip{clip:Clip::new("c".into(),"g".into(),0,0,240000,0)}]).unwrap();
 let data=serde_json::to_string(&p).unwrap();let mut q:Project=serde_json::from_str(&data).unwrap();q.validate().unwrap();
 assert_eq!(q.assets["g"].generator.as_ref().unwrap().render(0).unwrap(),g.render(0).unwrap());
 assert!(q.apply(&[Edit::SetGenerator{id:"g".into(),generator:Generator{width:0,..g.clone()}}]).is_err());
 assert!(q.apply(&[Edit::RelinkAsset{id:"g".into(),asset:Asset{path:"file.png".into(),kind:video_editor::MediaKind::Image,duration:240000,has_audio:false,generator:None}}]).is_err());
 assert_eq!(q.assets["g"].generator.as_ref().unwrap().width,32);
}
#[cfg(feature="native-media")]
#[test]fn native_generated_frame_does_not_open_external_file(){
 let mut p=Project::new(64,64,Rate{num:30,den:1},240000);
 let g=Generator{width:64,height:64,color_a:[120,80,40,255],..Default::default()};
 p.apply(&[Edit::AddAsset{id:"g".into(),asset:Asset::generated("not a file".into(),240000,g)},Edit::AddClip{clip:Clip::new("c".into(),"g".into(),0,0,240000,0)}]).unwrap();
 let tmp=tempfile::tempdir().unwrap();let mut session=video_editor::native_render::Session::new(&p,&tmp.path().join("p.json"),video_editor::compositor::Acceleration::Cpu).unwrap();
 assert_eq!(session.frame(0).unwrap().get_pixel(32,32).0,[120,80,40,255]);assert_eq!(session.frame(0).unwrap(),session.frame(15).unwrap());
}

#[cfg(feature="native-media")]
#[test]fn native_motion_blur_accumulates_exact_shutter_samples(){
 use video_editor::{Property,animation::{Curve,Keyframe,Easing},temporal::MotionBlur};
 let mut p=Project::new(64,64,Rate{num:30,den:1},240000);
 let g=Generator{width:64,height:64,color_a:[255,0,0,255],..Default::default()};
 p.apply(&[Edit::AddAsset{id:"g".into(),asset:Asset::generated("Red".into(),240000,g)},Edit::AddClip{clip:Clip::new("c".into(),"g".into(),0,0,240000,0)},Edit::SetCurve{id:"c".into(),property:Property::Opacity,curve:Curve{layers:vec![],default:0.0,keys:vec![Keyframe{tick:0,value:0.0,easing:Easing::Linear},Keyframe{tick:8000,value:1.0,easing:Easing::Linear}]}},Edit::SetMotionBlur{settings:MotionBlur{samples:4,shutter_angle:180}}]).unwrap();
 let tmp=tempfile::tempdir().unwrap();let mut s=video_editor::native_render::Session::new(&p,&tmp.path().join("p.json"),video_editor::compositor::Acceleration::Cpu).unwrap();
 assert_eq!(s.frame(0).unwrap().get_pixel(32,32).0,[16,0,0,255]);let a=s.frame(1).unwrap();assert_eq!(a,s.frame(1).unwrap());
}
