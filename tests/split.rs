use video_editor::{Asset,Clip,Edit,MediaKind,Project,Property,Rate,animation::{Curve,Keyframe,Easing},audio};
#[test]fn split_preserves_nonlinear_curves_and_sample_clock(){
 let mut p=Project::new(160,90,Rate{num:30000,den:1001},240000);
 let curve=Curve{layers:vec![],default:1.0,keys:vec![Keyframe{tick:0,value:0.4,easing:Easing::SpringSettle{damping:4.0,frequency:17.0}},Keyframe{tick:120000,value:1.0,easing:Easing::Smootherstep},Keyframe{tick:200000,value:0.2,easing:Easing::Linear}]};
 let a=Asset{path:"source.wav".into(),kind:MediaKind::Audio,duration:240000,has_audio:true,generator:None};
 p.apply(&[Edit::AddAsset{id:"a".into(),asset:a},Edit::AddClip{clip:Clip::new("c".into(),"a".into(),3,7,200000,0)},Edit::SetCurve{id:"c".into(),property:Property::Volume,curve:curve.clone()},Edit::SetAudioFades{id:"c".into(),fade_in:40000,fade_out:90000}]).unwrap();
 let read=|s:&audio::Span|Ok((0..s.frames).flat_map(|i|{let v=((s.source_sample+i)%73) as f32/100.0;[v,-v]}).collect());
 let sample=|p:&Project|{let mut out=vec![];for at in (0..48000u64).step_by(audio::BLOCK){out.extend(audio::mix(p,at,(48000-at).min(audio::BLOCK as u64) as usize,read).unwrap());}out};
 let before=sample(&p);let cut=8008;
 p.apply(&[Edit::SplitClip{id:"c".into(),new_id:"right".into(),tick:cut}]).unwrap();
 assert_eq!(p.clips[0].duration,cut-3);assert_eq!(p.clips[1].source_in,7+cut-3);assert_eq!(p.clips[1].volume.keys[0].tick,-(cut-3));
 for t in [0,5,500,12345,120000]{let right=&p.clips[1];assert!((right.volume.sample(t)-curve.sample(t+cut-3)).abs()<1e-12);}
 assert_eq!(before,sample(&p));
 p.apply(&[Edit::SplitClip{id:"right".into(),new_id:"third".into(),tick:90003}]).unwrap();assert_eq!(before,sample(&p));
 assert!(p.apply(&[Edit::SplitClip{id:"third".into(),new_id:"c".into(),tick:120000}]).is_err());assert_eq!(p.clips.len(),3);assert_eq!(before,sample(&p));
 p.apply(&[Edit::DuplicateClip{id:"third".into(),new_id:"copy".into(),start:90003,track:4}]).unwrap();
 assert_eq!(p.clips[3].source_in,p.clips[2].source_in);assert_eq!(p.clips[3].volume,p.clips[2].volume);
}

#[test]fn trim_window_preserves_all_remaining_curve_samples(){
 let mut c=Clip::new("c".into(),"a".into(),100,50,1000,0);
 c.x=Curve{layers:vec![],default:0.0,keys:vec![Keyframe{tick:0,value:0.0,easing:Easing::EaseInOut},Keyframe{tick:1000,value:100.0,easing:Easing::Linear}]};
 c.fade_in=500;c.fade_out=200;
 let q=video_editor::timeline::trim_window(&c,350,900).unwrap();assert_eq!((q.start,q.source_in,q.duration),(350,300,550));
 for tick in 0..550{assert_eq!(q.x.sample(tick),c.x.sample(tick+250));}
 assert_eq!(q.envelope().offset,250);assert_eq!(q.envelope().duration,1000);
}
