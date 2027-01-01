//! Reference rasterizer with explicit font bytes and no OS font discovery.
use anyhow::{bail,ensure,Context,Result};
use image::{Rgba,RgbaImage};
use crate::{Caption,CaptionStyle,Word};
#[cfg(not(target_arch="wasm32"))]
use crate::fonts::Library;
struct Glyph{word:usize,x:i32,y:i32,w:usize,h:usize,alpha:Vec<u8>,stroke:Vec<u8>}
pub struct CaptionRaster{glyphs:Vec<Glyph>,pub width:u32,pub height:u32,px:f32,style:CaptionStyle,words:Vec<Word>,centers:Vec<(f64,f64)>,bounds:Vec<(i32,i32,i32,i32)>}
/// Exact circular maximum filter on coverage, with a sliding row maximum
/// rather than stamping a disk around every nonzero pixel.
pub(crate) fn dilate_disk(alpha:&[u8],w:usize,h:usize,r:usize)->Vec<u8>{
    if r==0||w==0||h==0{return vec![]}
    let ow=w+2*r;let oh=h+2*r;let mut dst=vec![0u8;ow*oh];
    let mut queue=std::collections::VecDeque::<usize>::with_capacity(w);
    for dy in 0..=r{
        let dx=((r*r-dy*dy) as f64).sqrt().floor() as isize;
        for y in 0..h{
            let row=&alpha[y*w..(y+1)*w];queue.clear();let mut next=0usize;
            for ox in 0..ow{
                let center=ox as isize-r as isize;
                let right=center+dx;let left=center-dx;
                while next<w&&next as isize<=right{
                    while queue.back().is_some_and(|&i|row[i]<=row[next]){queue.pop_back();}
                    queue.push_back(next);next+=1;
                }
                while queue.front().is_some_and(|&i|(i as isize)<left){queue.pop_front();}
                if let Some(&i)=queue.front(){
                    let value=row[i];let lo=(y+r-dy)*ow+ox;let hi=(y+r+dy)*ow+ox;
                    dst[lo]=dst[lo].max(value);dst[hi]=dst[hi].max(value);
                }
            }
        }
    }
    dst
}
fn blur_sigma(px:f32,em:f64)->u32{(f64::from(px)*em).round().clamp(0.0,32.0) as u32}
fn stroke_radius(px:f32,em:f64)->usize{if em==0.0{0}else{(f64::from(px)*em).round().clamp(1.0,96.0) as usize}}
fn width_for_line(x:f32,word_spacing:f32)->f32{(x-word_spacing).max(0.0)}
pub(crate) fn over(dst:&mut Rgba<u8>,rgb:[u8;3],a:u8){
    let a=a as f32/255.0;let b=dst[3] as f32/255.0;let out=a+b*(1.0-a);
    if out==0.0{return}
    for i in 0..3{dst[i]=((rgb[i] as f32*a+dst[i] as f32*b*(1.0-a))/out).round() as u8;}
    dst[3]=(out*255.0).round() as u8;
}
impl CaptionRaster {
    #[cfg(not(target_arch="wasm32"))]
    pub fn new(cap:&Caption,lib:&Library,canvas_w:u32,canvas_h:u32)->Result<Self>{
        let id=match &cap.font_id{Some(id)=>id.clone(),None=>lib.default_id()?};
        let bytes=lib.load(&id)?;
        Self::from_bytes(cap,&bytes,canvas_w,canvas_h)
    }
    pub fn from_bytes(cap:&Caption,bytes:&[u8],canvas_w:u32,canvas_h:u32)->Result<Self>{
        let meta=crate::fonts::info(bytes)?;
        if cap.font_id.as_ref().is_some_and(|id|id!=&meta.id){bail!("Font hash mismatch")}
        let face=rustybuzz::Face::from_slice(bytes,0).context("Invalid shaping face")?;
        let font=fontdue::Font::from_bytes(bytes,fontdue::FontSettings::default()).map_err(|e|anyhow::anyhow!("Font rasterizer: {e}"))?;
        if !cap.style.valid(){bail!("Invalid caption style")}
        ensure!(canvas_w>0&&canvas_h>0&&canvas_w<=16384&&canvas_h<=16384,"Invalid caption canvas");
        ensure!(!cap.words.is_empty()&&cap.words.len()<=1000&&cap.words.iter().map(|w|w.text.len()).sum::<usize>()<=8192,"Caption exceeds layout limits");
        let requested=(canvas_h as f32*cap.style.size_ratio as f32).clamp(10.0,512.0);
        // Fit only on explicit opt-in. Retry at smaller sizes, retaining useful errors
        // (missing glyphs, invalid fonts, etc.) instead of swallowing them.
        let mut px=requested;
        loop{
            if let Some(r)=Self::layout(cap,&face,&font,canvas_w,canvas_h,px)?{return Ok(r)}
            if !cap.style.auto_fit||px<=10.0{bail!("Caption block too large; split into shorter phrases or reduce font size")}
            px=(px*0.85).floor().max(10.0);
        }
    }
    fn layout(cap:&Caption,face:&rustybuzz::Face<'_>,font:&fontdue::Font,canvas_w:u32,canvas_h:u32,px:f32)->Result<Option<Self>>{
        let scale=px/face.units_per_em() as f32;let radius=stroke_radius(px,cap.style.outline_em);
        let mut glyphs=vec![];let mut x=0.0_f32;let mut y=0.0_f32;let mut width=0.0_f32;let mut lines=vec![];let mut line_start=0usize;let mut glyph_bytes=0usize;
        let max_width=canvas_w as f32*0.86;
        let tracking=px*cap.style.tracking_em as f32;let word_spacing=px*cap.style.word_spacing_em as f32;
        for (word,w) in cap.words.iter().enumerate(){
            let mut buf=rustybuzz::UnicodeBuffer::new();buf.push_str(&w.text);buf.guess_segment_properties();
            let shaped=rustybuzz::shape(&face,&[],buf);
            let clusters=shaped.glyph_infos().windows(2).filter(|g|g[0].cluster!=g[1].cluster).count();
            let advance=(shaped.glyph_positions().iter().map(|p|p.x_advance as f32*scale).sum::<f32>()+tracking*clusters as f32).abs();
            if advance>max_width{return Ok(None)}
            if x>0.0&&x+advance>max_width{lines.push((line_start,glyphs.len(),width_for_line(x,word_spacing)));line_start=glyphs.len();x=0.0;y+=px*1.35;if cap.style.max_lines>0&&lines.len()>=cap.style.max_lines as usize{return Ok(None)}}
            let mut prev_cluster=None;
            for (g,p) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()){
                if prev_cluster.is_some_and(|c|c!=g.cluster){x+=tracking;}
                prev_cluster=Some(g.cluster);
                if g.glyph_id==0{bail!("Missing glyph in caption word {}",w.text)}
                let (m,alpha)=font.rasterize_indexed(u16::try_from(g.glyph_id)?,px);
                let stroke_bytes=if radius>0&&m.width>0&&m.height>0{(m.width+2*radius)*(m.height+2*radius)}else{0};
                glyph_bytes=glyph_bytes.checked_add(alpha.len()+stroke_bytes).context("Caption bitmap memory overflow")?;if glyph_bytes>32*1024*1024{return Ok(None)}
                let stroke=dilate_disk(&alpha,m.width,m.height,radius);
                glyphs.push(Glyph{word,x:(px*0.4+x+p.x_offset as f32*scale).round() as i32+m.xmin,y:(px*1.1+y-p.y_offset as f32*scale).round() as i32-m.ymin-m.height as i32,w:m.width,h:m.height,alpha,stroke});
                x+=p.x_advance as f32*scale;
            }
            width=width.max(x);x+=word_spacing;
        }
        lines.push((line_start,glyphs.len(),width_for_line(x,word_spacing)));
        if cap.style.center_lines{for (start,end,line_width) in lines{let shift=((width-line_width)*0.5).round() as i32;for g in &mut glyphs[start..end]{g.x+=shift;}}}
        // Compute actual word bounds for a stable, centered pop transform.
        let mut bounds=vec![(i32::MAX,i32::MAX,i32::MIN,i32::MIN);cap.words.len()];
        for g in &glyphs{if g.w>0&&g.h>0{let b=&mut bounds[g.word];b.0=b.0.min(g.x);b.1=b.1.min(g.y);b.2=b.2.max(g.x+g.w as i32);b.3=b.3.max(g.y+g.h as i32);}}
        let centers:Vec<_>=bounds.iter().map(|b|if b.0==i32::MAX{(0.0,0.0)}else{((f64::from(b.0)+f64::from(b.2))/2.0,(f64::from(b.1)+f64::from(b.3))/2.0)}).collect();
        let extra=cap.style.word_pop>0.0||cap.style.shadow_opacity>0||cap.style.outline_em>1.0/18.0||cap.style.active_background[3]>0||cap.style.transition_slide_em!=0.0||cap.style.glow[3]>0||cap.style.core_glow[3]>0||cap.style.spill_strength>0;
        let pad=if extra{
            let max_word=bounds.iter().filter(|b|b.0!=i32::MAX).map(|b|(b.2-b.0).max(b.3-b.1)).max().unwrap_or(0) as f64;
            let bg=if cap.style.active_background[3]>0{cap.style.background_pad_em*(1.0+cap.style.word_pop)}else{0.0};
            let soft=if cap.style.shadow_opacity>0{crate::title::blur_support(blur_sigma(px,cap.style.shadow_blur_em))}else{0}.max(if cap.style.glow[3]>0&&cap.style.glow_strength>0{crate::title::blur_support(blur_sigma(px,cap.style.glow_blur_em))}else{0}).max(if cap.style.core_glow[3]>0&&cap.style.core_glow_strength>0{crate::title::blur_support(blur_sigma(px,cap.style.core_glow_blur_em))}else{0}).max(if cap.style.spill_strength>0&&cap.style.glow[3]>0{crate::title::blur_support(blur_sigma(px,cap.style.spill_blur_em))}else{0});
            (soft as f64+max_word*cap.style.word_pop/2.0+f64::from(px)*(cap.style.outline_em*(1.0+cap.style.word_pop)+cap.style.shadow_x_em.abs().max(cap.style.shadow_y_em.abs())+bg+cap.style.transition_slide_em.abs())+2.0).ceil() as i32
        }else{0};
        for g in &mut glyphs{g.x+=pad;g.y+=pad;}
        let centers=centers.into_iter().map(|(x,y)|(x+f64::from(pad),y+f64::from(pad))).collect();
        let width=(width+px*0.8).ceil() as u32+2*pad as u32;let height=(y+px*1.95).ceil() as u32+2*pad as u32;
        if width>canvas_w||height>canvas_h*3/4{return Ok(None)}
        for b in &mut bounds{if b.0!=i32::MAX{b.0+=pad;b.1+=pad;b.2+=pad;b.3+=pad;}}
        Ok(Some(Self{glyphs,width,height,px,style:cap.style.clone(),words:cap.words.clone(),centers,bounds}))
    }
    pub fn render_at(&self,tick:i64)->RgbaImage{
        let active=self.words.iter().position(|w|w.start<=tick&&tick<w.end);
        let scale=active.map(|i|self.style.scale_at(&self.words[i],tick)).unwrap_or(1.0);
        let img=self.render_scaled(active,scale,self.style.glow_modulation(tick));
        self.transition(img,tick)
    }
    fn transition(&self,mut img:RgbaImage,tick:i64)->RgbaImage{
        let (opacity,slide)=self.style.group_transition(self.words[0].start,self.words.last().unwrap().end,tick);
        if opacity==0.0{return RgbaImage::new(self.width,self.height)}
        if opacity<1.0{for p in img.pixels_mut(){p[3]=(f64::from(p[3])*opacity).round() as u8;}}
        let dy=(slide*f64::from(self.px)).round() as i32;
        if dy==0{return img}
        let mut moved=RgbaImage::new(self.width,self.height);
        let stride=self.width as usize*4;
        let src=img.as_raw();let dst=moved.as_mut();
        for y in 0..self.height as i32{let from=y-dy;if from>=0&&from<self.height as i32{dst[y as usize*stride..(y as usize+1)*stride].copy_from_slice(&src[from as usize*stride..(from as usize+1)*stride]);}}
        moved
    }
    /// Optional separate emission layer. Its RGB represents emitted light, not
    /// foreground paint, and its alpha is energy coverage for LinearAdd.
    pub fn light_spill_at(&self,tick:i64)->Option<RgbaImage>{
        if self.style.spill_strength==0||self.style.glow[3]==0||tick<self.words[0].start||tick>=self.words.last().unwrap().end{return None}
        let active=self.words.iter().position(|w|w.start<=tick&&tick<w.end);
        let scale=active.map(|i|self.style.scale_at(&self.words[i],tick)).unwrap_or(1.0);
        let (coverage,active_coverage)=self.glyph_coverage(active,scale,self.style.active_glow_boost>0);
        let width=self.width as usize;let height=self.height as usize;
        let sigma=blur_sigma(self.px,self.style.spill_blur_em);
        let mask=crate::title::SoftMask::new(&coverage,width,height,sigma);
        let boost=active_coverage.as_ref().map(|a|crate::title::SoftMask::new(a,width,height,sigma));
        let gain=(f64::from(self.style.spill_strength)*self.style.glow_modulation(tick)).round() as u32;
        let extra=(gain*self.style.active_glow_boost+50)/100;
        let c=self.style.glow;
        let img=RgbaImage::from_fn(self.width,self.height,|x,y|{
            let base=u16::from(mask.coverage(i64::from(x),i64::from(y),gain));
            let more=boost.as_ref().map_or(0,|m|u16::from(m.coverage(i64::from(x),i64::from(y),extra)));
            let alpha=((base+more).min(255)*u16::from(c[3])+127)/255;
            Rgba([c[0],c[1],c[2],alpha as u8])
        });
        Some(self.transition(img,tick))
    }
    fn glyph_coverage(&self,highlight:Option<usize>,scale:f64,boost:bool)->(Vec<u8>,Option<Vec<u8>>){
        let width=self.width as usize;let height=self.height as usize;
        let mut coverage=vec![0u8;width*height];
        let mut active_coverage=if boost&&highlight.is_some(){Some(vec![0u8;width*height])}else{None};
        for g in &self.glyphs{
            if g.w==0||g.h==0{continue}
            let s=if Some(g.word)==highlight{scale}else{1.0};let (cx,cy)=self.centers[g.word];
            let x=(cx+(f64::from(g.x)-cx)*s).round() as i32;let y=(cy+(f64::from(g.y)-cy)*s).round() as i32;
            let w=(g.w as f64*s).round().max(1.0) as usize;let h=(g.h as f64*s).round().max(1.0) as usize;
            for row in 0..h{for col in 0..w{let xx=x+col as i32;let yy=y+row as i32;
                if xx>=0&&yy>=0&&(xx as usize)<width&&(yy as usize)<height{
                    let a=g.alpha[(row*g.h/h)*g.w+col*g.w/w];let at=yy as usize*width+xx as usize;coverage[at]=coverage[at].max(a);
                    if Some(g.word)==highlight{if let Some(mask)=&mut active_coverage{mask[at]=mask[at].max(a);}}
                }
            }}
        }
        (coverage,active_coverage)
    }
    pub fn render(&self,highlight:Option<usize>)->RgbaImage{self.render_scaled(highlight,1.0,1.0)}
    fn render_scaled(&self,highlight:Option<usize>,scale:f64,modulation:f64)->RgbaImage{
        let mut img=RgbaImage::new(self.width,self.height);
        if let Some(i)=highlight{if self.style.active_background[3]>0&&i<self.bounds.len(){
            let (l,t,r,b)=self.bounds[i];
            if l!=i32::MAX{
                let (cx,cy)=self.centers[i];let pad=f64::from(self.px)*self.style.background_pad_em*scale;
                let hx=f64::from(r-l)*scale*0.5+pad;let hy=f64::from(b-t)*scale*0.5+pad;
                let radius=(f64::from(self.px)*self.style.background_radius_em*scale).min(hx.min(hy));
                let x0=(cx-hx-1.0).floor().clamp(0.0,self.width as f64) as u32;let x1=(cx+hx+1.0).ceil().clamp(0.0,self.width as f64) as u32;
                let y0=(cy-hy-1.0).floor().clamp(0.0,self.height as f64) as u32;let y1=(cy+hy+1.0).ceil().clamp(0.0,self.height as f64) as u32;
                let c=self.style.active_background;
                for y in y0..y1{for x in x0..x1{
                    let dx=(f64::from(x)+0.5-cx).abs()-hx+radius;let dy=(f64::from(y)+0.5-cy).abs()-hy+radius;
                    let d=dx.max(0.0).hypot(dy.max(0.0))+dx.max(dy).min(0.0)-radius;
                    let a=((0.5-d).clamp(0.0,1.0)*f64::from(c[3])).round() as u8;
                    if a>0{over(img.get_pixel_mut(x,y),[c[0],c[1],c[2]],a);}
                }}
            }
        }}
        let radius=stroke_radius(self.px,self.style.outline_em);
        let shadow_x=(f64::from(self.px)*self.style.shadow_x_em).round() as i32;
        let shadow_y=(f64::from(self.px)*self.style.shadow_y_em).round() as i32;
        let shadow_sigma=blur_sigma(self.px,self.style.shadow_blur_em);
        let glow_on=self.style.glow[3]>0&&self.style.glow_strength>0;
        let core_on=self.style.core_glow[3]>0&&self.style.core_glow_strength>0;
        let soft_effects=glow_on||core_on||(self.style.shadow_opacity>0&&shadow_sigma>0);
        if soft_effects{
            let width=self.width as usize;let height=self.height as usize;
            let (coverage,active_coverage)=self.glyph_coverage(highlight,scale,(glow_on||core_on)&&self.style.active_glow_boost>0);
            let shadow=(self.style.shadow_opacity>0).then(||crate::title::SoftMask::new(&coverage,width,height,shadow_sigma));
            let outer_sigma=blur_sigma(self.px,self.style.glow_blur_em);
            let core_sigma=blur_sigma(self.px,self.style.core_glow_blur_em);
            let glow=glow_on.then(||crate::title::SoftMask::new(&coverage,width,height,outer_sigma));
            let core=core_on.then(||crate::title::SoftMask::new(&coverage,width,height,core_sigma));
            let active_outer=if glow_on{active_coverage.as_ref().map(|a|crate::title::SoftMask::new(a,width,height,outer_sigma))}else{None};
            let active_core=if core_on{active_coverage.as_ref().map(|a|crate::title::SoftMask::new(a,width,height,core_sigma))}else{None};
            let paint_glow=|pixel:&mut Rgba<u8>,x:u32,y:u32,mask:&crate::title::SoftMask,active:Option<&crate::title::SoftMask>,c:[u8;4],strength:u32|{
                let strength=(f64::from(strength)*modulation).round() as u32;
                let extra=(strength*self.style.active_glow_boost+50)/100;
                let base=u16::from(mask.coverage(i64::from(x),i64::from(y),strength));
                let boost=active.map_or(0,|a|u16::from(a.coverage(i64::from(x),i64::from(y),extra)));
                let a=((base+boost).min(255)*u16::from(c[3])+127)/255;
                if a>0{over(pixel,[c[0],c[1],c[2]],a as u8);}
            };
            for (x,y,pixel) in img.enumerate_pixels_mut(){
                if let Some(mask)=&shadow{let a=(u16::from(mask.coverage(i64::from(x)-i64::from(shadow_x),i64::from(y)-i64::from(shadow_y),100))*u16::from(self.style.shadow_opacity)+127)/255;
                    if a>0{over(pixel,self.style.shadow,a as u8);}}
                if let Some(mask)=&glow{paint_glow(pixel,x,y,mask,active_outer.as_ref(),self.style.glow,self.style.glow_strength);}
                if let Some(mask)=&core{paint_glow(pixel,x,y,mask,active_core.as_ref(),self.style.core_glow,self.style.core_glow_strength);}
            }
        }
        for pass in 0..3{
            if pass==0&&(self.style.shadow_opacity==0||soft_effects){continue}
            if pass==1&&radius==0{continue}
            let (ox,oy,opacity)=match pass{0=>(shadow_x,shadow_y,self.style.shadow_opacity),_=>(0,0,255)};
            let mut stroke_mask=if pass==1{vec![0u8;self.width as usize*self.height as usize]}else{vec![]};
            for g in &self.glyphs{
                if g.w==0||g.h==0{continue}
                let color=match pass{0=>self.style.shadow,1=>self.style.outline,_=>self.style.word_color(&self.words[g.word].text,Some(g.word)==highlight)};
                let s=if Some(g.word)==highlight{scale}else{1.0};
                let (cx,cy)=self.centers[g.word];
                let (alpha,sw,sh,gx,gy)=if pass==1{(&g.stroke,g.w+2*radius,g.h+2*radius,g.x-radius as i32,g.y-radius as i32)}else{(&g.alpha,g.w,g.h,g.x,g.y)};
                let x=(cx+(f64::from(gx)-cx)*s).round() as i32;
                let y=(cy+(f64::from(gy)-cy)*s).round() as i32;
                let w=(sw as f64*s).round().max(1.0) as usize;
                let h=(sh as f64*s).round().max(1.0) as usize;
                for row in 0..h{for col in 0..w{
                    let a=(u32::from(alpha[(row*sh/h)*sw+col*sw/w])*u32::from(opacity)+127)/255;
                    let xx=x+col as i32+ox;let yy=y+row as i32+oy;
                    if a!=0&&xx>=0&&yy>=0&&xx<self.width as i32&&yy<self.height as i32{
                        if pass==1{let d=&mut stroke_mask[yy as usize*self.width as usize+xx as usize];*d=(*d).max(a as u8);}
                        else{over(img.get_pixel_mut(xx as u32,yy as u32),color,a as u8);}
                    }
                }}
            }
            if pass==1{for (p,a) in img.pixels_mut().zip(stroke_mask){if a>0{over(p,self.style.outline,a);}}}
        }
        img
    }
}

#[cfg(test)]mod stroke_tests{
 use super::*;
 #[test]fn disk_filter_matches_naive_coverage(){
   let a=[0,13,255,80,22,0,17,89,190,0,41,13];let (w,h)=(4,3);
   for r in 1..=5{let ow=w+2*r;let oh=h+2*r;let mut expected=vec![0;ow*oh];
    for y in 0..h{for x in 0..w{for dy in -(r as i32)..=r as i32{for dx in -(r as i32)..=r as i32{
      if dx*dx+dy*dy<=(r*r) as i32{let i=((y+r) as i32+dy) as usize*ow+((x+r) as i32+dx) as usize;expected[i]=expected[i].max(a[y*w+x]);}
    }}}}assert_eq!(dilate_disk(&a,w,h,r),expected);
   }
 }
}
