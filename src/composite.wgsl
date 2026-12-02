struct Geometry { canvas_w:u32, canvas_h:u32, src_w:u32, src_h:u32, x:i32, y:i32, width:u32, height:u32, opacity:u32, cos_q:i32, sin_q:i32, blend:u32, color_r:vec4<i32>, color_g:vec4<i32>, color_b:vec4<i32> }
@group(0) @binding(0) var<storage,read_write> canvas:array<u32>;
@group(0) @binding(1) var<storage,read> src:array<u32>;
@group(0) @binding(2) var<uniform> g:Geometry;
fn blend_channel(s:u32,d:u32)->u32{
    switch g.blend {
        case 1u:{return (s*d+127u)/255u;}
        case 2u:{return 255u-((255u-s)*(255u-d)+127u)/255u;}
        case 3u:{if(d<128u){return (2u*s*d+127u)/255u;}return 255u-(2u*(255u-s)*(255u-d)+127u)/255u;}
        case 4u:{return min(s+d,255u);}
        case 5u:{return max(s,d)-min(s,d);}
        case 6u:{return min(s,d);}
        case 7u:{return max(s,d);}
        default:{return s;}
    }
}
fn mix_channel(s:u32,d:u32,a:u32)->u32{return (blend_channel(s,d)*a+d*(255u-a)+127u)/255u;}
fn grade_channel(row:vec4<i32>,rgb:vec3<i32>)->u32{let q=row.x*rgb.x+row.y*rgb.y+row.z*rgb.z+row.w;return u32(clamp((q+512)/1024,0,255));}
@compute @workgroup_size(16,16)
fn main(@builtin(global_invocation_id) id:vec3<u32>){
    if(id.x>=g.canvas_w||id.y>=g.canvas_h){return;}
    var x=i32(id.x)-g.x;var y=i32(id.y)-g.y;
    if(g.cos_q!=16384||g.sin_q!=0){
        let cx=2*x+1-i32(g.width);let cy=2*y+1-i32(g.height);
        let radius=i32(g.width+g.height);
        if(abs(cx)>radius||abs(cy)>radius){return;}
        let u=cx*g.cos_q+cy*g.sin_q+i32(g.width)*16384;
        let v=-cx*g.sin_q+cy*g.cos_q+i32(g.height)*16384;
        if(u<0||v<0||u>=2*i32(g.width)*16384||v>=2*i32(g.height)*16384){return;}
        x=u/32768;y=v/32768;
    }
    if(x<0||y<0||x>=i32(g.width)||y>=i32(g.height)){return;}
    let sx=u32(x)*g.src_w/g.width;let sy=u32(y)*g.src_h/g.height;
    let s=src[sy*g.src_w+sx];let i=id.y*g.canvas_w+id.x;let d=canvas[i];let a=((s>>24u)*g.opacity+127u)/255u;
    let rgb=vec3<i32>(i32(s&255u),i32((s>>8u)&255u),i32((s>>16u)&255u));
    let r=mix_channel(grade_channel(g.color_r,rgb),d&255u,a);
    let green=mix_channel(grade_channel(g.color_g,rgb),(d>>8u)&255u,a);
    let b=mix_channel(grade_channel(g.color_b,rgb),(d>>16u)&255u,a);
    canvas[i]=0xff000000u|(b<<16u)|(green<<8u)|r;
}
