use video_editor::{Project,Rate,Edit,Clip,Asset,MediaKind,animation::{Curve,Keyframe,Easing},compositor::{cpu,Layer}};
use image::{Rgba,RgbaImage};
#[test]fn transform_and_opacity(){
    let mut p=Project::new(160,90,Rate{num:30,den:1},240000);
    p.apply(&[Edit::AddAsset{id:"a".into(),asset:Asset{path:"image.png".into(),kind:MediaKind::Image,duration:240000,has_audio:false,generator:None}},Edit::AddClip{clip:Clip::new("c".into(),"a".into(),0,0,240000,0)}]).unwrap();
    let opacity=Curve{layers:vec![],default:1.0,keys:vec![Keyframe{tick:0,value:0.0,easing:Easing::Linear},Keyframe{tick:240000,value:1.0,easing:Easing::Linear}]};
    p.apply(&[Edit::SetTransform{id:"c".into(),scale_x:Curve::constant(2.0),scale_y:Curve::constant(0.5),opacity}]).unwrap();
    assert_eq!(p.clips[0].opacity.sample(120000),0.5);
    let img=RgbaImage::from_pixel(1,1,Rgba([200,0,0,128]));
    let result=cpu(3,3,&[Layer{image:&img,x:0,y:0,width:2,height:2,opacity:128,cos_q:16384,sin_q:0,color:Default::default(),blend:Default::default(),raster:Default::default()}]).unwrap();
    assert_eq!(result.get_pixel(1,1).0,[50,0,0,255]);
    let json=serde_json::to_string(&p).unwrap();let re:Project=serde_json::from_str(&json).unwrap();
    assert_eq!(re.clips[0].scale_x.sample(0),2.0);
}

#[test]fn clockwise_rotation_and_timeline(){
    let img=RgbaImage::from_fn(2,2,|x,y|Rgba([1+(x+y*2) as u8,0,0,255]));
    let (cos_q,sin_q)=video_editor::compositor::rotation_coefficients(90.0);
    assert_eq!((cos_q,sin_q),(0,16384));
    let result=cpu(2,2,&[Layer{image:&img,x:0,y:0,width:2,height:2,opacity:255,cos_q,sin_q,color:Default::default(),blend:Default::default(),raster:Default::default()}]).unwrap();
    assert_eq!(result.pixels().map(|p|p[0]).collect::<Vec<_>>(),vec![3,1,4,2]);
    let mut p=Project::new(2,2,Rate{num:30,den:1},240000);
    p.apply(&[Edit::AddAsset{id:"a".into(),asset:Asset{path:"image.png".into(),kind:MediaKind::Image,duration:240000,has_audio:false,generator:None}},Edit::AddClip{clip:Clip::new("c".into(),"a".into(),0,0,240000,0)},Edit::SetRotation{id:"c".into(),rotation:Curve{layers:vec![],default:0.0,keys:vec![Keyframe{tick:0,value:0.0,easing:Easing::Linear},Keyframe{tick:240000,value:180.0,easing:Easing::Linear}]}}]).unwrap();
    let g=video_editor::frame_plan::samples(&p,15).unwrap()[0].geometry(2,2,2,2).unwrap().unwrap();
    assert_eq!((g.cos_q,g.sin_q),(0,16384));
}

#[test]fn custom_anchor_preserves_pivot_and_old_json(){
    let mut p=Project::new(100,100,Rate{num:30,den:1},240000);
    p.apply(&[Edit::AddAsset{id:"a".into(),asset:Asset{path:"image.png".into(),kind:MediaKind::Image,duration:240000,has_audio:false,generator:None}},Edit::AddClip{clip:Clip::new("c".into(),"a".into(),0,0,240000,0)}]).unwrap();
    p.apply(&[Edit::SetAnchor{id:"c".into(),x:0.0,y:0.0},Edit::SetTransform{id:"c".into(),scale_x:Curve::constant(0.5),scale_y:Curve::constant(0.5),opacity:Curve::constant(1.0)}]).unwrap();
    let sample=|p:&Project|video_editor::frame_plan::samples(p,0).unwrap()[0].geometry(100,100,100,100).unwrap().unwrap();
    let g=sample(&p);assert_eq!((g.x,g.y,g.width,g.height),(0,0,50,50));
    p.apply(&[Edit::SetRotation{id:"c".into(),rotation:Curve::constant(90.0)}]).unwrap();
    let g=sample(&p);assert_eq!((g.x,g.y,g.cos_q,g.sin_q),(-50,0,0,16384));
    assert!(p.apply(&[Edit::SetAnchor{id:"c".into(),x:2.0,y:0.0}]).is_err());
    let mut json=serde_json::to_value(&p).unwrap();let clip=json["clips"][0].as_object_mut().unwrap();for k in ["anchor_x","anchor_y","fade_in","fade_out"]{clip.remove(k);}
    let legacy:Project=serde_json::from_value(json).unwrap();assert_eq!((legacy.clips[0].anchor_x,legacy.clips[0].anchor_y),(0.5,0.5));assert_eq!(legacy.clips[0].fade_in,0);legacy.validate().unwrap();
}

