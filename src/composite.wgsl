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
const SRGB_LINEAR:array<u32,256> = array<u32,256>(
    0u,20u,40u,60u,80u,99u,119u,139u,159u,179u,199u,219u,241u,264u,288u,313u,
    340u,367u,396u,427u,458u,491u,526u,562u,599u,637u,677u,718u,761u,805u,851u,898u,
    947u,997u,1048u,1101u,1156u,1212u,1270u,1330u,1391u,1453u,1517u,1583u,1651u,1720u,1790u,1863u,
    1937u,2013u,2090u,2170u,2250u,2333u,2418u,2504u,2592u,2681u,2773u,2866u,2961u,3058u,3157u,3258u,
    3360u,3464u,3570u,3678u,3788u,3900u,4014u,4129u,4247u,4366u,4488u,4611u,4736u,4864u,4993u,5124u,
    5257u,5392u,5530u,5669u,5810u,5953u,6099u,6246u,6395u,6547u,6700u,6856u,7014u,7174u,7335u,7500u,
    7666u,7834u,8004u,8177u,8352u,8528u,8708u,8889u,9072u,9258u,9445u,9635u,9828u,10022u,10219u,10417u,
    10619u,10822u,11028u,11235u,11446u,11658u,11873u,12090u,12309u,12530u,12754u,12980u,13209u,13440u,13673u,13909u,
    14146u,14387u,14629u,14874u,15122u,15371u,15623u,15878u,16135u,16394u,16656u,16920u,17187u,17456u,17727u,18001u,
    18277u,18556u,18837u,19121u,19407u,19696u,19987u,20281u,20577u,20876u,21177u,21481u,21787u,22096u,22407u,22721u,
    23038u,23357u,23678u,24002u,24329u,24658u,24990u,25325u,25662u,26001u,26344u,26688u,27036u,27386u,27739u,28094u,
    28452u,28813u,29176u,29542u,29911u,30282u,30656u,31033u,31412u,31794u,32179u,32567u,32957u,33350u,33745u,34143u,
    34544u,34948u,35355u,35764u,36176u,36591u,37008u,37429u,37852u,38278u,38706u,39138u,39572u,40009u,40449u,40891u,
    41337u,41785u,42236u,42690u,43147u,43606u,44069u,44534u,45002u,45473u,45947u,46423u,46903u,47385u,47871u,48359u,
    48850u,49344u,49841u,50341u,50844u,51349u,51858u,52369u,52884u,53401u,53921u,54445u,54971u,55500u,56032u,56567u,
    57105u,57646u,58190u,58737u,59287u,59840u,60396u,60955u,61517u,62082u,62650u,63221u,63795u,64372u,64952u,65535u
);
fn linear_add(s:u32,d:u32,a:u32)->u32{
    let value=min(65535u,SRGB_LINEAR[d]+(SRGB_LINEAR[s]*a+127u)/255u);
    var lo=0u;var hi=256u;
    while(lo<hi){let mid=(lo+hi)/2u;if(SRGB_LINEAR[mid]<value){lo=mid+1u;}else{hi=mid;}}
    if(lo==0u){return 0u;}if(lo>=256u){return 255u;}
    if(value-SRGB_LINEAR[lo-1u]<=SRGB_LINEAR[lo]-value){return lo-1u;}return lo;
}
fn mix_channel(s:u32,d:u32,a:u32)->u32{if(g.blend==8u){return linear_add(s,d,a);}return (blend_channel(s,d)*a+d*(255u-a)+127u)/255u;}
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
fn div_round(n:i32,d:i32)->i32{if(n<0){return -((-n+d/2)/d);}return (n+d/2)/d;}
fn cubic_weights(t:i32)->vec4<i32>{
    let t2=t*t;let t3=t2*t;
    let a=div_round(-65536*t+512*t2-t3,131072);
    let c=div_round(65536*t+1024*t2-3*t3,131072);
    let d=div_round(-256*t2+t3,131072);
    return vec4<i32>(a,256-a-c-d,c,d);
}
fn bicubic(x:u32,y:u32)->vec4<u32>{
    let wx=cubic_weights(i32(x%256u));let wy=cubic_weights(i32(y%256u));
    var alpha=0i;var rgb=vec3<i32>(0i);
    for(var j=0i;j<4;j++){
        let py=u32(clamp(i32(y/256u)+j-1,0,i32(g.src_h)-1));
        var row_a=0i;var row_rgb=vec3<i32>(0i);
        for(var k=0i;k<4;k++){
            let px=u32(clamp(i32(x/256u)+k-1,0,i32(g.src_w)-1));
            let p=vec4<i32>(unpack_pixel(src[py*g.src_w+px]));let a=p.a*wx[k];
            row_a+=a;row_rgb+=p.rgb*a;
        }
        alpha+=row_a*wy[j];
        rgb+=vec3<i32>(div_round(row_rgb.r,256),div_round(row_rgb.g,256),div_round(row_rgb.b,256))*wy[j];
    }
    let a=clamp(div_round(alpha,65536),0,255);
    if(a==0){return vec4<u32>(0u);}
    let den=max(div_round(alpha,256),1);
    return vec4<u32>(u32(clamp(div_round(rgb.r,den),0,255)),u32(clamp(div_round(rgb.g,den),0,255)),u32(clamp(div_round(rgb.b,den),0,255)),u32(a));
}
fn sample_pixel(u:u32,v:u32)->vec4<u32>{
    if(g.sampling==0u){return unpack_pixel(src[((v/32768u)*g.src_h/g.height)*g.src_w+(u/32768u)*g.src_w/g.width]);}
    let x=u32(clamp(coord_q8(u,g.src_w,g.width),0,i32(g.src_w-1u)*256));
    let y=u32(clamp(coord_q8(v,g.src_h,g.height),0,i32(g.src_h-1u)*256));
    if(g.sampling==2u){return bicubic(x,y);}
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
    if(a==0u){return;}
    let rgb=vec3<i32>(s.rgb);
    let da=d>>24u;
    if(da!=255u){
        let sr=vec3<u32>(grade_channel(g.color_r,rgb),grade_channel(g.color_g,rgb),grade_channel(g.color_b,rgb));
        let dst=unpack_pixel(d).rgb;
        var blended=vec3<u32>(blend_channel(sr.r,dst.r),blend_channel(sr.g,dst.g),blend_channel(sr.b,dst.b));
        if(g.blend==8u){blended=vec3<u32>(linear_add(sr.r,dst.r,255u),linear_add(sr.g,dst.g,255u),linear_add(sr.b,dst.b,255u));}
        let den=a*255u+da*(255u-a);
        let result=(sr*a*(255u-da)+blended*a*da+dst*da*(255u-a)+vec3<u32>(den/2u))/den;
        canvas[i]=(((den+127u)/255u)<<24u)|(result.b<<16u)|(result.g<<8u)|result.r;
        return;
    }
    let r=mix_channel(grade_channel(g.color_r,rgb),d&255u,a);
    let green=mix_channel(grade_channel(g.color_g,rgb),(d>>8u)&255u,a);
    let b=mix_channel(grade_channel(g.color_b,rgb),(d>>16u)&255u,a);
    canvas[i]=0xff000000u|(b<<16u)|(green<<8u)|r;
}
