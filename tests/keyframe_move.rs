use video_editor::{Project,Rate,Asset,MediaKind,Clip,Edit,Property,animation::{Easing,Keyframe}};
#[test]fn moving_key_preserves_easing_and_rejects_collisions(){
 let mut p=Project::new(160,90,Rate{num:30,den:1},240000);
 p.apply(&[Edit::AddAsset{id:"a".into(),asset:Asset{path:"a.png".into(),kind:MediaKind::Image,duration:240000,has_audio:false,generator:None}},Edit::AddClip{clip:Clip::new("c".into(),"a".into(),0,0,240000,0)},Edit::SetKeyframe{id:"c".into(),property:Property::X,key:Keyframe{tick:0,value:0.0,easing:Easing::Smoothstep}},Edit::SetKeyframe{id:"c".into(),property:Property::X,key:Keyframe{tick:120000,value:100.0,easing:Easing::Hold}}]).unwrap();
 p.apply(&[Edit::MoveKeyframe{id:"c".into(),property:Property::X,from:0,to:8000,value:20.0}]).unwrap();assert_eq!(p.clips[0].x.keys[0],Keyframe{tick:8000,value:20.0,easing:Easing::Smoothstep});
 assert!(p.apply(&[Edit::MoveKeyframe{id:"c".into(),property:Property::X,from:8000,to:120000,value:10.0}]).is_err());assert_eq!(p.clips[0].x.keys[0].tick,8000);
 assert!(p.apply(&[Edit::MoveKeyframe{id:"c".into(),property:Property::X,from:8000,to:250000,value:10.0}]).is_err());
}
