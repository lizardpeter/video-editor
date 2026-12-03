//! Native workspace presentation helpers. All edits go through the engine's typed API.
use eframe::egui::{self,Color32,Pos2,Rect,Stroke,Vec2,Align2,FontId};
use video_editor::{Clip,Asset,MediaKind,Edit,Property,Rate,TICKS_PER_SECOND,animation::{Curve,Keyframe,Easing}};
pub fn theme(ctx:&egui::Context){
 let mut style=(*ctx.style()).clone();
 style.visuals=egui::Visuals::dark();
 style.visuals.panel_fill=Color32::from_rgb(34,35,38);style.visuals.window_fill=Color32::from_rgb(36,37,40);style.visuals.extreme_bg_color=Color32::from_rgb(16,17,19);
 style.visuals.widgets.noninteractive.bg_fill=Color32::from_rgb(39,40,43);
 style.visuals.widgets.inactive.bg_fill=Color32::from_rgb(48,49,52);
 style.visuals.widgets.hovered.bg_fill=Color32::from_rgb(66,67,70);
 style.visuals.widgets.active.bg_fill=Color32::from_rgb(106,79,46);
 style.visuals.selection.bg_fill=Color32::from_rgb(107,79,46);
 style.visuals.selection.stroke=Stroke::new(1.0_f32,Color32::from_rgb(237,169,85));
 style.spacing.item_spacing=Vec2::new(7.0,7.0);style.spacing.interact_size=Vec2::new(35.0,25.0);
 ctx.set_style(style);
}
pub fn timecode(frame:u64,rate:Rate)->String{let fps=(rate.num as f64/rate.den as f64).round().max(1.0) as u64;let s=frame/fps;format!("{:02}:{:02}:{:02}:{:02}",s/3600,s/60%60,s%60,frame%fps)}
pub fn timeline_grid(p:&egui::Painter,r:Rect,tracks:&[i32],duration:i64){
 let head=84.0;let w=(r.width()-head).max(1.0);let base=r.left()+head;
 p.rect_filled(Rect::from_min_size(r.min,Vec2::new(r.width(),28.0)),0.0,Color32::from_rgb(41,42,45));
 p.rect_filled(Rect::from_min_size(r.min,Vec2::new(head,r.height())),0.0,Color32::from_rgb(46,47,50));
 p.text(r.min+Vec2::new(9.0,8.0),Align2::LEFT_TOP,"Time",FontId::proportional(11.0),Color32::LIGHT_GRAY);
 let ideal=duration as f64/TICKS_PER_SECOND as f64/(f64::from(w)/100.0).max(1.0);
 let step=[0.1,0.25,0.5,1.,2.,5.,10.,15.,30.,60.,120.,300.,600.,1800.,3600.].into_iter().find(|v|*v>=ideal).unwrap_or((ideal/3600.0).ceil()*3600.0);
 let ticks=(step*TICKS_PER_SECOND as f64).round().max(1.0) as i64;
 for t in (0..=duration).step_by(ticks as usize).take(5000){
  let x=base+w*t as f32/duration as f32;p.line_segment([Pos2::new(x,r.top()+20.0),Pos2::new(x,r.bottom())],Stroke::new(1.0_f32,Color32::from_gray(54)));
  let s=t as f64/TICKS_PER_SECOND as f64;p.text(Pos2::new(x+3.0,r.top()+3.0),Align2::LEFT_TOP,format!("{s:.1}s"),FontId::monospace(10.0),Color32::LIGHT_GRAY);
 }
 for (i,t) in tracks.iter().enumerate(){let y=r.top()+30.0+i as f32*42.0;p.line_segment([Pos2::new(r.left(),y),Pos2::new(r.right(),y)],Stroke::new(1.0_f32,Color32::from_gray(19)));p.text(Pos2::new(r.left()+10.0,y+18.0),Align2::LEFT_CENTER,format!("Track {t}"),FontId::proportional(11.0),Color32::LIGHT_GRAY);}
}
pub fn clip(p:&egui::Painter,r:Rect,a:&Asset,selected:bool){
 let color=if a.generator.is_some(){Color32::from_rgb(85,70,105)}else{match a.kind{MediaKind::Audio=>Color32::from_rgb(52,90,69),MediaKind::Image=>Color32::from_rgb(102,81,59),MediaKind::Video=>Color32::from_rgb(48,85,112)}};
 p.rect_filled(r,4.0,color);
 if selected{p.rect_stroke(r,4.0,Stroke::new(2.0_f32,Color32::from_rgb(237,169,85)),egui::StrokeKind::Inside);}
 p.with_clip_rect(r).text(r.left_center()+Vec2::new(9.0,0.0),Align2::LEFT_CENTER,a.path.file_name().map(|s|s.to_string_lossy()).unwrap_or_else(||a.path.to_string_lossy()),FontId::proportional(12.0),Color32::WHITE);
}
pub fn properties(ui:&mut egui::Ui,c:&Clip,local:i64)->Vec<Edit>{
 let mut ops=vec![];
 let groups:[(&str,&[Property],bool);4]=[
 ("Transform",&[Property::X,Property::Y,Property::ScaleX,Property::ScaleY,Property::Rotation,Property::Opacity],true),
 ("Color correction",&[Property::Exposure,Property::Brightness,Property::Contrast,Property::Saturation,Property::Warmth,Property::Tint],false),
 ("Mask",&[Property::MaskLeft,Property::MaskTop,Property::MaskRight,Property::MaskBottom,Property::MaskFeather],false),
 ("Audio automation",&[Property::Volume,Property::Pan],false)];
 for (name,props,open) in groups{egui::CollapsingHeader::new(name).default_open(open).show(ui,|ui|{
  for &property in props{let curve=property.get(c);let mut value=curve.base_sample(local);let key=curve.keys.iter().find(|k|k.tick==local);let (min,max)=property.range();ui.horizontal(|ui|{
   ui.label(if curve.layers.is_empty(){property.label().to_owned()}else{format!("{} · base",property.label())});
   if ui.add(egui::DragValue::new(&mut value).range(min..=max).speed(if matches!(property,Property::X|Property::Y|Property::Rotation){1.0}else{0.01})).changed(){
    if curve.keys.is_empty(){let mut next=curve.clone();next.default=value;ops.push(Edit::SetCurve{id:c.id.clone(),property,curve:next});}
    else{ops.push(Edit::SetKeyframe{id:c.id.clone(),property,key:Keyframe{tick:local,value,easing:key.map(|k|k.easing).unwrap_or(Easing::Linear)}});}
   }
   if ui.button(if key.is_some(){"◆"}else{"◇"}).on_hover_text("Toggle keyframe at playhead").clicked(){ops.push(if key.is_some(){Edit::RemoveKeyframe{id:c.id.clone(),property,tick:local}}else{Edit::SetKeyframe{id:c.id.clone(),property,key:Keyframe{tick:local,value,easing:Easing::Linear}}});}
  });}
 });}
 ops
}

