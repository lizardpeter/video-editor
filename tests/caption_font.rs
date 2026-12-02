use video_editor::{Project,Rate,Caption,Word,Edit};
#[test]fn font_change_is_transactional(){
 let mut p=Project::new(160,90,Rate{num:30,den:1},240000);
 p.apply(&[Edit::AddCaption{caption:Caption{id:"c".into(),font_id:None,style:Default::default(),words:vec![Word{text:"Hi".into(),start:0,end:240000}]}}]).unwrap();
 let id="a".repeat(64);p.apply(&[Edit::SetCaptionFont{id:"c".into(),font_id:id.clone()}]).unwrap();
 assert!(p.apply(&[Edit::SetCaptionFont{id:"c".into(),font_id:"bad".into()}]).is_err());assert_eq!(p.captions[0].font_id,Some(id));
}
