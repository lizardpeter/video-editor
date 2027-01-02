@group(0) @binding(0) var<storage,read_write> pixels:array<u32>;
@compute @workgroup_size(256)
fn main(@builtin(global_invocation_id) id:vec3<u32>){
    let i=id.x + id.y * 4194304u;
    if(i>=arrayLength(&pixels)){return;}
    let c=pixels[i];
    pixels[i]=(c & 0xff00ff00u) | ((c & 255u)<<16u) | ((c>>16u)&255u);
}
