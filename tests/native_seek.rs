#![cfg(feature="native-media")]
use video_editor::{Project,Rate,Edit,Clip,probe,TICKS_PER_SECOND,compositor::Acceleration,native_render::Session};
#[test]
fn seek_matches_sequential(){
    let Ok(media)=std::env::var("VE_SEEK_TEST_MEDIA") else{return};
    let path=std::path::PathBuf::from(media).canonicalize().unwrap();
    let mut p=Project::new(160,90,Rate{num:30,den:1},6*TICKS_PER_SECOND);
    p.apply(&[Edit::AddAsset{id:"v".into(),asset:probe(&path,None).unwrap()},Edit::AddClip{clip:Clip::new("c".into(),"v".into(),0,0,6*TICKS_PER_SECOND,0)}]).unwrap();
    let project=path.parent().unwrap().join("project.json");
    let mut seq=Session::new(&p,&project,Acceleration::Cpu).unwrap();
    let mut expected=std::collections::BTreeMap::new();
    for i in 0..180{let img=seq.frame(i).unwrap();if [0,5,59,120,175].contains(&i){expected.insert(i,img);}}
    let mut seek=Session::new(&p,&project,Acceleration::Cpu).unwrap();
    for i in [120,5,175,59,0,120]{assert_eq!(seek.frame(i).unwrap(),expected[&i],"frame {i}");}
}
