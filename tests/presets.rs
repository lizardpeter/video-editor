use video_editor::{Project,Rate,Clip,Asset,MediaKind,Edit,Property,presets::Catalog,animation::Easing};
fn project(w:u32,h:u32)->Project{
 let mut p=Project::new(w,h,Rate{num:30,den:1},240000);
 p.apply(&[Edit::AddAsset{id:"a".into(),asset:Asset{path:"a.png".into(),kind:MediaKind::Image,duration:240000,has_audio:false,generator:None}},Edit::AddClip{clip:Clip::new("c".into(),"a".into(),0,0,240000,0)}]).unwrap();p
}
#[test]fn bundled_presets_are_valid_and_resolve_without_runtime_dependency(){
 let c=Catalog::bundled().unwrap();assert!(c.easings.len()>=20);assert!(c.animations.len()>=20);
 for id in c.animations.keys(){let mut p=project(1920,1080);let edits=c.edits(&p,"c",id,0,120000,false).unwrap();p.apply(&edits).unwrap();for prop in Property::ALL{for tick in (0..=120000).step_by(1000){assert!(prop.get(&p.clips[0]).sample(tick).is_finite());}}}
 let mut p=project(1920,1080);p.apply(&c.edits(&p,"c","slide-left",0,120000,false).unwrap()).unwrap();assert!((p.clips[0].x.sample(0)+422.4).abs()<1e-9);assert_eq!(p.clips[0].x.sample(120000),0.0);
 assert!(c.edits(&p,"c","slide-left",0,120000,false).is_err());
 let saved=serde_json::to_string(&p).unwrap();let restored:Project=serde_json::from_str(&saved).unwrap();assert_eq!(p.clips[0].x,restored.clips[0].x);
 let mut small=project(960,540);small.apply(&c.edits(&small,"c","slide-left",0,120000,false).unwrap()).unwrap();assert!((small.clips[0].x.sample(0)*2.0-p.clips[0].x.sample(0)).abs()<1e-9);
}
#[test]fn custom_pack_and_conflict_are_transactional(){
 let mut c=Catalog::bundled().unwrap();
 let pack=r#"{"version":1,"easings":{"mine":{"name":"My curve","easing":{"type":"cubic_bezier","x1":0.12,"y1":0,"x2":0.3,"y2":1}}},"animations":{"mine":{"name":"My animation","category":"Custom","duration_ms":300,"tracks":[{"property":"opacity","keys":[{"at":0,"value":0,"easing":"mine"},{"at":1,"value":1}]}]}}}"#;
 c.merge(serde_json::from_str(pack).unwrap()).unwrap();let before=serde_json::to_string(&c).unwrap();assert!(c.merge(serde_json::from_str(&pack.replace("My curve","Different")).unwrap()).is_err());assert_eq!(before,serde_json::to_string(&c).unwrap());
 let mut p=project(1280,720);let edits=c.edits(&p,"c","mine",1000,30000,false).unwrap();p.apply(&edits).unwrap();assert_eq!(p.clips[0].opacity.sample(1000),0.0);assert_eq!(p.clips[0].opacity.sample(31000),1.0);
}
#[test]fn smooth_easing_has_exact_endpoints(){
 for e in [Easing::Smoothstep,Easing::Smootherstep,Easing::SineInOut,Easing::SpringSettle{damping:4.0,frequency:17.0}]{assert_eq!(e.sample(0.0),0.0);assert_eq!(e.sample(1.0),1.0);assert!((e.sample(0.999999)-1.0).abs()<0.00001);}
}

#[test]fn captured_motion_scales_with_canvas_and_retains_easing(){
 let catalog=Catalog::bundled().unwrap();let mut p=project(1920,1080);let ops=catalog.edits(&p,"c","slide-left",0,120000,false).unwrap();p.apply(&ops).unwrap();
 let captured=Catalog::capture(&p,"c","custom.slide","My slide").unwrap();
 let mut q=project(960,540);let ops=captured.edits(&q,"c","custom.slide",0,240000,false).unwrap();q.apply(&ops).unwrap();
 for tick in (0..=240000).step_by(1000){assert!((q.clips[0].x.sample(tick)*2.0-p.clips[0].x.sample(tick)).abs()<1e-8);}
}

#[test]fn extended_easing_families_are_deterministic_and_validate(){
 let catalog=Catalog::bundled().unwrap();assert!(catalog.easings.len()>=45);assert!(catalog.animations.len()>=52);
 for named in catalog.easings.values(){let e=named.easing;assert!(e.valid());assert_eq!(e.sample(1.0),1.0);for i in 0..=1000{assert!(e.sample(i as f64/1000.0).is_finite());}}
 let a=Easing::PowerIn{exponent:3.0};assert_eq!(a.sample(0.5),0.125);
 assert_eq!(Easing::PowerOut{exponent:3.0}.sample(0.5),0.875);
 assert!(Easing::BackOut{overshoot:1.7}.sample(0.7)>1.0);
 assert!(!Easing::PowerIn{exponent:0.0}.valid());assert!(!Easing::BackOut{overshoot:f64::NAN}.valid());
 let e=Easing::BounceOut;assert_eq!(e.sample(0.0),0.0);assert!((e.sample(1.0/2.75)-1.0).abs()<1e-9);
}

#[test]fn studio_motion_rest_and_velocity_are_well_defined(){
 let catalog=Catalog::bundled().unwrap();assert!(catalog.easings.len()>=55&&catalog.animations.len()>=62);
 let e=catalog.easings["studio.fast-settle"].easing;
 assert!(e.sample(0.25)>0.50&&e.sample(0.5)>0.82);
 let b=Easing::CubicBezier{x1:0.12,y1:0.0,x2:0.15,y2:1.0};
 for i in 0..=1000{let t=i as f64/1000.0;assert!((e.sample(t)-b.sample(t)).abs()<1e-10);}
 let speeds=e.speed_samples(256);assert_eq!(speeds.len(),256);assert!((speeds.iter().sum::<f64>()/256.0-1.0).abs()<1e-10);
 let peak=speeds.iter().enumerate().max_by(|a,b|a.1.total_cmp(b.1)).unwrap().0;assert!(peak<64);assert!(speeds[255]<0.01);
 for z in [0.42,0.72,0.9999999,1.0,1.0000001,1.3,2.0]{let e=Easing::DampedSpring{damping_ratio:z,cycles:2.0};
 assert!(e.valid());assert_eq!(e.sample(0.0),0.0);assert_eq!(e.sample(1.0),1.0);
 assert!(e.sample(1e-6).abs()<1e-8);assert!((e.sample(1.0-1e-6)-1.0).abs()<1e-8);
 for i in 0..=1000{assert!(e.sample(i as f64/1000.0).is_finite());}}
 assert!(Easing::DampedSpring{damping_ratio:0.42,cycles:2.0}.sample(0.28)>1.0);
 let invalid=Easing::TemporalBezier{outgoing_influence:0.0,incoming_influence:0.85,outgoing_velocity:0.0,incoming_velocity:0.0};assert!(!invalid.valid());
}
