//! Reference rasterizer with explicit font bytes and no OS font discovery.
use anyhow::{bail,Context,Result};
use image::{Rgba,RgbaImage};
use crate::Caption;
#[cfg(not(target_arch="wasm32"))]
use crate::fonts::Library;
struct Glyph{word:usize,x:i32,y:i32,w:usize,h:usize,alpha:Vec<u8>}
pub struct CaptionRaster{glyphs:Vec<Glyph>,pub width:u32,pub height:u32,px:f32}
fn over(dst:&mut Rgba<u8>,rgb:[u8;3],a:u8){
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
        let px=(canvas_h as f32/16.0).max(10.0);let scale=px/face.units_per_em() as f32;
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
        let width=(width+px*0.8).ceil() as u32;let height=(y+px*1.95).ceil() as u32;
        if width>canvas_w||height>canvas_h*3/4{bail!("Caption block too large; split into shorter phrases")}
        Ok(Self{glyphs,width,height,px})
    }
    pub fn render(&self,highlight:Option<usize>)->RgbaImage{
        let mut img=RgbaImage::new(self.width,self.height);
        let radius=(self.px/18.0).round().max(1.0) as i32;
        for (outline,r) in [(true,radius),(false,0)]{
            for g in &self.glyphs{
                let color=if outline{[0,0,0]}else if Some(g.word)==highlight{[255,224,0]}else{[255,255,255]};
                for dy in -r..=r{for dx in -r..=r{
                    if dx*dx+dy*dy>r*r{continue}
                    for row in 0..g.h{for col in 0..g.w{
                        let a=g.alpha[row*g.w+col];let xx=g.x+col as i32+dx;let yy=g.y+row as i32+dy;
                        if a!=0&&xx>=0&&yy>=0&&xx<self.width as i32&&yy<self.height as i32{over(img.get_pixel_mut(xx as u32,yy as u32),color,a);}
                    }}
                }}
            }
        }
        img
    }
}