#[test]fn animated_grade_uses_shared_frame_clock(){
    use video_editor::{Property,color::Matrix};
    let mut p=Project::new(160,90,Rate{num:30,den:1},240000);
    p.apply(&[Edit::AddAsset{id:"a".into(),asset:Asset{path:"a.png".into(),kind:MediaKind::Image,duration:240000,has_audio:false,generator:None}},Edit::AddClip{clip:Clip::new("c".into(),"a".into(),0,0,240000,0)},Edit::SetCurve{id:"c".into(),property:Property::Saturation,curve:Curve{layers:vec![],default:1.0,keys:vec![Keyframe{tick:0,value:1.0,easing:Easing::Linear},Keyframe{tick:120000,value:0.0,easing:Easing::Linear}]}}]).unwrap();
    assert_eq!(video_editor::frame_plan::samples(&p,0).unwrap()[0].color,Matrix::default());
    let color=video_editor::frame_plan::samples(&p,15).unwrap()[0].color;
    let img=RgbaImage::from_pixel(1,1,Rgba([255,0,0,128]));
    let out=cpu(1,1,&[Layer{image:&img,x:0,y:0,width:1,height:1,opacity:255,cos_q:16384,sin_q:0,color,blend:Default::default(),raster:Default::default()}]).unwrap();
    assert_eq!(out.get_pixel(0,0).0,[27,27,27,255]);
    let json=serde_json::to_string(&p).unwrap();let q:Project=serde_json::from_str(&json).unwrap();assert_eq!(q.clips[0].grade.saturation,p.clips[0].grade.saturation);
}

#[test]fn blend_after_grade_and_before_alpha(){
    use video_editor::color::BlendMode;
    let bottom=RgbaImage::from_pixel(1,1,Rgba([64,64,64,255]));let top=RgbaImage::from_pixel(1,1,Rgba([128,128,128,128]));
    let layers=[Layer{image:&bottom,x:0,y:0,width:1,height:1,opacity:255,cos_q:16384,sin_q:0,color:Default::default(),blend:BlendMode::Normal,raster:Default::default()},Layer{image:&top,x:0,y:0,width:1,height:1,opacity:255,cos_q:16384,sin_q:0,color:Default::default(),blend:BlendMode::Screen,raster:Default::default()}];
    assert_eq!(cpu(1,1,&layers).unwrap().get_pixel(0,0).0,[112,112,112,255]);
}

#[test]fn subpixel_geometry_and_mask_tracks(){
    use video_editor::Property;
    let mut p=Project::new(100,100,Rate{num:30,den:1},240000);
    p.apply(&[Edit::AddAsset{id:"a".into(),asset:Asset{path:"a.png".into(),kind:MediaKind::Image,duration:240000,has_audio:false,generator:None}},Edit::AddClip{clip:Clip::new("c".into(),"a".into(),0,0,240000,0)},Edit::SetCurve{id:"c".into(),property:Property::X,curve:Curve::constant(0.25)},Edit::SetCurve{id:"c".into(),property:Property::MaskRight,curve:Curve::constant(0.5)}]).unwrap();
    let g=video_editor::frame_plan::samples(&p,0).unwrap()[0].geometry(100,100,100,100).unwrap().unwrap();
    assert_eq!(g.x,0);assert_eq!(g.raster.offset_x_q8,64);assert_eq!(g.raster.mask[4],16384);
    assert_eq!(g.raster.coverage(25*32768,50*32768,100,100),255);
    assert_eq!(g.raster.coverage(75*32768,50*32768,100,100),0);
    let q:Project=serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();assert_eq!(q.clips[0].mask.right.default,0.5);
}
