//! Identical integer RGBA8 source-over semantics on CPU and Vulkan.
use anyhow::{bail,Result};
use image::{Rgba,RgbaImage};
#[cfg(not(target_arch="wasm32"))]
use rayon::prelude::*;
use serde::Serialize;
#[derive(Debug,Clone,Copy,PartialEq,Eq,Default)]
#[cfg_attr(not(target_arch="wasm32"),derive(clap::ValueEnum))]
pub enum Acceleration{#[default]Auto,Gpu,Cpu}
#[derive(Debug,Clone,Serialize)]
pub struct Backend{pub name:String,pub adapter:Option<String>,pub fallback_reason:Option<String>}
pub struct Layer<'a>{pub image:&'a RgbaImage,pub x:i32,pub y:i32,pub width:u32,pub height:u32,pub opacity:u8,pub cos_q:i32,pub sin_q:i32,pub color:crate::color::Matrix,pub blend:crate::color::BlendMode,pub raster:crate::raster::Raster}
pub use editor_core::rotation::{ROT_Q,rotation_coefficients};
pub(crate) fn validate(w:u32,h:u32,layers:&[Layer<'_>])->Result<()>{
    if w==0||h==0||w>16384||h>16384{bail!("Invalid canvas")}
    for l in layers{if l.width==0||l.height==0||l.width>16384||l.height>16384||l.image.width()==0||l.image.height()==0||l.image.width()>16384||l.image.height()>16384||l.x.abs_diff(0)>1_000_000||l.y.abs_diff(0)>1_000_000||l.cos_q.unsigned_abs()>ROT_Q as u32||l.sin_q.unsigned_abs()>ROT_Q as u32||(l.cos_q==0&&l.sin_q==0)||!l.color.valid()||!l.raster.valid(){bail!("Invalid layer geometry")}}
    Ok(())
}
pub fn cpu(w:u32,h:u32,layers:&[Layer<'_>])->Result<RgbaImage>{
    cpu_with_alpha(w,h,layers,false)
}
pub fn cpu_with_alpha(w:u32,h:u32,layers:&[Layer<'_>],transparent:bool)->Result<RgbaImage>{
    validate(w,h,layers)?;
    let mut img=RgbaImage::from_pixel(w,h,Rgba([0,0,0,if transparent{0}else{255}]));
    for l in layers { draw_validated(&mut img,l,!transparent && direct(l)); }
    Ok(img)
}

#[cfg(all(feature="native-media",not(target_arch="wasm32")))]
pub(crate) fn draw_cpu(img:&mut RgbaImage,l:&Layer<'_>,transparent:bool)->Result<()> {
    validate(img.width(),img.height(),std::slice::from_ref(l))?;
    draw_validated(img,l,!transparent && direct(l));
    Ok(())
}

#[cfg(all(feature="native-media",not(target_arch="wasm32")))]
pub(crate) fn can_adopt(size:(u32,u32),l:&Layer<'_>)->Result<bool> {
    if l.x!=0 || l.y!=0 || l.opacity!=255 || size!=l.image.dimensions() || !direct(l) {
        return Ok(false);
    }
    validate(size.0,size.1,std::slice::from_ref(l))?;
    Ok(l.image.as_raw().chunks_exact(4).all(|p|p[3]==255))
}

// A 1:1 aligned layer needs no sampling, grading or geometric mask.
// Restrict to an opaque destination so transparent exports retain straight alpha.
fn direct(l: &Layer<'_>) -> bool {
    l.image.dimensions() == (l.width, l.height)
        && l.cos_q == ROT_Q
        && l.sin_q == 0
        && l.raster.offset_x_q8 == 0
        && l.raster.offset_y_q8 == 0
        && l.raster.mask == crate::raster::FULL_MASK
        && l.raster.sampling_code <= 1
        && l.color == crate::color::Matrix::default()
        && l.blend == crate::color::BlendMode::Normal
}

fn direct_row(src: &[u8], dst: &mut [u8], opacity: u8) {
    if opacity == 255 && src.chunks_exact(4).all(|p| p[3] == 255) {
        dst.copy_from_slice(src);
        return;
    }
    for (s, d) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)) {
        let a = (u32::from(s[3]) * u32::from(opacity) + 127) / 255;
        if a == 0 {
            continue;
        }
        if a == 255 {
            d.copy_from_slice(s);
            continue;
        }
        for k in 0..3 {
            d[k] = ((u32::from(s[k]) * a + u32::from(d[k]) * (255 - a) + 127) / 255) as u8;
        }
    }
}

fn draw_validated(img:&mut RgbaImage,l:&Layer<'_>,aligned:bool) {
        let w=img.width();
        if l.opacity==0 {return}
        let process=|(y,row):(usize,&mut [u8])|{
            let dy=y as i32-l.y;
            let rotated=l.cos_q!=ROT_Q||l.sin_q!=0||l.raster.offset_x_q8!=0||l.raster.offset_y_q8!=0;
            let (left,right)=if rotated{
                let radius=(l.width+l.height) as i32;
                let cy=2*dy+1-l.height as i32;
                if cy.abs()>radius+2{return}
                (l.x-radius,l.x+l.width as i32+radius)
            }else{
                if dy<0||dy>=l.height as i32{return}
                (l.x,l.x+l.width as i32)
            };
            let left=left.clamp(0,w as i32) as u32;
            let right=right.clamp(0,w as i32) as u32;
            if left >= right {return}
            if aligned {
                let offset=(dy as usize*l.width as usize+(left as i32-l.x) as usize)*4;
                let dst=&mut row[left as usize*4..right as usize*4];
                direct_row(&l.image.as_raw()[offset..offset+dst.len()],dst,l.opacity);
                return
            }
            for x in left..right{
                let dx=x as i32-l.x;
                let (u,v)=if rotated{
                    // Inverse rotation around the rectangle center. Integer math matches WGSL.
                    let cx=2*dx+1-l.width as i32;
                    let cy=2*dy+1-l.height as i32;
                    if cx.abs()>(l.width+l.height) as i32+2{continue}
                    let fx=l.raster.offset_x_q8;let fy=l.raster.offset_y_q8;
                    let u=cx*l.cos_q+cy*l.sin_q+l.width as i32*ROT_Q-(fx*l.cos_q+fy*l.sin_q)/128;
                    let v=-cx*l.sin_q+cy*l.cos_q+l.height as i32*ROT_Q-(-fx*l.sin_q+fy*l.cos_q)/128;
                    if u<0||v<0||u>=2*l.width as i32*ROT_Q||v>=2*l.height as i32*ROT_Q{continue}
                    (u as u32,v as u32)
                }else{(dx as u32*32768+16384,dy as u32*32768+16384)};
                let coverage=l.raster.coverage(u,v,l.width,l.height);
                if coverage==0{continue}
                let p=crate::raster::sample(l.image,u,v,l.width,l.height,l.raster.sampling_code);let a=(((u32::from(p[3])*u32::from(l.opacity)+127)/255)*coverage+127)/255;let d=&mut row[x as usize*4..x as usize*4+4];let rgb=l.color.apply([p[0],p[1],p[2]]);
                if a==0{continue}
                let da=u32::from(d[3]);
                if da==255{for k in 0..3{d[k]=l.blend.composite(u32::from(rgb[k]),u32::from(d[k]),a) as u8;}}
                else{
                    let den=a*255+da*(255-a);
                    for k in 0..3{
                        let src=u32::from(rgb[k]);let dst=u32::from(d[k]);
                        let n=src*a*(255-da)+l.blend.channel(src,dst)*a*da+dst*da*(255-a);
                        d[k]=((n+den/2)/den) as u8;
                    }
                    d[3]=((den+127)/255) as u8;
                }
            }
        };
        #[cfg(not(target_arch="wasm32"))]
        img.as_mut().par_chunks_mut(w as usize*4).enumerate().for_each(process);
        #[cfg(target_arch="wasm32")]
        img.as_mut().chunks_mut(w as usize*4).enumerate().for_each(process);
}
pub struct Compositor{
    mode:Acceleration,backend:Backend,
    #[cfg(all(feature="gpu",not(target_arch="wasm32")))] gpu:Option<gpu::Graphics>,
}
impl Compositor{
    pub fn new(mode:Acceleration)->Result<Self>{
        let mut this=Self{mode,backend:Backend{name:"cpu".into(),adapter:None,fallback_reason:None},#[cfg(all(feature="gpu",not(target_arch="wasm32")))]gpu:None};
        if mode==Acceleration::Cpu{return Ok(this)}
        #[cfg(all(feature="gpu",not(target_arch="wasm32")))]
        match gpu::Graphics::new(false){
            Ok(g)=>{this.backend=Backend{name:g.backend.clone(),adapter:Some(g.adapter.clone()),fallback_reason:None};this.gpu=Some(g);return Ok(this)},
            Err(e)=>this.backend.fallback_reason=Some(format!("{e:#}")),
        }
        #[cfg(any(not(feature="gpu"),target_arch="wasm32"))]
        {this.backend.fallback_reason=Some("GPU feature not built".into());}
        if mode==Acceleration::Gpu{bail!("{}",this.backend.fallback_reason.as_deref().unwrap_or("GPU unavailable"))}
        Ok(this)
    }
    #[cfg(all(feature="native-media",not(target_arch="wasm32")))]
    pub(crate) fn is_cpu(&self)->bool{
        #[cfg(feature="gpu")]
        {self.gpu.is_none()}
        #[cfg(not(feature="gpu"))]
        {true}
    }
    pub fn backend(&self)->&Backend{&self.backend}
    pub fn compose(&mut self,w:u32,h:u32,layers:&[Layer<'_>])->Result<RgbaImage>{
        self.compose_with_alpha(w,h,layers,false)
    }
    pub fn compose_with_alpha(&mut self,w:u32,h:u32,layers:&[Layer<'_>],transparent:bool)->Result<RgbaImage>{
        validate(w,h,layers)?;
        #[cfg(all(feature="gpu",not(target_arch="wasm32")))]
        if let Some(g)=&self.gpu{
            match g.compose_with_alpha(w,h,layers,transparent){
                Ok(out)=>return Ok(out),
                Err(e)=>{if self.mode==Acceleration::Gpu{return Err(e)}self.gpu=None;self.backend=Backend{name:"cpu".into(),adapter:None,fallback_reason:Some(format!("{e:#}"))};}
            }
        }
        cpu_with_alpha(w,h,layers,transparent)
    }
}
#[cfg(all(feature="gpu",not(target_arch="wasm32")))]
pub(crate) mod gpu{
    use super::*;
    use anyhow::{Context,ensure};
    use wgpu::util::DeviceExt;
    use std::sync::{Arc,atomic::{AtomicBool,Ordering}};
    pub struct Graphics{device:wgpu::Device,queue:wgpu::Queue,pipeline:wgpu::ComputePipeline,pub adapter:String,pub backend:String,lost:Arc<AtomicBool>}
    impl Graphics{
        pub fn new(allow_software:bool)->Result<Self>{
            #[cfg(target_os="macos")] let backends=wgpu::Backends::METAL;
            #[cfg(target_os="windows")] let backends=wgpu::Backends::VULKAN|wgpu::Backends::DX12;
            #[cfg(not(any(target_os="macos",target_os="windows")))] let backends=wgpu::Backends::VULKAN;
            let backends=if allow_software && std::env::var_os("VE_TEST_VULKAN").is_some(){wgpu::Backends::VULKAN}else{backends};
            let instance=wgpu::Instance::new(wgpu::InstanceDescriptor{backends,..wgpu::InstanceDescriptor::new_without_display_handle()});
            let mut adapters=pollster::block_on(instance.enumerate_adapters(backends));
            adapters.sort_by_key(|a|match a.get_info().device_type{wgpu::DeviceType::DiscreteGpu=>0,wgpu::DeviceType::IntegratedGpu=>1,wgpu::DeviceType::VirtualGpu=>2,wgpu::DeviceType::Other=>3,wgpu::DeviceType::Cpu=>4});
            let mut last_error=String::from("No hardware graphics adapter");
            for adapter in adapters {
                if !allow_software && !matches!(adapter.get_info().device_type,wgpu::DeviceType::DiscreteGpu|wgpu::DeviceType::IntegratedGpu|wgpu::DeviceType::VirtualGpu){continue}
                match Self::from_adapter(&adapter){Ok(g)=>return Ok(g),Err(e)=>last_error=format!("{e:#}")}
            }
            bail!("{last_error}")
        }
        fn from_adapter(adapter:&wgpu::Adapter)->Result<Self>{
            let limits=adapter.limits();
            let mut required=wgpu::Limits::default();
            required.max_storage_buffer_binding_size=limits.max_storage_buffer_binding_size;
            required.max_buffer_size=limits.max_buffer_size;
            let (device,queue)=pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor{label:Some("Editor compositor"),required_features:wgpu::Features::empty(),required_limits:required,memory_hints:wgpu::MemoryHints::Performance,..Default::default()}))?;
            let lost=Arc::new(AtomicBool::new(false));let signal=lost.clone();
            device.set_device_lost_callback(move |_,_|{signal.store(true,Ordering::Relaxed);});
            Self::with_device(device,queue,adapter.get_info(),lost)
        }
        #[cfg(all(feature="desktop",feature="native-media",target_os="linux"))]
        pub(crate) fn shared(c:&gpui_renderer_wgpu::resident::Context)->Result<Self>{
            Self::with_device((*c.device).clone(),(*c.queue).clone(),c.adapter.clone(),Arc::new(AtomicBool::new(false)))
        }
        fn with_device(device:wgpu::Device,queue:wgpu::Queue,adapter:wgpu::AdapterInfo,lost:Arc<AtomicBool>)->Result<Self>{
            let check=device.push_error_scope(wgpu::ErrorFilter::Validation);
            let shader=device.create_shader_module(wgpu::ShaderModuleDescriptor{label:Some("Source over"),source:wgpu::ShaderSource::Wgsl(include_str!("composite.wgsl").into())});
            let pipeline=device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor{label:Some("Source over"),layout:None,module:&shader,entry_point:Some("main"),compilation_options:Default::default(),cache:None});
            if let Some(e)=pollster::block_on(check.pop()){bail!("GPU pipeline: {e}")}
            Ok(Self{device,queue,pipeline,adapter:adapter.name,backend:format!("{:?}",adapter.backend).to_lowercase(),lost})
        }
        pub(crate) fn check_size(&self,size:u64)->Result<()>{
            let l=self.device.limits();ensure!(size<=u64::from(l.max_storage_buffer_binding_size)&&size<=l.max_buffer_size,"Frame exceeds Graphics storage limits");Ok(())
        }
        pub fn compose(&self,w:u32,h:u32,layers:&[Layer<'_>])->Result<RgbaImage>{
            self.compose_with_alpha(w,h,layers,false)
        }
        pub fn compose_with_alpha(&self,w:u32,h:u32,layers:&[Layer<'_>],transparent:bool)->Result<RgbaImage>{
            ensure!(!self.lost.load(Ordering::Relaxed),"Graphics device lost");
            let size=u64::from(w)*u64::from(h)*4;self.check_size(size)?;
            for l in layers{self.check_size(l.image.as_raw().len() as u64)?;}
            if layers.is_empty(){return cpu_with_alpha(w,h,layers,transparent)}
            let memory=self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
            let validation_scope=self.device.push_error_scope(wgpu::ErrorFilter::Validation);
            let result=self.dispatch(w,h,size,layers,transparent);
            let validation=pollster::block_on(validation_scope.pop());
            let oom=pollster::block_on(memory.pop());
            if let Some(e)=validation.or(oom){bail!("GPU composition: {e}")}
            result
        }
        pub(crate) fn record(&self,w:u32,h:u32,layers:&[Layer<'_>],transparent:bool)->(wgpu::CommandEncoder,wgpu::Buffer){
            let d=&self.device;
            let initial=vec![if transparent{0u32}else{0xff000000u32};(w*h) as usize];
            let canvas=d.create_buffer_init(&wgpu::util::BufferInitDescriptor{label:Some("Canvas"),contents:bytemuck::cast_slice(&initial),usage:wgpu::BufferUsages::STORAGE|wgpu::BufferUsages::COPY_SRC});
            let mut encoder=d.create_command_encoder(&wgpu::CommandEncoderDescriptor{label:Some("Composite")});
            let layout=self.pipeline.get_bind_group_layout(0);
            // Export and preview share this exact stack of compositing passes.
            for l in layers{
                let source=d.create_buffer_init(&wgpu::util::BufferInitDescriptor{label:Some("Layer"),contents:l.image.as_raw(),usage:wgpu::BufferUsages::STORAGE});
                let mut params=[0u32;36];params[..12].copy_from_slice(&[w,h,l.image.width(),l.image.height(),l.x as u32,l.y as u32,l.width,l.height,u32::from(l.opacity),l.cos_q as u32,l.sin_q as u32,l.blend as u32]);for (dst,&src) in params[12..24].iter_mut().zip(&l.color.0){*dst=src as u32;}params[24..].copy_from_slice(&l.raster.uniform());
                let uniform=d.create_buffer_init(&wgpu::util::BufferInitDescriptor{label:Some("Geometry"),contents:bytemuck::cast_slice(&params),usage:wgpu::BufferUsages::UNIFORM});
                let group=d.create_bind_group(&wgpu::BindGroupDescriptor{label:None,layout:&layout,entries:&[
                    wgpu::BindGroupEntry{binding:0,resource:canvas.as_entire_binding()},
                    wgpu::BindGroupEntry{binding:1,resource:source.as_entire_binding()},
                    wgpu::BindGroupEntry{binding:2,resource:uniform.as_entire_binding()},
                ]});
                let mut pass=encoder.begin_compute_pass(&wgpu::ComputePassDescriptor{label:None,timestamp_writes:None});
                pass.set_pipeline(&self.pipeline);pass.set_bind_group(0,&group,&[]);pass.dispatch_workgroups(w.div_ceil(16),h.div_ceil(16),1);
            }
            (encoder,canvas)
        }
        fn dispatch(&self,w:u32,h:u32,size:u64,layers:&[Layer<'_>],transparent:bool)->Result<RgbaImage>{
            let d=&self.device;
            let read=d.create_buffer(&wgpu::BufferDescriptor{label:Some("Readback"),size,usage:wgpu::BufferUsages::COPY_DST|wgpu::BufferUsages::MAP_READ,mapped_at_creation:false});
            let (mut encoder,canvas)=self.record(w,h,layers,transparent);
            encoder.copy_buffer_to_buffer(&canvas,0,&read,0,size);
            self.queue.submit(Some(encoder.finish()));
            let slice=read.slice(..);let (tx,rx)=std::sync::mpsc::channel();
            slice.map_async(wgpu::MapMode::Read,move|r|{let _=tx.send(r);});
            d.poll(wgpu::PollType::wait_indefinitely())?;
            rx.recv().context("GPU readback callback lost")??;
            let bytes=slice.get_mapped_range()?.to_vec();read.unmap();
            ensure!(!self.lost.load(Ordering::Relaxed),"Graphics device lost");
            RgbaImage::from_raw(w,h,bytes).context("Invalid readback size")
        }
    }
    #[test]
    fn vulkan_matches_cpu(){
        if std::env::var_os("VE_TEST_VULKAN").is_none(){return}
        let gpu=Graphics::new(true).expect("CI Vulkan adapter");
        let a=RgbaImage::from_pixel(3,2,Rgba([255,30,10,128]));
        let b=RgbaImage::from_fn(4,3,|x,y|Rgba([x as u8*60,y as u8*80,70,190]));
        let mut layers=[Layer{image:&a,x:-2,y:1,width:6,height:4,opacity:173,cos_q:11585,sin_q:11585,color:crate::color::Matrix([1024,0,0,4096,0,512,512,-512,0,0,2048,0]),blend:crate::color::BlendMode::Screen,raster:crate::raster::Raster{offset_x_q8:64,offset_y_q8:-32,mask:[1,0,0,0,32768,32768,2048,0],..Default::default()}},Layer{image:&b,x:3,y:-1,width:5,height:6,opacity:255,cos_q:ROT_Q,sin_q:0,color:Default::default(),blend:crate::color::BlendMode::Overlay,raster:Default::default()},Layer{image:&a,x:0,y:0,width:8,height:6,opacity:93,cos_q:ROT_Q,sin_q:0,color:Default::default(),blend:crate::color::BlendMode::LinearAdd,raster:Default::default()}];
        assert_eq!(gpu.compose(19,11,&layers).unwrap(),cpu(19,11,&layers).unwrap());
        assert_eq!(gpu.compose_with_alpha(19,11,&layers,true).unwrap(),cpu_with_alpha(19,11,&layers,true).unwrap());
        for l in &mut layers{l.raster.sampling_code=2;}
        assert_eq!(gpu.compose_with_alpha(19,11,&layers,true).unwrap(),cpu_with_alpha(19,11,&layers,true).unwrap());
    }
}
#[cfg(test)]mod tests{
    use super::*;
    #[test]fn alpha_and_clipping(){
        let src=RgbaImage::from_pixel(1,1,Rgba([255,0,0,128]));
        let layers=[Layer{image:&src,x:-1,y:1,width:2,height:1,opacity:255,cos_q:ROT_Q,sin_q:0,color:Default::default(),blend:Default::default(),raster:Default::default()}];
        let a=cpu(3,3,&layers).unwrap();
        assert_eq!(a.get_pixel(0,1).0,[128,0,0,255]);assert_eq!(a.get_pixel(1,1).0,[0,0,0,255]);
        let mut comp=Compositor::new(Acceleration::Cpu).unwrap();assert_eq!(comp.compose(3,3,&layers).unwrap(),a);assert_eq!(comp.backend().name,"cpu");
    }
}
#[cfg(test)]
mod direct_tests {
    use super::*;

    #[test]
    fn aligned_rows_match_general_blending() {
        // Cover every source alpha, partial layer opacity, off-canvas clips,
        // nonblack backdrops and opaque row copies.
        let mixed = RgbaImage::from_fn(259, 3, |x, y| {
            Rgba([x as u8, 17, 253, if y == 1 { 255 } else { x as u8 }])
        });
        for x in [-300, -3, 0, 2, 266] {
            for opacity in [0, 1, 127, 254, 255] {
                for code in [0, 1] {
                    let l = Layer {
                        image: &mixed,
                        x,
                        y: -1,
                        width: 259,
                        height: 3,
                        opacity,
                        cos_q: ROT_Q,
                        sin_q: 0,
                        color: Default::default(),
                        blend: Default::default(),
                        raster: crate::raster::Raster {
                            sampling_code: code,
                            ..Default::default()
                        },
                    };
                    assert!(direct(&l));
                    let mut general = RgbaImage::from_pixel(263, 2, Rgba([17, 192, 4, 255]));
                    let mut fast = general.clone();
                    draw_validated(&mut general, &l, false);
                    draw_validated(&mut fast, &l, true);
                    assert_eq!(fast, general);
                }
            }
        }
    }
    #[test]
    fn aligned_path_requires_plain_geometry_and_an_opaque_canvas() {
        let image = RgbaImage::from_pixel(2, 2, Rgba([255, 25, 50, 128]));
        let mut l = Layer {
            image: &image,
            x: 0,
            y: 0,
            width: 2,
            height: 2,
            opacity: 255,
            cos_q: ROT_Q,
            sin_q: 0,
            color: Default::default(),
            blend: Default::default(),
            raster: Default::default(),
        };
        assert_eq!(
            cpu_with_alpha(2, 2, std::slice::from_ref(&l), true).unwrap(),
            image
        );
        l.raster.sampling_code = 2;
        assert!(!direct(&l));
        l.raster.sampling_code = 1;
        l.raster.offset_x_q8 = 1;
        assert!(!direct(&l));
        l.raster.offset_x_q8 = 0;
        l.raster.mask[2] = 1024;
        assert!(!direct(&l));
        l.raster = Default::default();
        l.blend = crate::color::BlendMode::Screen;
        assert!(!direct(&l));
        l.blend = Default::default();
        l.color.0[0] = 512;
        assert!(!direct(&l));
        l.color = Default::default();
        l.width = 3;
        assert!(!direct(&l));
        l.width = 2;
        l.sin_q = 1;
        assert!(!direct(&l));
    }
}
