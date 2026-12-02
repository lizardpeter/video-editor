struct Geometry { canvas_w:u32, canvas_h:u32, src_w:u32, src_h:u32, x:i32, y:i32, width:u32, height:u32, opacity:u32, pad0:u32, pad1:u32, pad2:u32 }
@group(0) @binding(0) var<storage,read_write> canvas:array<u32>;
@group(0) @binding(1) var<storage,read> src:array<u32>;
@group(0) @binding(2) var<uniform> g:Geometry;
fn mix_channel(s:u32,d:u32,a:u32)->u32{return (s*a+d*(255u-a)+127u)/255u;}
@compute @workgroup_size(16,16)
fn main(@builtin(global_invocation_id) id:vec3<u32>){
    if(id.x>=g.canvas_w||id.y>=g.canvas_h){return;}
    let x=i32(id.x)-g.x;let y=i32(id.y)-g.y;
    if(x<0||y<0||x>=i32(g.width)||y>=i32(g.height)){return;}
    let sx=u32(x)*g.src_w/g.width;let sy=u32(y)*g.src_h/g.height;
    let s=src[sy*g.src_w+sx];let i=id.y*g.canvas_w+id.x;let d=canvas[i];let a=((s>>24u)*g.opacity+127u)/255u;
    let r=mix_channel(s&255u,d&255u,a);
    let green=mix_channel((s>>8u)&255u,(d>>8u)&255u,a);
    let b=mix_channel((s>>16u)&255u,(d>>16u)&255u,a);
    canvas[i]=0xff000000u|(b<<16u)|(green<<8u)|r;
}