pub fn scope_texture(ctx:&egui::Context,mode:video_editor::scopes::Scope,image:&egui::ColorImage)->Option<egui::TextureHandle>{
 let bytes:Vec<u8>=image.pixels.iter().flat_map(|p|p.to_array()).collect();
 let scope=video_editor::scopes::render(mode,image.size[0] as u32,image.size[1] as u32,&bytes).ok()?;
 let rgba=egui::ColorImage::from_rgba_unmultiplied([scope.width() as usize,scope.height() as usize],scope.as_raw());
 Some(ctx.load_texture("program-scope",rgba,egui::TextureOptions::NEAREST))
}

pub fn value_graph(ui:&mut egui::Ui,c:&Clip,property:Property,tick:i64)->Option<Edit>{
 let curve=property.get(c);let points:Vec<_>=(0..=128).map(|i|{let t=(i128::from(c.duration)*i/128) as i64;(t,curve.sample(t))}).collect();
 let base:Vec<_>=points.iter().map(|(t,_)|(*t,curve.base_sample(*t))).collect();
 let (mut lo,mut hi)=(f64::INFINITY,f64::NEG_INFINITY);for (_,v) in points.iter().chain(&base){if v.is_finite(){lo=lo.min(*v);hi=hi.max(*v);}}
 if !lo.is_finite()||!hi.is_finite(){lo=0.;hi=1.;}let pad=(hi-lo).abs().mul_add(0.12,0.05).max(lo.abs()*0.04);lo-=pad;hi+=pad;
 let (rect,_)=ui.allocate_exact_size(Vec2::new(ui.available_width().max(60.0),128.0),egui::Sense::hover());let p=ui.painter_at(rect);p.rect_filled(rect,3.0,Color32::from_rgb(21,22,24));
 let x=|t:i64|rect.left()+8.0+(rect.width()-16.0)*(t as f64/c.duration as f64) as f32;let y=|v:f64|rect.bottom()-8.0-(rect.height()-16.0)*((v-lo)/(hi-lo)) as f32;
 for i in 0..=4{let xx=rect.left()+rect.width()*i as f32/4.0;let yy=rect.top()+rect.height()*i as f32/4.0;p.line_segment([Pos2::new(xx,rect.top()),Pos2::new(xx,rect.bottom())],Stroke::new(1.0_f32,Color32::from_gray(52)));p.line_segment([Pos2::new(rect.left(),yy),Pos2::new(rect.right(),yy)],Stroke::new(1.0_f32,Color32::from_gray(52)));}
 if !curve.layers.is_empty(){p.add(egui::Shape::line(base.iter().filter(|(_,v)|v.is_finite()).map(|(t,v)|Pos2::new(x(*t),y(*v))).collect(),Stroke::new(1.0_f32,Color32::from_rgb(218,171,94))));}
 p.add(egui::Shape::line(points.iter().filter(|(_,v)|v.is_finite()).map(|(t,v)|Pos2::new(x(*t),y(*v))).collect(),Stroke::new(2.0_f32,Color32::from_rgb(130,183,220))));
 p.line_segment([Pos2::new(x(tick),rect.top()),Pos2::new(x(tick),rect.bottom())],Stroke::new(1.0_f32,Color32::from_rgb(237,169,85)));
 for k in curve.keys.iter().filter(|k|k.tick>=0&&k.tick<=c.duration){p.circle_filled(Pos2::new(x(k.tick),y(k.value)),3.5,Color32::from_rgb(237,169,85));}
 if !curve.layers.is_empty(){ui.label("Blue: composed value · Amber: editable base");}
 let mut edit=None;egui::ScrollArea::vertical().id_salt("key-list").max_height(140.0).show(ui,|ui|{for k in curve.keys.iter().filter(|k|k.tick>=0&&k.tick<=c.duration).take(128){ui.push_id(k.tick,|ui|{let mut time=k.tick as f64/TICKS_PER_SECOND as f64;let mut value=k.value;ui.horizontal(|ui|{let a=ui.add(egui::DragValue::new(&mut time).range(0.0..=c.duration as f64/TICKS_PER_SECOND as f64).speed(0.001).suffix(" s"));let b=ui.add(egui::DragValue::new(&mut value).speed(0.01));if a.changed()||b.changed(){edit=Some(Edit::MoveKeyframe{id:c.id.clone(),property,from:k.tick,to:(time*TICKS_PER_SECOND as f64).round() as i64,value});}});});}});
 edit
}

