use video_editor::{Project,Rate,Edit,Clip,Asset,MediaKind,animation::{Curve,Keyframe,Easing},compositor::{cpu,Layer}};
use image::{Rgba,RgbaImage};
#[test]fn transform_and_opacity(){
    let mut p=Project::new(160,90,Rate{num:30,den:1},240000);
    p.apply(&[Edit::AddAsset{id:"a".into(),asset:Asset{path:"image.png".into(),kind:MediaKind::Image,duration:240000,has_audio:false}},Edit::AddClip{clip:Clip::new("c".into(),"a".into(),0,0,240000,0)}]).unwrap();
    let opacity=Curve{default:1.0,keys:vec![Keyframe{tick:0,value:0.0,easing:Easing::Linear},Keyframe{tick:240000,value:1.0,easing:Easing::Linear}]};
    p.apply(&[Edit::SetTransform{id:"c".into(),scale_x:Curve::constant(2.0),scale_y:Curve::constant(0.5),opacity}]).unwrap();
    assert_eq!(p.clips[0].opacity.sample(120000),0.5);
    let img=RgbaImage::from_pixel(1,1,Rgba([200,0,0,128]));
    let result=cpu(3,3,&[Layer{image:&img,x:0,y:0,width:2,height:2,opacity:128}]).unwrap();
    assert_eq!(result.get_pixel(1,1).0,[50,0,0,255]);
    let json=serde_json::to_string(&p).unwrap();let re:Project=serde_json::from_str(&json).unwrap();
    assert_eq!(re.clips[0].scale_x.sample(0),2.0);
}
