use video_editor::{Project,Rate,Clip,Asset,MediaKind,Edit,Property,animation::{Curve,Keyframe,Easing,LayerSettings},presets::Catalog};
fn project(kind:MediaKind)->Project{
 let mut p=Project::new(1920,1080,Rate{num:30,den:1},480000);
 p.apply(&[Edit::AddAsset{id:"a".into(),asset:Asset{path:"a".into(),kind,duration:480000,has_audio:kind==MediaKind::Audio,generator:None}},Edit::AddClip{clip:Clip::new("c".into(),"a".into(),0,0,480000,0)}]).unwrap();p
}
fn settings(name:&str)->LayerSettings{LayerSettings{name:name.into(),..Default::default()}}
#[test]fn layers_compose_without_destroying_keys_and_survive_split(){
 let mut p=project(MediaKind::Image);let catalog=Catalog::bundled().unwrap();
 let base=Curve{default:0.0,keys:vec![Keyframe{tick:0,value:10.0,easing:Easing::Linear},Keyframe{tick:480000,value:40.0,easing:Easing::Linear}],layers:vec![]};
 p.apply(&[Edit::SetCurve{id:"c".into(),property:Property::X,curve:base.clone()}]).unwrap();
 for (id,layer,at,len) in [("studio.title-sweep","entrance",0,120000),("motion.cinematic-drift","camera",0,480000),("studio.graphic-out","exit",360000,120000)]{
  let ops=catalog.layer_edits(&p,"c",id,layer,at,len,settings(layer)).unwrap();p.apply(&ops).unwrap();
 }
 assert_eq!(p.clips[0].x.keys,base.keys);assert_eq!(p.clips[0].motion_layers().len(),3);
 let old=p.clips[0].clone();let text=serde_json::to_string(&p).unwrap();let loaded:Project=serde_json::from_str(&text).unwrap();loaded.validate().unwrap();
 for t in (0..480000).step_by(977){assert!((loaded.clips[0].x.sample(t)-old.x.sample(t)).abs()<1e-9);}
 p.apply(&[Edit::SplitClip{id:"c".into(),new_id:"right".into(),tick:145231}]).unwrap();
 for prop in Property::ALL{for t in (0..480000).step_by(719){let (c,local)=if t<145231{(&p.clips[0],t)}else{(&p.clips[1],t-145231)};assert!((prop.get(c).sample(local)-prop.get(&old).sample(t)).abs()<1e-8,"{prop:?} {t}");}}
}
#[test]fn layer_controls_are_atomic_and_weighted(){
 let mut p=project(MediaKind::Image);let c=Catalog::bundled().unwrap();
 let ops=c.layer_edits(&p,"c","studio.title-sweep","entrance",0,120000,settings("Entrance")).unwrap();p.apply(&ops).unwrap();
 let full=p.clips[0].x.sample(0);assert!(full>0.0);
 let mut s=settings("Entrance");s.weight=0.5;
 p.apply(&[Edit::SetMotionLayer{id:"c".into(),layer_id:"entrance".into(),settings:s.clone()}]).unwrap();
 assert!((p.clips[0].x.sample(0)-full*0.5).abs()<1e-9);
 p.apply(&[Edit::RetimeMotionLayer{id:"c".into(),layer_id:"entrance".into(),start:120000,end:360000}]).unwrap();
 assert_eq!(p.clips[0].x.sample(0),0.0);assert!((p.clips[0].x.sample(120000)-full*0.5).abs()<1e-9);
 let saved=serde_json::to_string(&p).unwrap();
 assert!(p.apply(&[Edit::RetimeMotionLayer{id:"c".into(),layer_id:"entrance".into(),start:0,end:1}]).is_err());assert_eq!(serde_json::to_string(&p).unwrap(),saved);
 s.enabled=false;p.apply(&[Edit::SetMotionLayer{id:"c".into(),layer_id:"entrance".into(),settings:s}]).unwrap();assert_eq!(p.clips[0].x.sample(120000),0.0);
 p.apply(&[Edit::RemoveMotionLayer{id:"c".into(),layer_id:"entrance".into()}]).unwrap();assert!(p.clips[0].motion_layers().is_empty());
}
#[test]fn layer_volume_is_sample_clock_accurate(){
 let mut p=project(MediaKind::Audio);let c=Catalog::bundled().unwrap();
 let ops=c.layer_edits(&p,"c","motion.audio-duck","duck",0,480000,settings("Duck")).unwrap();p.apply(&ops).unwrap();
 let read=|s:&video_editor::audio::Span|Ok(vec![0.5;s.frames as usize*2]);
 let full=video_editor::audio::mix(&p,23000,4096,read).unwrap();
 let mut pieces=video_editor::audio::mix(&p,23000,1000,read).unwrap();pieces.extend(video_editor::audio::mix(&p,24000,3096,read).unwrap());
 assert_eq!(full,pieces);assert!(full.iter().all(|v|(*v-0.125).abs()<1e-6));
}