pub fn layer_strip(ui:&mut egui::Ui,duration:i64,start:i64,end:i64,enabled:bool,weight:f64){
 let (rect,_)=ui.allocate_exact_size(Vec2::new(ui.available_width().max(30.0),10.0),egui::Sense::hover());
 ui.painter().rect_filled(rect,3.0,Color32::from_gray(18));
 let x=|t:i64|rect.left()+rect.width()*(t as f64/duration as f64).clamp(0.0,1.0) as f32;
 let r=Rect::from_min_max(Pos2::new(x(start),rect.top()),Pos2::new(x(end),rect.bottom()));
 ui.painter().rect_filled(r,3.0,if enabled{Color32::from_rgb((60.0+40.0*weight) as u8,(80.0+60.0*weight) as u8,(100.0+80.0*weight) as u8)}else{Color32::from_gray(52)});
}
pub fn layer_tracks(ui:&mut egui::Ui,c:&Clip,g:&video_editor::MotionLayerSummary,local:i64,catalog:&video_editor::presets::Catalog)->Option<Edit>{
 use video_editor::{MotionLayerTrack,animation::LayerMode};
 let mut edit=None;
 egui::CollapsingHeader::new("Edit layer keyframes").default_open(false).show(ui,|ui|{
   for &property in &g.properties{ui.push_id(property.label(),|ui|{egui::CollapsingHeader::new(property.label()).default_open(false).show(ui,|ui|{
     let Some(layer)=property.get(c).layers.iter().find(|l|l.id==g.id) else{return};
     let mut mode=layer.mode;let mut keys=layer.keys.clone();let mut changed=false;
     egui::ComboBox::from_id_salt("blend-operation").selected_text(format!("{mode:?}")).show_ui(ui,|ui|{for m in [LayerMode::Add,LayerMode::Multiply,LayerMode::Override]{ui.selectable_value(&mut mode,m,format!("{m:?}"));}});changed|=mode!=layer.mode;
     let mut remove=None;let count=keys.len();
     egui::ScrollArea::vertical().id_salt("layer-key-list").max_height(200.0).show(ui,|ui|{
      for (index,k) in keys.iter_mut().enumerate().take(128){ui.push_id(index,|ui|{
        let mut seconds=k.tick as f64/TICKS_PER_SECOND as f64;
        ui.horizontal(|ui|{let editable=index>0&&index+1<count;
          if ui.add_enabled(editable,egui::DragValue::new(&mut seconds).speed(0.001).suffix(" s")).changed(){k.tick=(seconds*TICKS_PER_SECOND as f64).round() as i64;changed=true;}
          changed|=ui.add(egui::DragValue::new(&mut k.value).speed(0.01).range(-1_000_000.0..=1_000_000.0)).changed();
          if ui.add_enabled(editable,egui::Button::new("−")).clicked(){remove=Some(index);}
        });
        egui::ComboBox::from_id_salt("layer-key-easing").selected_text(format!("{:?}",k.easing)).show_ui(ui,|ui|{for e in catalog.easings.values(){changed|=ui.selectable_value(&mut k.easing,e.easing,&e.name).changed();}});
      });}
     });
     if let Some(index)=remove{keys.remove(index);changed=true;}
     if ui.add_enabled(local>g.start&&local<g.end&&!keys.iter().any(|k|k.tick==local),egui::Button::new("Add key at playhead")).clicked(){keys.push(Keyframe{tick:local,value:layer.value_at(local),easing:Easing::Linear});changed=true;}
     if changed{keys.sort_by_key(|k|k.tick);edit=Some(Edit::SetMotionLayerTrack{id:c.id.clone(),layer_id:g.id.clone(),track:MotionLayerTrack{property,mode,keys}});}
   });});}
 });edit
}
