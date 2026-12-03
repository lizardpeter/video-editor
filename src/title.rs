//! Deterministic shaped title graphics. Font bytes are explicit, and glyph bitmaps are reused.
use anyhow::{ensure,Context,Result};
use image::{Rgba,RgbaImage};
use serde::{Serialize,Deserialize};
use std::collections::{BTreeMap,BTreeSet};
use crate::animation::Easing;

#[derive(Debug,Clone,Copy,PartialEq,Eq,Default,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum Align{Left,#[default]Center,Right}
impl Align{pub const ALL:[Self;3]=[Self::Left,Self::Center,Self::Right];}
#[derive(Debug,Clone,Copy,PartialEq,Eq,Default,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum VerticalAlign{Top,#[default]Center,Bottom}
impl VerticalAlign{pub const ALL:[Self;3]=[Self::Top,Self::Center,Self::Bottom];}
#[derive(Debug,Clone,Copy,PartialEq,Eq,Default,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum RevealMode{#[default]None,Typewriter,Character,Word,Line}
impl RevealMode{pub const ALL:[Self;5]=[Self::None,Self::Typewriter,Self::Character,Self::Word,Self::Line];}
#[derive(Debug,Clone,Copy,PartialEq,Eq,Default,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum RevealOrder{#[default]Forward,Reverse,CenterOut,OutsideIn}
impl RevealOrder{
 pub const ALL:[Self;4]=[Self::Forward,Self::Reverse,Self::CenterOut,Self::OutsideIn];
 fn rank(self,index:usize,count:usize)->usize{
   debug_assert!(index<count);
   let center=(count-1)/2;
   let center_rank=if count%2==0{
     if index<=center{2*(center-index)}else{2*(index-center)-1}
   }else if index<center{2*(center-index)-1}else{2*(index-center)};
   match self{Self::Forward=>index,Self::Reverse=>count-1-index,Self::CenterOut=>center_rank,Self::OutsideIn=>count-1-center_rank}
 }
}
#[derive(Debug,Clone,Serialize,Deserialize,PartialEq)]
#[serde(default)]
pub struct Reveal{
 pub mode:RevealMode,pub delay_ticks:i64,pub duration_ticks:i64,pub stagger:f64,pub offset_y:f64,pub easing:Easing,
 pub order:RevealOrder,pub offset_x:f64,pub start_scale:f64,pub start_rotation:f64,pub fade:bool,
}
impl Default for Reveal{fn default()->Self{Self{mode:RevealMode::None,delay_ticks:0,duration_ticks:144000,stagger:0.65,offset_y:24.0,order:RevealOrder::Forward,offset_x:0.0,start_scale:1.0,start_rotation:0.0,fade:true,easing:Easing::TemporalBezier{outgoing_influence:0.12,incoming_influence:0.85,outgoing_velocity:0.0,incoming_velocity:0.0}}}}
impl Reveal{
 /// Once settled, the title source is immutable regardless of later clip transforms.
 pub fn settled_at(&self,tick:i64)->bool{self.mode==RevealMode::None||tick>=self.delay_ticks.saturating_add(self.duration_ticks)}
 pub fn valid(&self)->bool{(0..=144000000).contains(&self.delay_ticks)&&(1..=144000000).contains(&self.duration_ticks)&&(0.0..=0.95).contains(&self.stagger)&&(-512.0..=512.0).contains(&self.offset_y)&&(-512.0..=512.0).contains(&self.offset_x)&&(0.1..=2.0).contains(&self.start_scale)&&(-180.0..=180.0).contains(&self.start_rotation)&&self.easing.valid()}
 // Return eased phase for an active unit, or None before its reveal.
 fn phase(&self,tick:i64,index:usize,count:usize)->Option<f64>{
   if self.mode==RevealMode::None{return Some(1.0)}
   if tick<self.delay_ticks{return None}
   if self.settled_at(tick){return Some(1.0)}
   let t=((i128::from(tick)-i128::from(self.delay_ticks)) as f64/self.duration_ticks as f64).clamp(0.0,1.0);
   let rank=self.order.rank(index,count);
   if self.mode==RevealMode::Typewriter{return if rank<((t*count as f64).floor() as usize){Some(1.0)}else{None}}
   let stagger=if count<=1{0.0}else{self.stagger*rank as f64/(count-1) as f64};
   let span=if count<=1{1.0}else{1.0-self.stagger};
   if t<stagger{return None}
   let local=((t-stagger)/span).clamp(0.0,1.0);
   if local>=1.0{return Some(1.0)}
   let e=self.easing.sample(local);Some(if e.is_finite(){e.clamp(-2.0,3.0)}else{local})
 }
}
#[derive(Debug,Clone,Serialize,Deserialize,PartialEq)]
#[serde(default)]
pub struct Title{
 pub text:String,pub font_id:String,pub font_px:f64,pub tracking_em:f64,pub line_height:f64,pub padding:u32,pub align:Align,pub vertical:VerticalAlign,
 /// Opt-in word wrapping; false retains exact layout of existing projects.
 pub wrap_words:bool,
 pub fill:[u8;4],pub outline:[u8;4],pub outline_px:u32,pub shadow:[u8;4],pub shadow_x:i32,pub shadow_y:i32,pub reveal:Reveal,
 /// Approximate Gaussian standard deviations in source pixels. Zero is an exact hard mask.
 pub shadow_blur:u32,pub glow:[u8;4],pub glow_blur:u32,pub glow_strength:u32,
}
impl Default for Title{fn default()->Self{Self{text:"YOUR TITLE".into(),font_id:String::new(),font_px:88.0,tracking_em:0.0,line_height:1.2,padding:16,align:Align::Center,vertical:VerticalAlign::Center,wrap_words:false,fill:[255,255,255,255],outline:[0,0,0,255],outline_px:0,shadow:[0,0,0,0],shadow_x:2,shadow_y:4,reveal:Reveal::default(),shadow_blur:0,glow:[80,160,255,0],glow_blur:12,glow_strength:150}}}
impl Title{
 pub fn validate(&self,width:u32,height:u32)->Result<()>{
   ensure!((1..=4096).contains(&width)&&(1..=4096).contains(&height),"Invalid title dimensions");
   ensure!(!self.text.trim().is_empty()&&self.text.len()<=2048&&self.text.split('\n').count()<=32&&self.text.chars().count()<=512&&self.text.chars().all(|c|!c.is_control()||c=='\n'),"Title must be 1..512 characters, at most 32 lines; use explicit line breaks");
   ensure!(self.font_id.len()==64&&self.font_id.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)),"Title requires an exact font ID");
   ensure!((4.0..=512.0).contains(&self.font_px)&&(-0.1..=0.5).contains(&self.tracking_em)&&(0.8..=3.0).contains(&self.line_height),"Invalid typography");
   ensure!(self.padding<=256&&self.padding.saturating_mul(2)<width.min(height)&&self.outline_px<=8&&(-64..=64).contains(&self.shadow_x)&&(-64..=64).contains(&self.shadow_y)&&self.reveal.valid()&&self.shadow_blur<=32&&self.glow_blur<=32&&self.glow_strength<=400,"Invalid title style");
   Ok(())
 }
}
struct Bitmap{w:usize,h:usize,xmin:i32,ymin:i32,alpha:Vec<u8>,outline:Vec<u8>}
struct Glyph{id:u16,x:i32,y:i32,unit:usize}
struct Draft{id:u16,x:f64,y:f64,cluster:u32,word:usize,line:usize}
pub struct TitleRaster{width:u32,height:u32,spec:Title,bitmaps:BTreeMap<u16,Bitmap>,glyphs:Vec<Glyph>,units:usize,pivots:Vec<(f64,f64)>,bytes:usize}
fn expanded(alpha:&[u8],w:usize,h:usize,r:usize)->Vec<u8>{
 if r==0||w==0||h==0{return vec![]}
 let ow=w+2*r;let oh=h+2*r;let mut dst=vec![0u8;ow*oh];
 // Circular dilation of the anti-aliased coverage. Done once per unique glyph.
 let rr=(r*r) as i32;
 let offsets:Vec<(i32,i32)>=(-(r as i32)..=r as i32).flat_map(|dy|(-(r as i32)..=r as i32).filter_map(move|dx|if dx*dx+dy*dy<=rr{Some((dx,dy))}else{None})).collect();
 for y in 0..h{for x in 0..w{let v=alpha[y*w+x];if v==0{continue}for &(dx,dy) in &offsets{
   let at=((y+r) as i32+dy) as usize*ow+((x+r) as i32+dx) as usize;dst[at]=dst[at].max(v);
 }}}
 dst
}
fn stamp(mask:&mut [u8],width:usize,height:usize,alpha:&[u8],w:usize,h:usize,x:i32,y:i32,opacity:u8){
 if opacity==0||w==0||h==0{return}
 let x0=x.max(0) as usize;let y0=y.max(0) as usize;let x1=(i64::from(x)+w as i64).clamp(0,width as i64) as usize;let y1=(i64::from(y)+h as i64).clamp(0,height as i64) as usize;
 if x0>=x1||y0>=y1{return}
 for yy in y0..y1{let row=(yy as i64-i64::from(y)) as usize*w;for xx in x0..x1{
   let v=(u16::from(alpha[row+(xx as i64-i64::from(x)) as usize])*u16::from(opacity)+127)/255;
   let d=&mut mask[yy*width+xx];*d=(*d).max(v as u8);
 }}
}
// Inverse-map coverage pixels around the shared word/line/cluster pivot.
 // Bilinear coverage preserves antialiasing during subpixel translation/rotation/scale.