#[test]fn stack_order_and_track_edits_are_exact_and_transactional(){
 use video_editor::{MotionLayerTrack,animation::LayerMode};
 let mut p=project(MediaKind::Image);
 let keys=|value|vec![Keyframe{tick:0,value,easing:Easing::Linear},Keyframe{tick:240000,value,easing:Easing::Linear}];
 let track=|mode,value|MotionLayerTrack{property:Property::X,mode,keys:keys(value)};
 for (id,mode,value) in [("add",LayerMode::Add,10.0),("multiply",LayerMode::Multiply,2.0)]{
  p.apply(&[Edit::AddMotionLayer{id:"c".into(),layer_id:id.into(),settings:settings(id),tracks:vec![track(mode,value)]}]).unwrap();
 }
 assert_eq!(p.clips[0].x.sample(120000),20.0);
 p.apply(&[Edit::ReorderMotionLayers{id:"c".into(),order:vec!["multiply".into(),"add".into()]}]).unwrap();
 assert_eq!(p.clips[0].x.sample(120000),10.0);assert_eq!(p.clips[0].motion_layers()[0].id,"multiply");
 p.apply(&[Edit::SetMotionLayerTrack{id:"c".into(),layer_id:"add".into(),track:track(LayerMode::Add,25.0)}]).unwrap();
 assert_eq!(p.clips[0].x.sample(120000),25.0);
 let before=serde_json::to_string(&p).unwrap();let mut bad=track(LayerMode::Add,50.0);bad.keys[0].tick=1;
 assert!(p.apply(&[Edit::SetMotionLayerTrack{id:"c".into(),layer_id:"add".into(),track:bad}]).is_err());
 assert!(p.apply(&[Edit::ReorderMotionLayers{id:"c".into(),order:vec!["add".into(),"add".into()]}]).is_err());
 assert_eq!(before,serde_json::to_string(&p).unwrap());
 let q:Project=serde_json::from_str(&before).unwrap();q.validate().unwrap();assert_eq!(q.clips[0].x.sample(120000),25.0);
}

#[test]fn saved_motion_stacks_retain_timing_and_scale(){
 let mut p=project(MediaKind::Image);let catalog=Catalog::bundled().unwrap();
 let ops=catalog.stack_edits(&p,"c","studio.title-sequence","first",0,480000).unwrap();p.apply(&ops).unwrap();
 let mut settings=p.clips[0].motion_layers()[1].settings.clone();settings.weight=0.45;
 let id=p.clips[0].motion_layers()[1].id.clone();p.apply(&[Edit::SetMotionLayer{id:"c".into(),layer_id:id,settings}]).unwrap();
 let captured=Catalog::capture_stack(&p,"c","custom.saved","Captured").unwrap();
 let mut q=project(MediaKind::Image);let ops=captured.stack_edits(&q,"c","custom.saved","second",0,480000).unwrap();q.apply(&ops).unwrap();
 for prop in Property::ALL{for tick in (0..=480000).step_by(1200){assert!((prop.get(&p.clips[0]).sample(tick)-prop.get(&q.clips[0]).sample(tick)).abs()<1e-8,"{prop:?} at {tick}");}}
 let mut small=project(MediaKind::Image);small.width=960;small.height=540;let ops=captured.stack_edits(&small,"c","custom.saved","scaled",0,240000).unwrap();small.apply(&ops).unwrap();
 for prop in [Property::X,Property::Y]{for tick in (0..=240000).step_by(600){assert!((prop.get(&p.clips[0]).sample(tick*2)*0.5-prop.get(&small.clips[0]).sample(tick)).abs()<1e-7);}}
 let before=serde_json::to_string(&q).unwrap();assert!(captured.stack_edits(&q,"c","custom.saved","second",0,480000).is_err());assert_eq!(before,serde_json::to_string(&q).unwrap());
 for id in catalog.stacks.keys(){let mut t=project(MediaKind::Image);let ops=catalog.stack_edits(&t,"c",id,"demo",0,480000).unwrap();t.apply(&ops).unwrap();}
}
