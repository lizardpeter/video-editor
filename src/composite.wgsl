struct Geometry { canvas_w:u32, canvas_h:u32, src_w:u32, src_h:u32, x:i32, y:i32, width:u32, height:u32, opacity:u32, cos_q:i32, sin_q:i32, blend:u32, color_r:vec4<i32>, color_g:vec4<i32>, color_b:vec4<i32>, sampling:u32, offset_x_q8:i32, offset_y_q8:i32, pad:u32, mask_a:vec4<u32>, mask_b:vec4<u32> }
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
fn mask_coverage(u:u32,v:u32)->u32{
    if(all(g.mask_a==vec4<u32>(0u,0u,0u,0u))&&all(g.mask_b==vec4<u32>(32768u,32768u,0u,0u))){return 255u;}
    let x=i32(u/g.width);let y=i32(v/g.height);
    let l=i32(g.mask_a.z);let t=i32(g.mask_a.w);let r=i32(g.mask_b.x);let b=i32(g.mask_b.y);let f=i32(g.mask_b.z);
    var distance=-32768;
    if(r>l&&b>t){
        if(g.mask_a.x==0u){distance=min(min(x-l,r-x),min(y-t,b-y));}
        else{
            let dx=2*x-l-r;let dy=2*y-t-b;
            if(abs(dx)<=r-l&&abs(dy)<=b-t){let nx=dx*16384/(r-l);let ny=dy*16384/(b-t);distance=(16384-(nx*nx+ny*ny)/16384)*min(r-l,b-t)/32768;}
        }
    }
    var a=0u;
    if(f==0){if(distance>=0){a=255u;}}else{a=u32(clamp(max(distance,0)*255/f,0,255));}
    if(g.mask_a.y!=0u){return 255u-a;}return a;
}
fn coord_q8(u:u32,source:u32,dest:u32)->i32{
    let n=(u/32768u)*source;let rem=(u%32768u)*source;
    return i32((n/dest)*256u+((n%dest)*32768u+rem)/(dest*128u))-128;
}
fn unpack_pixel(s:u32)->vec4<u32>{return vec4<u32>(s&255u,(s>>8u)&255u,(s>>16u)&255u,s>>24u);}
fn sample_pixel(u:u32,v:u32)->vec4<u32>{
    if(g.sampling==0u){return unpack_pixel(src[((v/32768u)*g.src_h/g.height)*g.src_w+(u/32768u)*g.src_w/g.width]);}
    let x=u32(clamp(coord_q8(u,g.src_w,g.width),0,i32(g.src_w-1u)*256));
    let y=u32(clamp(coord_q8(v,g.src_h,g.height),0,i32(g.src_h-1u)*256));
    let x0=x/256u;let y0=y/256u;let x1=min(x0+1u,g.src_w-1u);let y1=min(y0+1u,g.src_h-1u);
    let fx=x%256u;let fy=y%256u;
    let p0=unpack_pixel(src[y0*g.src_w+x0]);if(fx==0u&&fy==0u){return p0;}
    let p1=unpack_pixel(src[y0*g.src_w+x1]);let p2=unpack_pixel(src[y1*g.src_w+x0]);let p3=unpack_pixel(src[y1*g.src_w+x1]);
    let a0=p0.a*(256u-fx)*(256u-fy);let a1=p1.a*fx*(256u-fy);let a2=p2.a*(256u-fx)*fy;let a3=p3.a*fx*fy;
    let alpha=a0+a1+a2+a3;if(alpha==0u){return vec4<u32>(0u);}
    let rgb=(p0.rgb*a0+p1.rgb*a1+p2.rgb*a2+p3.rgb*a3+vec3<u32>(alpha/2u))/alpha;
    return vec4<u32>(rgb,(alpha+32768u)/65536u);
}
@compute @workgroup_size(16,16)
fn main(@builtin(global_invocation_id) id:vec3<u32>){
    if(id.x>=g.canvas_w||id.y>=g.canvas_h){return;}
    let x=i32(id.x)-g.x;let y=i32(id.y)-g.y;
    var u=0i;var v=0i;
    if(g.cos_q!=16384||g.sin_q!=0||g.offset_x_q8!=0||g.offset_y_q8!=0){
        let cx=2*x+1-i32(g.width);let cy=2*y+1-i32(g.height);let radius=i32(g.width+g.height)+2;
        if(abs(cx)>radius||abs(cy)>radius){return;}
        let fx=g.offset_x_q8;let fy=g.offset_y_q8;
        u=cx*g.cos_q+cy*g.sin_q+i32(g.width)*16384-(fx*g.cos_q+fy*g.sin_q)/128;
        v=-cx*g.sin_q+cy*g.cos_q+i32(g.height)*16384-(-fx*g.sin_q+fy*g.cos_q)/128;
    }else{
        if(x<0||y<0||x>=i32(g.width)||y>=i32(g.height)){return;}
        u=x*32768+16384;v=y*32768+16384;
    }
    if(u<0||v<0||u>=i32(g.width)*32768||v>=i32(g.height)*32768){return;}
    let coverage=mask_coverage(u32(u),u32(v));if(coverage==0u){return;}
    let s=sample_pixel(u32(u),u32(v));let i=id.y*g.canvas_w+id.x;let d=canvas[i];let a=(((s.a*g.opacity+127u)/255u)*coverage+127u)/255u;
    let rgb=vec3<i32>(s.rgb);
    let r=mix_channel(grade_channel(g.color_r,rgb),d&255u,a);
    let green=mix_channel(grade_channel(g.color_g,rgb),(d>>8u)&255u,a);
    let b=mix_channel(grade_channel(g.color_b,rgb),(d>>16u)&255u,a);
    canvas[i]=0xff000000u|(b<<16u)|(green<<8u)|r;
}