struct GlyphTransform{cx:f64,cy:f64,dx:f64,dy:f64,scale:f64,sin:f64,cos:f64}
impl GlyphTransform{
 fn forward(&self,x:f64,y:f64)->(f64,f64){
   let x=(x-self.cx)*self.scale;let y=(y-self.cy)*self.scale;
   (self.cx+self.dx+x*self.cos-y*self.sin,self.cy+self.dy+x*self.sin+y*self.cos)
 }
 fn inverse(&self,x:f64,y:f64)->(f64,f64){
   let x=x-self.cx-self.dx;let y=y-self.cy-self.dy;
   (self.cx+(x*self.cos+y*self.sin)/self.scale,self.cy+(-x*self.sin+y*self.cos)/self.scale)
 }
}
fn stamp_transformed(mask:&mut [u8],width:usize,height:usize,alpha:&[u8],w:usize,h:usize,x:i32,y:i32,opacity:u8,t:&GlyphTransform){
 if opacity==0||w==0||h==0{return}
 // Extend by a half pixel for the bilinear filter's transparent border.
 let left=x as f64-0.5;let top=y as f64-0.5;let right=x as f64+w as f64+0.5;let bottom=y as f64+h as f64+0.5;
 let corners=[t.forward(left,top),t.forward(right,top),t.forward(left,bottom),t.forward(right,bottom)];
 let x0=corners.iter().map(|p|p.0).fold(f64::INFINITY,f64::min).floor().clamp(0.0,width as f64) as usize;
 let x1=corners.iter().map(|p|p.0).fold(f64::NEG_INFINITY,f64::max).ceil().clamp(0.0,width as f64) as usize;
 let y0=corners.iter().map(|p|p.1).fold(f64::INFINITY,f64::min).floor().clamp(0.0,height as f64) as usize;
 let y1=corners.iter().map(|p|p.1).fold(f64::NEG_INFINITY,f64::max).ceil().clamp(0.0,height as f64) as usize;
 let read=|sx:i32,sy:i32|->f64{if sx>=0&&sy>=0&&(sx as usize)<w&&(sy as usize)<h{f64::from(alpha[sy as usize*w+sx as usize])}else{0.0}};
 for yy in y0..y1{for xx in x0..x1{
   let (sx,sy)=t.inverse(xx as f64+0.5,yy as f64+0.5);
   let sx=sx-x as f64-0.5;let sy=sy-y as f64-0.5;
   let ix=sx.floor() as i32;let iy=sy.floor() as i32;let fx=sx-ix as f64;let fy=sy-iy as f64;
   let a=read(ix,iy)*(1.0-fx)+read(ix+1,iy)*fx;
   let b=read(ix,iy+1)*(1.0-fx)+read(ix+1,iy+1)*fx;
   let coverage=((a*(1.0-fy)+b*fy)*f64::from(opacity)/255.0).round() as u8;
   let d=&mut mask[yy*width+xx];*d=(*d).max(coverage);
 }}
}
// Three separable box filters approximate a Gaussian. Rolling sums make each
// pass O(pixels), independent of radius. Q8 intermediates retain faint halos.
fn blur_radii(sigma:u32)->[usize;3]{
 let r=sigma.min(32) as usize;
 [r.saturating_sub(1),r,r]
}
fn blur_support(sigma:u32)->usize{blur_radii(sigma).iter().sum()}
fn box_horizontal(src:&[u16],dst:&mut [u16],w:usize,h:usize,r:usize){
 let div=(2*r+1) as u32;
 for y in 0..h{
   let row=y*w;let mut sum:u32=src[row..row+(r+1).min(w)].iter().map(|&a|u32::from(a)).sum();
   for x in 0..w{
     dst[row+x]=((sum+div/2)/div) as u16;
     if x>=r{sum-=u32::from(src[row+x-r]);}
     if x+r+1<w{sum+=u32::from(src[row+x+r+1]);}
   }
 }
}
fn box_vertical(src:&[u16],dst:&mut [u16],w:usize,h:usize,r:usize){
 let div=(2*r+1) as u32;let mut sums=vec![0u32;w];
 for y in 0..(r+1).min(h){for x in 0..w{sums[x]+=u32::from(src[y*w+x]);}}
 for y in 0..h{
   for x in 0..w{
     dst[y*w+x]=((sums[x]+div/2)/div) as u16;
     if y>=r{sums[x]-=u32::from(src[(y-r)*w+x]);}
     if y+r+1<h{sums[x]+=u32::from(src[(y+r+1)*w+x]);}
   }
 }
}
// Restrict allocation and convolution to the actual glyph bounds plus the
// finite filter support. Transparent extension at canvas edges is deliberate.
struct SoftMask{x:usize,y:usize,w:usize,h:usize,values:Vec<u16>}
impl SoftMask{
 fn new(mask:&[u8],w:usize,h:usize,sigma:u32)->Self{
   let(mut l,mut t,mut r,mut b)=(w,h,0usize,0usize);
   for (y,row) in mask.chunks_exact(w).enumerate(){
     if let Some(first)=row.iter().position(|&v|v!=0){
       let last=row.iter().rposition(|&v|v!=0).unwrap();
       l=l.min(first);r=r.max(last+1);t=t.min(y);b=b.max(y+1);
     }
   }
   if r<=l||b<=t{return Self{x:0,y:0,w:0,h:0,values:vec![]}}
   let pad=blur_support(sigma);l=l.saturating_sub(pad);t=t.saturating_sub(pad);r=(r+pad).min(w);b=(b+pad).min(h);
   let cw=r-l;let ch=b-t;
   let mut values=Vec::with_capacity(cw*ch);
   for y in t..b{values.extend(mask[y*w+l..y*w+r].iter().map(|&v|u16::from(v)*256));}
   if sigma>0{
     let mut tmp=vec![0u16;values.len()];
     for radius in blur_radii(sigma){if radius>0{box_horizontal(&values,&mut tmp,cw,ch,radius);box_vertical(&tmp,&mut values,cw,ch,radius);}}
   }
   Self{x:l,y:t,w:cw,h:ch,values}
 }
 fn coverage(&self,x:i64,y:i64,strength:u32)->u8{
   if x<self.x as i64||y<self.y as i64{return 0}
   let x=(x-self.x as i64) as usize;let y=(y-self.y as i64) as usize;
   if x>=self.w||y>=self.h{return 0}
   ((u32::from(self.values[y*self.w+x])*strength+12800)/25600).min(255) as u8
 }
}
fn paint(dst:&mut Rgba<u8>,color:[u8;4],coverage:u8){
 let a=((u16::from(color[3])*u16::from(coverage)+127)/255) as u8;
 if a!=0{crate::text::over(dst,[color[0],color[1],color[2]],a);}
}
// Measure shaped advances and actual glyph extents, including tracking and overhang.
fn shaped_width(face:&rustybuzz::Face<'_>,font:&fontdue::Font,spec:&Title,line:&str)->Result<f64>{
 let mut buf=rustybuzz::UnicodeBuffer::new();buf.push_str(line);buf.guess_segment_properties();
 let shaped=rustybuzz::shape(face,&[],buf);
 let scale=spec.font_px/face.units_per_em() as f64;
 let(mut cursor,mut lo,mut hi)=(0.0f64,0.0f64,0.0f64);let mut prev=None;
 for(g,p)in shaped.glyph_infos().iter().zip(shaped.glyph_positions()){
   ensure!(g.glyph_id!=0,"Missing glyph at byte {} of wrapped title",g.cluster);
   if prev.is_some_and(|v|v!=g.cluster){cursor+=spec.tracking_em*spec.font_px;}prev=Some(g.cluster);
   let m=font.metrics_indexed(u16::try_from(g.glyph_id)?,spec.font_px as f32);
   if m.width>0&&m.height>0{let x=cursor+f64::from(p.x_offset)*scale+f64::from(m.xmin);lo=lo.min(x);hi=hi.max(x+m.width as f64);}
   cursor+=f64::from(p.x_advance)*scale;lo=lo.min(cursor);hi=hi.max(cursor);
 }
 Ok(hi-lo)
}
fn layout_lines<'a>(spec:&'a Title,face:&rustybuzz::Face<'_>,font:&fontdue::Font,available:f64)->Result<Vec<&'a str>>{
 let mut lines=Vec::new();
 for paragraph in spec.text.split('\n'){
   if !spec.wrap_words||shaped_width(face,font,spec,paragraph)?<=available{
     lines.push(paragraph);continue;
   }
   // Only break at ordinary spaces. Keep explicit newlines, internal spacing and
   // non-breaking spaces intact; overlong words remain an explicit error.
   let mut start=0;let mut best=None;
   for (i,ch) in paragraph.char_indices(){
     if ch!=' '||i<=start{continue}
     let candidate=paragraph[start..i].trim_end_matches(' ');
     if candidate.is_empty(){continue}
     if shaped_width(face,font,spec,candidate)?<=available{best=Some(i);continue}
     if let Some(end)=best.take(){
       lines.push(paragraph[start..end].trim_end_matches(' '));
       start=end;while paragraph.as_bytes().get(start)==Some(&b' '){start+=1;}
       let candidate=paragraph[start..i].trim_end_matches(' ');
       if !candidate.is_empty()&&shaped_width(face,font,spec,candidate)?<=available{best=Some(i);}
       else if !candidate.is_empty(){anyhow::bail!("Title word is too wide; reduce font size or increase canvas width");}
     }else{anyhow::bail!("Title word is too wide; reduce font size or increase canvas width");}
     ensure!(lines.len()<32,"Wrapped title exceeds 32 lines");
   }
   let tail=paragraph[start..].trim_end_matches(' ');
   if shaped_width(face,font,spec,tail)?<=available{lines.push(tail);}
   else if let Some(end)=best{
     lines.push(paragraph[start..end].trim_end_matches(' '));
     let remainder=paragraph[end..].trim_matches(' ');
     ensure!(shaped_width(face,font,spec,remainder)?<=available,"Title word is too wide; reduce font size or increase canvas width");
     lines.push(remainder);
   }else{anyhow::bail!("Title word is too wide; reduce font size or increase canvas width");}
   ensure!(lines.len()<=32,"Wrapped title exceeds 32 lines");
 }
 ensure!(lines.len()<=32,"Wrapped title exceeds 32 lines");Ok(lines)
}
impl TitleRaster{
 pub fn new(spec:&Title,width:u32,height:u32,bytes:&[u8])->Result<Self>{
   spec.validate(width,height)?;
   let meta=crate::fonts::info(bytes)?;ensure!(meta.id==spec.font_id,"Title font hash mismatch");
   let face=rustybuzz::Face::from_slice(bytes,0).context("Invalid title shaping face")?;
   let font=fontdue::Font::from_bytes(bytes,fontdue::FontSettings::default()).map_err(|e|anyhow::anyhow!("Title rasterizer: {e}"))?;
   let px=spec.font_px as f32;let scale=spec.font_px/face.units_per_em() as f64;
   let metrics=font.horizontal_line_metrics(px).context("Font has no horizontal line metrics")?;
   let ascent=f64::from(metrics.ascent);let descent=f64::from(metrics.descent);let line_step=spec.font_px*spec.line_height;
   let mut drafts=vec![];let mut bitmaps:BTreeMap<u16,Bitmap>=BTreeMap::new();let mut bytes_used=0usize;let mut clusters=BTreeSet::new();let mut words=BTreeSet::new();
   let pad=f64::from(spec.padding);
   let shadow_margin=if spec.shadow[3]>0{spec.shadow_x.abs().max(spec.shadow_y.abs()) as usize+blur_support(spec.shadow_blur)}else{0};
   let glow_margin=if spec.glow[3]>0&&spec.glow_strength>0{blur_support(spec.glow_blur)}else{0};
   let margin=f64::from(spec.outline_px)+shadow_margin.max(glow_margin) as f64;
   let safe=pad+margin;let lines=layout_lines(spec,&face,&font,width as f64-2.0*safe)?;let block_height=ascent-descent+(lines.len()-1) as f64*line_step;
   ensure!(block_height.is_finite()&&block_height+2.0*safe<=height as f64,"Title is too tall for its canvas");
   let block_top=match spec.vertical{VerticalAlign::Top=>safe,VerticalAlign::Center=>(height as f64-block_height)*0.5,VerticalAlign::Bottom=>height as f64-safe-block_height};
   let mut next_word=0usize;
   for (line_index,line) in lines.iter().enumerate(){
     let mut word_positions=vec![];let mut in_word=false;let mut current_word=next_word;
     for (byte,ch) in line.char_indices(){
       if ch.is_whitespace(){in_word=false;}else if !in_word{current_word=next_word;next_word+=1;in_word=true;}
       word_positions.push((byte,current_word));
     }
     let mut buf=rustybuzz::UnicodeBuffer::new();buf.push_str(line);buf.guess_segment_properties();
     let shaped=rustybuzz::shape(&face,&[],buf);let mut cursor=0.0f64;let mut min_x=0.0f64;let mut max_x=0.0f64;let mut prev=None;let mut line_glyphs=vec![];
     for (g,p) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()){
       ensure!(g.glyph_id!=0,"Missing glyph at byte {} of title line {}",g.cluster,line_index+1);
       let id=u16::try_from(g.glyph_id)?;
       if prev.is_some_and(|v|v!=g.cluster){cursor+=spec.tracking_em*spec.font_px;}prev=Some(g.cluster);
       if !bitmaps.contains_key(&id){
         let (m,alpha)=font.rasterize_indexed(id,px);
         ensure!(m.width<=2048&&m.height<=2048,"Title glyph bitmap too large");
         let expanded_len=if spec.outline_px>0&&m.width>0&&m.height>0{(m.width+2*spec.outline_px as usize)*(m.height+2*spec.outline_px as usize)}else{0};
         bytes_used=bytes_used.checked_add(alpha.len()+expanded_len).context("Title bitmap memory overflow")?;
         ensure!(bytes_used<=24*1024*1024,"Title glyph cache exceeds 24 MiB");
         let outline=expanded(&alpha,m.width,m.height,spec.outline_px as usize);
         bitmaps.insert(id,Bitmap{w:m.width,h:m.height,xmin:m.xmin,ymin:m.ymin,alpha,outline});
       }
       let m=&bitmaps[&id];let x=cursor+f64::from(p.x_offset)*scale+f64::from(m.xmin);let y=-f64::from(p.y_offset)*scale-f64::from(m.ymin)-m.h as f64;
       if m.w>0&&m.h>0{
         let word=word_positions.iter().rev().find(|(i,_)|*i<=g.cluster as usize).map(|(_,w)|*w).unwrap_or(0);
         line_glyphs.push(Draft{id,x,y,cluster:g.cluster,word,line:line_index});
         min_x=min_x.min(x);max_x=max_x.max(x+m.w as f64);clusters.insert((line_index,g.cluster));words.insert(word);
       }
       cursor+=f64::from(p.x_advance)*scale;min_x=min_x.min(cursor);max_x=max_x.max(cursor);
     }
     let extent=max_x-min_x;ensure!(extent.is_finite()&&extent+2.0*safe<=width as f64,"Title line {} is too wide; reduce font size or add a line break",line_index+1);
     let line_left=match spec.align{Align::Left=>safe,Align::Center=>(width as f64-extent)*0.5,Align::Right=>width as f64-safe-extent};
     for mut glyph in line_glyphs{glyph.x+=line_left-min_x;glyph.y+=block_top+ascent+line_index as f64*line_step;
       let bitmap=&bitmaps[&glyph.id];
       ensure!(glyph.y-margin>=-0.5&&glyph.y+bitmap.h as f64+margin<=height as f64+0.5,"Title glyph is outside the canvas; increase padding or canvas height");
       drafts.push(glyph);
     }
   }
   ensure!(!drafts.is_empty(),"Title contains no visible glyphs");ensure!(drafts.len()<=2048,"Too many shaped glyphs");
   let cluster_index:BTreeMap<_,_>=clusters.into_iter().enumerate().map(|(i,k)|(k,i)).collect();
   let word_index:BTreeMap<_,_>=words.into_iter().enumerate().map(|(i,k)|(k,i)).collect();
   let line_index:BTreeMap<_,_>=drafts.iter().map(|d|d.line).collect::<BTreeSet<_>>().into_iter().enumerate().map(|(i,k)|(k,i)).collect();
   let units=match spec.reveal.mode{RevealMode::None=>1,RevealMode::Typewriter|RevealMode::Character=>cluster_index.len(),RevealMode::Word=>word_index.len(),RevealMode::Line=>line_index.len()};
   let glyphs:Vec<Glyph>=drafts.into_iter().map(|g|{let unit=match spec.reveal.mode{RevealMode::None=>0,RevealMode::Typewriter|RevealMode::Character=>cluster_index[&(g.line,g.cluster)],RevealMode::Word=>word_index[&g.word],RevealMode::Line=>line_index[&g.line]};Glyph{id:g.id,x:g.x.round() as i32,y:g.y.round() as i32,unit}}).collect();
   let mut bounds=vec![(f64::INFINITY,f64::INFINITY,f64::NEG_INFINITY,f64::NEG_INFINITY);units];
   for g in &glyphs{let m=&bitmaps[&g.id];let b=&mut bounds[g.unit];b.0=b.0.min(g.x as f64);b.1=b.1.min(g.y as f64);b.2=b.2.max(g.x as f64+m.w as f64);b.3=b.3.max(g.y as f64+m.h as f64);}
   let pivots=bounds.into_iter().map(|(l,t,r,b)|((l+r)*0.5,(t+b)*0.5)).collect();
   Ok(Self{width,height,spec:spec.clone(),bitmaps,glyphs,units,pivots,bytes:bytes_used})
 }
 pub fn memory_bytes(&self)->usize{self.bytes+self.glyphs.len()*std::mem::size_of::<Glyph>()+self.pivots.len()*std::mem::size_of::<(f64,f64)>()}
 pub fn render_at(&self,tick:i64)->RgbaImage{
   if self.spec.reveal.mode!=RevealMode::None&&tick<self.spec.reveal.delay_ticks{return RgbaImage::new(self.width,self.height)}
   let w=self.width as usize;let h=self.height as usize;let mut fill=vec![0u8;w*h];let mut outline=if self.spec.outline_px>0{vec![0u8;w*h]}else{vec![]};
   for g in &self.glyphs{
     let reveal=&self.spec.reveal;let Some(phase)=reveal.phase(tick,g.unit,self.units)else{continue};
     let a=if reveal.fade{(phase.clamp(0.0,1.0)*255.0).round() as u8}else{255};if a==0{continue}
     let m=&self.bitmaps[&g.id];let remaining=1.0-phase;
     let dx=reveal.offset_x*remaining;let dy=reveal.offset_y*remaining;
     let scale=(1.0+(reveal.start_scale-1.0)*remaining).clamp(0.05,3.0);
     let rotation=reveal.start_rotation*remaining;
     let r=self.spec.outline_px as usize;
     if dx==0.0&&scale==1.0&&rotation==0.0{
       // Preserve the original integer vertical-only reveal exactly, including settled pixels.
       let y=g.y+dy.round() as i32;
       stamp(&mut fill,w,h,&m.alpha,m.w,m.h,g.x,y,a);
       if !outline.is_empty()&&!m.outline.is_empty(){stamp(&mut outline,w,h,&m.outline,m.w+2*r,m.h+2*r,g.x-r as i32,y-r as i32,a);}
     }else{
       let (cx,cy)=self.pivots[g.unit];let (sin,cos)=rotation.to_radians().sin_cos();
       let t=GlyphTransform{cx,cy,dx,dy,scale,sin,cos};
       stamp_transformed(&mut fill,w,h,&m.alpha,m.w,m.h,g.x,g.y,a,&t);
       if !outline.is_empty()&&!m.outline.is_empty(){stamp_transformed(&mut outline,w,h,&m.outline,m.w+2*r,m.h+2*r,g.x-r as i32,g.y-r as i32,a,&t);}
     }
   }
   let shadow=if self.spec.shadow[3]>0&&self.spec.shadow_blur>0{Some(SoftMask::new(&fill,w,h,self.spec.shadow_blur))}else{None};
   let glow=if self.spec.glow[3]>0&&self.spec.glow_strength>0{Some(SoftMask::new(&fill,w,h,self.spec.glow_blur))}else{None};
   let mut img=RgbaImage::new(self.width,self.height);
   for (x,y,dst) in img.enumerate_pixels_mut(){
     if self.spec.shadow[3]>0{
       let sx=i64::from(x)-i64::from(self.spec.shadow_x);let sy=i64::from(y)-i64::from(self.spec.shadow_y);
       let a=if let Some(m)=&shadow{m.coverage(sx,sy,100)}else if sx>=0&&sy>=0&&sx<w as i64&&sy<h as i64{fill[sy as usize*w+sx as usize]}else{0};
       paint(dst,self.spec.shadow,a);
     }
     if let Some(m)=&glow{paint(dst,self.spec.glow,m.coverage(i64::from(x),i64::from(y),self.spec.glow_strength));}
     let i=y as usize*w+x as usize;
     if !outline.is_empty(){paint(dst,self.spec.outline,outline[i]);}
     paint(dst,self.spec.fill,fill[i]);
   }
   img
 }
}
#[cfg(test)]mod tests{
 use super::*;
 fn font()->(&'static [u8],String){let b=crate::fonts::BUNDLED_FONTS.iter().find(|(n,_)|n.contains("Futura")).unwrap().1;(b,crate::fonts::info(b).unwrap().id)}
 #[test]fn soft_mask_is_symmetric_bounded_and_preserves_zero_radius(){
   let mut mask=vec![0;41*41];mask[20*41+20]=255;
   let hard=SoftMask::new(&mask,41,41,0);assert_eq!(hard.coverage(20,20,100),255);assert_eq!(hard.coverage(21,20,100),0);
   let soft=SoftMask::new(&mask,41,41,3);
   assert!(soft.coverage(20,20,100)>soft.coverage(24,20,100));
   assert!(soft.coverage(23,20,100)>0);assert_eq!(soft.coverage(23,20,100),soft.coverage(17,20,100));assert_eq!(soft.coverage(23,20,100),soft.coverage(20,23,100));
   assert_eq!(soft.coverage(40,40,400),0);
   let empty=SoftMask::new(&vec![0;41*41],41,41,32);assert!(empty.values.is_empty());assert_eq!(empty.coverage(0,0,400),0);
   // A tiny canvas still uses transparent extension rather than edge replication.
   let tiny=SoftMask::new(&[255],1,1,1);assert!(tiny.coverage(0,0,100)<255);assert_eq!(tiny.coverage(-1,0,400),0);
 }
 #[test]fn glow_and_soft_shadow_follow_animated_coverage(){
   let (bytes,id)=font();let mut spec=Title{text:"GLOW".into(),font_id:id,font_px:48.0,reveal:Reveal{mode:RevealMode::Character,..Default::default()},..Default::default()};
   let bare=TitleRaster::new(&spec,480,240,bytes).unwrap().render_at(144000);
   spec.glow=[0,160,255,255];spec.glow_blur=5;spec.glow_strength=250;spec.shadow=[0,0,0,180];spec.shadow_blur=4;
   let r=TitleRaster::new(&spec,480,240,bytes).unwrap();let end=r.render_at(144000);
   assert!(end.pixels().zip(bare.pixels()).any(|(a,b)|b[3]==0&&a[3]>0&&a[2]>a[0]));
   assert!(end.pixels().any(|p|p.0==[255,255,255,255]));
   assert!(r.render_at(0).pixels().all(|p|p[3]==0));
   let mid=r.render_at(72000);assert_ne!(mid,end);assert_eq!(r.render_at(72000),mid);
   spec.glow_blur=33;assert!(TitleRaster::new(&spec,480,240,bytes).is_err());
 }
 #[test]fn title_alpha_and_deterministic_reveal(){
   let (font,id)=font();let spec=Title{text:"MOTION\nDESIGN".into(),font_id:id,font_px:42.0,outline_px:2,shadow:[0,0,0,160],reveal:Reveal{mode:RevealMode::Character,..Default::default()},..Default::default()};
   let r=TitleRaster::new(&spec,480,180,font).unwrap();let first=r.render_at(0);let mid=r.render_at(72000);let end=r.render_at(144000);
   assert!(first.pixels().all(|p|p[3]==0));assert_ne!(mid,first);assert_ne!(mid,end);assert_eq!(end,r.render_at(999999));assert_eq!(mid,r.render_at(72000));
   assert!(end.pixels().any(|p|p.0==[255,255,255,255]));assert_eq!(end.get_pixel(0,0).0,[0;4]);
   let mut bad=spec.clone();bad.font_id="0".repeat(64);assert!(TitleRaster::new(&bad,480,180,font).is_err());
 }
 #[test]fn reveal_settles_only_after_its_window(){
   let r=Reveal{mode:RevealMode::Word,delay_ticks:100,duration_ticks:200,easing:Easing::Steps{count:4,jump_start:true},..Default::default()};
   assert!(!r.settled_at(299));assert!(r.settled_at(300));assert_eq!(r.phase(101,3,4),None);assert_eq!(r.phase(300,3,4),Some(1.0));assert!(Reveal::default().settled_at(0));
 }
 #[test]fn reveal_order_is_a_permutation_and_center_is_first(){
   for n in 1..=32{for order in RevealOrder::ALL{let mut ranks=(0..n).map(|i|order.rank(i,n)).collect::<Vec<_>>();ranks.sort_unstable();assert_eq!(ranks,(0..n).collect::<Vec<_>>());}}
   assert_eq!((0..5).map(|i|RevealOrder::CenterOut.rank(i,5)).collect::<Vec<_>>(),vec![3,1,0,2,4]);
   assert_eq!((0..4).map(|i|RevealOrder::CenterOut.rank(i,4)).collect::<Vec<_>>(),vec![2,0,1,3]);
 }
 #[test]fn affine_reveal_is_seekable_and_settles_to_identical_pixels(){
   let (bytes,id)=font();let mut spec=Title{text:"MOTION DESIGN".into(),font_id:id,font_px:42.0,outline_px:2,shadow:[0,0,0,100],reveal:Reveal{mode:RevealMode::Word,..Default::default()},..Default::default()};
   let original=TitleRaster::new(&spec,640,240,bytes).unwrap();
   spec.reveal.order=RevealOrder::Reverse;spec.reveal.offset_x=-35.0;spec.reveal.start_scale=0.6;spec.reveal.start_rotation=-35.0;
   let transformed=TitleRaster::new(&spec,640,240,bytes).unwrap();
   let mid=transformed.render_at(72000);
   assert_ne!(mid,original.render_at(72000));assert!(mid.pixels().any(|p|p[3]>0));
   assert_eq!(transformed.render_at(144000),original.render_at(144000));
   assert_eq!(transformed.render_at(72000),mid);
   assert!(transformed.render_at(-1).pixels().all(|p|p[3]==0));
   spec.reveal.start_scale=f64::NAN;assert!(TitleRaster::new(&spec,640,240,bytes).is_err());
 }
 #[test]fn word_wrap_matches_explicit_lines_and_preserves_legacy_layout(){
   let (bytes,id)=font();let mut spec=Title{text:"MOTION DESIGN".into(),font_id:id,font_px:42.0,..Default::default()};
   let face=rustybuzz::Face::from_slice(bytes,0).unwrap();
   let f=fontdue::Font::from_bytes(bytes,fontdue::FontSettings::default()).unwrap();
   let individual=shaped_width(&face,&f,&spec,"MOTION").unwrap().max(shaped_width(&face,&f,&spec,"DESIGN").unwrap());
   let width=individual.ceil() as u32+2*spec.padding+2;
   assert!(TitleRaster::new(&spec,width,240,bytes).is_err());
   spec.wrap_words=true;
   assert_eq!(layout_lines(&spec,&face,&f,width as f64-2.0*f64::from(spec.padding)).unwrap(),vec!["MOTION","DESIGN"]);
   let wrapped=TitleRaster::new(&spec,width,240,bytes).unwrap().render_at(0);
   spec.wrap_words=false;spec.text="MOTION\nDESIGN".into();
   let explicit=TitleRaster::new(&spec,width,240,bytes).unwrap().render_at(0);
   assert_eq!(wrapped,explicit);
   spec.wrap_words=true;spec.text="MOTION".into();assert!(TitleRaster::new(&spec,64,240,bytes).is_err());
 }
 #[test]fn text_alignment_moves_actual_pixels(){
   let (font,id)=font();let mut spec=Title{text:"TITLE".into(),font_id:id,font_px:48.0,align:Align::Left,..Default::default()};
   let min_x=|im:&RgbaImage|im.enumerate_pixels().filter(|(_,_,p)|p[3]>0).map(|(x,_,_)|x).min().unwrap();
   let a=TitleRaster::new(&spec,640,160,font).unwrap().render_at(0);spec.align=Align::Right;let b=TitleRaster::new(&spec,640,160,font).unwrap().render_at(0);
   assert!(min_x(&b)>min_x(&a)+200);
 }
}
