//! Reference rasterizer with explicit font bytes and no OS font discovery.
use anyhow::{bail,Context,Result};
use image::{Rgba,RgbaImage};
use crate::{Caption,CaptionStyle,Word};
#[cfg(not(target_arch="wasm32"))]
use crate::fonts::Library;
struct Glyph{word:usize,x:i32,y:i32,w:usize,h:usize,alpha:Vec<u8>}
pub struct CaptionRaster{glyphs:Vec<Glyph>,pub width:u32,pub height:u32,px:f32,style:CaptionStyle,words:Vec<Word>,centers:Vec<(f64,f64)>}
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
        let px=(canvas_h as f32*cap.style.size_ratio as f32).max(10.0).min(512.0);let scale=px/face.units_per_em() as f32;
        let mut glyphs=vec![];let mut x=0.0_f32;let mut y=0.0_f32;let mut width=0.0_f32;
        let max_width=canvas_w as f32*0.86;
        for (word,w) in cap.words.iter().enumerate(){
            let mut buf=rustybuzz::UnicodeBuffer::new();buf.push_str(&w.text);buf.guess_segment_properties();
            let shaped=rustybuzz::shape(&face,&[],buf);
            let advance=shaped.glyph_positions().iter().map(|p|p.x_advance as f32*scale).sum::<f32>().abs();
            if advance>max_width{bail!("Caption word too wide")}
            if x>0.0&&x+advance>max_width{x=0.0;y+=px*1.35;}
            for (g,p) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()){
                if g.glyph_id==0{bail!("Missing glyph in caption word {}",w.text)}
                let (m,alpha)=font.rasterize_indexed(u16::try_from(g.glyph_id)?,px);
                glyphs.push(Glyph{word,x:(px*0.4+x+p.x_offset as f32*scale).round() as i32+m.xmin,y:(px*1.1+y-p.y_offset as f32*scale).round() as i32-m.ymin-m.height as i32,w:m.width,h:m.height,alpha});
                x+=p.x_advance as f32*scale;
            }
            width=width.max(x);x+=px*0.3;
        }
        // Compute actual word bounds for a stable, centered pop transform.
        let mut bounds=vec![(i32::MAX,i32::MAX,i32::MIN,i32::MIN);cap.words.len()];
        for g in &glyphs{if g.w>0&&g.h>0{let b=&mut bounds[g.word];b.0=b.0.min(g.x);b.1=b.1.min(g.y);b.2=b.2.max(g.x+g.w as i32);b.3=b.3.max(g.y+g.h as i32);}}
        let centers:Vec<_>=bounds.iter().map(|b|if b.0==i32::MAX{(0.0,0.0)}else{((f64::from(b.0)+f64::from(b.2))/2.0,(f64::from(b.1)+f64::from(b.3))/2.0)}).collect();
        let extra=cap.style.word_pop>0.0||cap.style.shadow_opacity>0||cap.style.outline_em>1.0/18.0;
        let pad=if extra{
            let max_word=bounds.iter().filter(|b|b.0!=i32::MAX).map(|b|(b.2-b.0).max(b.3-b.1)).max().unwrap_or(0) as f64;
            (max_word*cap.style.word_pop/2.0+f64::from(px)*(cap.style.outline_em+cap.style.shadow_x_em.abs().max(cap.style.shadow_y_em.abs()))+2.0).ceil() as i32
        }else{0};
        for g in &mut glyphs{g.x+=pad;g.y+=pad;}
        let centers=centers.into_iter().map(|(x,y)|(x+f64::from(pad),y+f64::from(pad))).collect();
        let width=(width+px*0.8).ceil() as u32+2*pad as u32;let height=(y+px*1.95).ceil() as u32+2*pad as u32;
        if width>canvas_w||height>canvas_h*3/4{bail!("Caption block too large; split into shorter phrases")}
        Ok(Self{glyphs,width,height,px,style:cap.style.clone(),words:cap.words.clone(),centers})
    }
    pub fn render_at(&self,tick:i64)->RgbaImage{
        let active=self.words.iter().position(|w|w.start<=tick&&tick<w.end);
        let scale=active.map(|i|self.style.scale_at(&self.words[i],tick)).unwrap_or(1.0);
        self.render_scaled(active,scale)
    }
    pub fn render(&self,highlight:Option<usize>)->RgbaImage{self.render_scaled(highlight,1.0)}
    fn render_scaled(&self,highlight:Option<usize>,scale:f64)->RgbaImage{
        let mut img=RgbaImage::new(self.width,self.height);
        let radius=if self.style.outline_em==0.0{0}else{(f64::from(self.px)*self.style.outline_em).round().clamp(1.0,12.0) as i32};
        let shadow_x=(f64::from(self.px)*self.style.shadow_x_em).round() as i32;
        let shadow_y=(f64::from(self.px)*self.style.shadow_y_em).round() as i32;
        for pass in 0..3{
            if pass==0&&self.style.shadow_opacity==0{continue}
            if pass==1&&radius==0{continue}
            let (r,ox,oy,opacity)=match pass{0=>(0,shadow_x,shadow_y,self.style.shadow_opacity),1=>(radius,0,0,255),_=>(0,0,0,255)};
            for g in &self.glyphs{
                if g.w==0||g.h==0{continue}
                let color=match pass{0=>self.style.shadow,1=>self.style.outline,_=>if Some(g.word)==highlight{self.style.highlight}else{self.style.fill}};
                let s=if Some(g.word)==highlight{scale}else{1.0};
                let (cx,cy)=self.centers[g.word];
                let x=(cx+(f64::from(g.x)-cx)*s).round() as i32;
                let y=(cy+(f64::from(g.y)-cy)*s).round() as i32;
                let w=(g.w as f64*s).round().max(1.0) as usize;
                let h=(g.h as f64*s).round().max(1.0) as usize;
                for dy in -r..=r{for dx in -r..=r{
                    if dx*dx+dy*dy>r*r{continue}
                    for row in 0..h{for col in 0..w{
                        let a=(u32::from(g.alpha[(row*g.h/h)*g.w+col*g.w/w])*u32::from(opacity)+127)/255;
                        let xx=x+col as i32+dx+ox;let yy=y+row as i32+dy+oy;
                        if a!=0&&xx>=0&&yy>=0&&xx<self.width as i32&&yy<self.height as i32{over(img.get_pixel_mut(xx as u32,yy as u32),color,a as u8);}
                    }}
                }}
            }
        }
        img
    }
}
