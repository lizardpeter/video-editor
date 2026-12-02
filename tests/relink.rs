use video_editor::{Asset,Clip,Edit,MediaKind,Project,Rate,TICKS_PER_SECOND};
#[test]fn relink_preserves_ids_and_validates_trim(){
    let mut p=Project::new(160,90,Rate{num:30,den:1},TICKS_PER_SECOND);
    let asset=Asset{path:"old/video.mp4".into(),kind:MediaKind::Video,duration:TICKS_PER_SECOND,has_audio:false,generator:None};
    p.apply(&[Edit::AddAsset{id:"a".into(),asset:asset.clone()},Edit::AddClip{clip:Clip::new("c".into(),"a".into(),0,0,TICKS_PER_SECOND,0)}]).unwrap();
    let mut bad=asset.clone();bad.duration=1;
    assert!(p.apply(&[Edit::RelinkAsset{id:"a".into(),asset:bad}]).is_err());
    assert_eq!(p.assets["a"].path,asset.path);
    let mut good=asset;good.path="new/video.mp4".into();good.has_audio=true;
    p.apply(&[Edit::RelinkAsset{id:"a".into(),asset:good}]).unwrap();
    assert_eq!(p.clips[0].asset,"a");assert!(p.assets["a"].has_audio);
}
