use video_editor::{Project,Rate,Clip,Asset,MediaKind,TrackSettings,Edit,audio,frame_plan};
#[test]fn tracks_control_visual_audio_and_locks(){
 let mut p=Project::new(160,90,Rate{num:30,den:1},240000);
 let a=Asset{path:"a.mp4".into(),kind:MediaKind::Video,duration:240000,has_audio:true,generator:None};
 p.apply(&[Edit::AddAsset{id:"a".into(),asset:a},Edit::AddClip{clip:Clip::new("a0".into(),"a".into(),0,0,240000,0)},Edit::AddClip{clip:Clip::new("a1".into(),"a".into(),0,0,240000,1)}]).unwrap();
 assert_eq!(frame_plan::samples(&p,0).unwrap().len(),2);assert_eq!(audio::plan(&p,0,10).unwrap().len(),2);
 let hidden=TrackSettings{name:"Overlay".into(),visible:false,muted:true,locked:true,..Default::default()};
 p.apply(&[Edit::SetTrack{track:1,settings:hidden.clone()}]).unwrap();
 assert_eq!(frame_plan::samples(&p,0).unwrap().len(),1);assert_eq!(audio::plan(&p,0,10).unwrap().len(),1);
 assert!(p.apply(&[Edit::RemoveClip{id:"a1".into()}]).is_err());assert!(p.apply(&[Edit::MoveClip{id:"a0".into(),start:0,track:1}]).is_err());assert!(p.apply(&[Edit::SetGain{id:"a1".into(),gain:0.5}]).is_err());
 assert_eq!(p.clips.len(),2);
 let solo=TrackSettings{visible:true,muted:false,solo:true,locked:false,name:"Solo".into()};
 p.apply(&[Edit::SetTrack{track:1,settings:solo},Edit::SetGain{id:"a1".into(),gain:0.5}]).unwrap();
 let a=audio::plan(&p,0,10).unwrap();assert_eq!(a.len(),1);assert_eq!(a[0].gain,0.5);assert_eq!(frame_plan::samples(&p,0).unwrap().len(),2);
 let restored:Project=serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();assert_eq!(restored.track(1).name,"Solo");assert!(!restored.track_audible(0));
 let mut legacy=serde_json::to_value(&p).unwrap();legacy.as_object_mut().unwrap().remove("tracks");let legacy:Project=serde_json::from_value(legacy).unwrap();assert!(legacy.track_visible(0)&&legacy.track_audible(0));
}
