use video_editor::{Project,Rate,Edit,Clip,Asset,MediaKind,animation::{Curve,Keyframe,Easing},compositor::{cpu,Layer}};
use image::{Rgba,RgbaImage};
#[test]fn transform_and_opacity(){
    let mut p=Project::new(160,90,Rate{num:30,den:1},240000);
    p.apply(&[Edit::AddAsset{id:"a".into(),asset:Asset{path:"image.png".into(),kind:MediaKind::Image,duration:240000,has_audio:false}},Edit::AddClip{clip:Clip::new("c".into(),"a".into(),0,0,240000,0)}]).unwrap();
    let opacity=Curve{default:1.0,keys:vec![Keyframe{tick:0,value:0.0,easing:Easing::Linear},Keyframe{tick:240000,value:1.0,easing:Easing::Linear}]};
    p.apply(&[Edit::SetTransform{id:"c".into(),scale_x:Curve::constant(2.0),scale_y:Curve::constant(0.5),opacity}]).unwrap();
    assert_eq!(p.clips[0].opacity.sample(120000),0.5);
    let img=RgbaImage::from_pixel(1,1,Rgba([200,0,0,128]));
    let result=cpu(3,3,&[Layer{image:&img,x:0,y:0,width:2,height:2,opacity:128,cos_q:16384,sin_q:0}]).unwrap();
    assert_eq!(result.get_pixel(1,1).0,[50,0,0,255]);
    let json=serde_json::to_string(&p).unwrap();let re:Project=serde_json::from_str(&json).unwrap();
    assert_eq!(re.clips[0].scale_x.sample(0),2.0);
}

#[test]fn clockwise_rotation_and_timeline(){
    let img=RgbaImage::from_fn(2,2,|x,y|Rgba([1+(x+y*2) as u8,0,0,255]));
    let (cos_q,sin_q)=video_editor::compositor::rotation_coefficients(90.0);
    assert_eq!((cos_q,sin_q),(0,16384));
    let result=cpu(2,2,&[Layer{image:&img,x:0,y:0,width:2,height:2,opacity:255,cos_q,sin_q}]).unwrap();
    assert_eq!(result.pixels().map(|p|p[0]).collect::<Vec<_>>(),vec![3,1,4,2]);
    let mut p=Project::new(2,2,Rate{num:30,den:1},240000);
    p.apply(&[Edit::AddAsset{id:"a".into(),asset:Asset{path:"image.png".into(),kind:MediaKind::Image,duration:240000,has_audio:false}},Edit::AddClip{clip:Clip::new("c".into(),"a".into(),0,0,240000,0)},Edit::SetRotation{id:"c".into(),rotation:Curve{default:0.0,keys:vec![Keyframe{tick:0,value:0.0,easing:Easing::Linear},Keyframe{tick:240000,value:180.0,easing:Easing::Linear}]}}]).unwrap();
    let g=video_editor::frame_plan::samples(&p,15).unwrap()[0].geometry(2,2,2,2).unwrap().unwrap();
    assert_eq!((g.cos_q,g.sin_q),(0,16384));
}
