use video_editor::{Project,title::TitleRaster,fonts,frame_plan};
fn example()->Project{let p:Project=serde_json::from_str(include_str!("../examples/studio-motion.json")).unwrap();p.validate().unwrap();p}
#[test]fn studio_example_is_self_contained_and_shapable(){
 let p=example();let bytes=fonts::BUNDLED_FONTS.iter().find(|(name,_)|name.contains("Futura")).unwrap().1;
 for a in p.assets.values(){let g=a.generator.as_ref().unwrap();if let Some(t)=&g.title{
   let r=TitleRaster::new(t,g.width,g.height,bytes).unwrap();
   assert!(r.render_at(t.reveal.delay_ticks+t.reveal.duration_ticks).pixels().any(|v|v[3]>0));
 }else{assert_eq!(g.render(0).unwrap().dimensions(),(g.width,g.height));}}
 assert_eq!(p.clips.iter().find(|c|c.id=="headline").unwrap().motion_layers().len(),4);
 assert_eq!(frame_plan::samples(&p,60).unwrap().len(),5);
}
#[cfg(feature="native-media")]
#[test]fn studio_example_composites_and_seeks(){
 let p=example();let dir=tempfile::tempdir().unwrap();
 let mut session=video_editor::native_render::Session::new(&p,&dir.path().join("studio-motion.json"),video_editor::compositor::Acceleration::Cpu).unwrap();
 let first=session.frame(0).unwrap();let middle=session.frame(60).unwrap();let last=session.frame(119).unwrap();
 assert_ne!(first,middle);assert_ne!(middle,last);assert_eq!(middle,session.frame(60).unwrap());
 assert!(middle.pixels().any(|v|v[0]>230&&v[1]>230&&v[2]>230));
}
