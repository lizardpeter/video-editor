use video_editor::{Project,Rate,Clip,Asset,MediaKind,Edit,Property,animation::{Keyframe,Easing}};
#[test]fn insert_replace_remove(){
 let mut p=Project::new(160,90,Rate{num:30,den:1},240000);
 p.apply(&[Edit::AddAsset{id:"a".into(),asset:Asset{path:"x.png".into(),kind:MediaKind::Image,duration:240000,has_audio:false,generator:None}},Edit::AddClip{clip:Clip::new("c".into(),"a".into(),0,0,240000,0)}]).unwrap();
 let set=|tick,value|Edit::SetKeyframe{id:"c".into(),property:Property::Opacity,key:Keyframe{tick,value,easing:Easing::EaseInOut}};
 p.apply(&[set(100,1.0),set(0,0.0),set(100,0.8)]).unwrap();
 assert_eq!(p.clips[0].opacity.keys.len(),2);assert!((p.clips[0].opacity.sample(50)-0.4).abs()<0.000001);
 assert!(p.apply(&[set(50,0.1),Edit::RemoveKeyframe{id:"c".into(),property:Property::Opacity,tick:999}]).is_err());
 assert_eq!(p.clips[0].opacity.keys.len(),2);
 p.apply(&[Edit::RemoveKeyframe{id:"c".into(),property:Property::Opacity,tick:0}]).unwrap();
 assert_eq!(p.clips[0].opacity.keys.len(),1);
}
