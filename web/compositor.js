// Same WGSL and RGBA8 integer math as native; never assume WebGPU is available.
const IDENTITY=[1024,0,0,0,0,1024,0,0,0,0,1024,0];
const DEFAULT_RASTER={sampling_code:1,offset_x_q8:0,offset_y_q8:0,mask:[0,0,0,0,32768,32768,0,0]};
function raster(l){return {...DEFAULT_RASTER,...(l.raster??{})};}
function validateRaster(l){
  const r=raster(l);
  if(![0,1,2].includes(r.sampling_code)||![r.offset_x_q8,r.offset_y_q8].every(v=>Number.isInteger(v)&&Math.abs(v)<=128)||!Array.isArray(r.mask)||r.mask.length!==8||r.mask.some((v,i)=>!Number.isInteger(v)||v<0||v>(i<2?1:i===7?0:32768)))throw Error("Invalid raster parameters");
}
export class BrowserCompositor {
  constructor(cpu, shader) { this.cpu=cpu; this.shader=shader; this.device=null; this.pipeline=null; this.mode="auto"; this.reason=null; }
  async init(mode="auto",allowSoftware=false) {
    this.device?.destroy(); this.device=null; this.pipeline=null; this.mode=mode; this.reason=null;
    if(mode==="cpu")return;
    try {
      if(!navigator.gpu)throw Error("WebGPU unavailable in this browser/context");
      const adapter=await navigator.gpu.requestAdapter({powerPreference:"high-performance"});
      if(!adapter)throw Error("No WebGPU adapter");
      if(!allowSoftware&&adapter.info?.isFallbackAdapter)throw Error("Software WebGPU adapter; using WASM CPU");
      const device=await adapter.requestDevice({requiredLimits:{
        maxBufferSize:adapter.limits.maxBufferSize,
        maxStorageBufferBindingSize:adapter.limits.maxStorageBufferBindingSize
      }});
      try {
        const module=device.createShaderModule({code:this.shader});
        this.pipeline=await device.createComputePipelineAsync({layout:"auto",compute:{module,entryPoint:"main"}});
      } catch(e){device.destroy();throw e;}
      this.device=device;
      device.lost.then(info=>{if(this.device===device){this.device=null;this.pipeline=null;this.reason=info.message||"WebGPU device lost";}});
    } catch(e) {this.reason=String(e);if(mode==="gpu")throw e;}
  }
  get backend(){return this.device?"webgpu":"wasm-cpu";}
  async compose(w,h,layers,transparent=false) {
    if(!Number.isInteger(w)||!Number.isInteger(h)||w<=0||h<=0||w>16384||h>16384)throw Error("Invalid canvas");
    for(const l of layers){
      validateRaster(l);
      if(!Number.isInteger(l.blend_code??0)||(l.blend_code??0)<0||(l.blend_code??0)>8)throw Error("Invalid blend mode");
      const color=l.color??IDENTITY;if(!Array.isArray(color)||color.length!==12||color.some((v,i)=>!Number.isInteger(v)||Math.abs(v)>(i%4===3?1048576:131072)))throw Error("Invalid color matrix");
      if(!Number.isInteger(l.src_width)||!Number.isInteger(l.src_height)||l.src_width<1||l.src_height<1||l.src_width>16384||l.src_height>16384||l.rgba.byteLength!==l.src_width*l.src_height*4||
        !Number.isInteger(l.width)||!Number.isInteger(l.height)||l.width<1||l.height<1||l.width>16384||l.height>16384||!Number.isInteger(l.x)||!Number.isInteger(l.y)||Math.abs(l.x)>1000000||Math.abs(l.y)>1000000||!Number.isInteger(l.opacity)||l.opacity<0||l.opacity>255||!Number.isInteger(l.cos_q??16384)||!Number.isInteger(l.sin_q??0)||Math.abs(l.cos_q??16384)>16384||Math.abs(l.sin_q??0)>16384||((l.cos_q??16384)===0&&(l.sin_q??0)===0))throw Error("Invalid layer");
    }
    if(this.device)try{return await this.gpu(w,h,layers,transparent);}catch(e){
      if(this.mode==="gpu")throw e;
      this.reason=String(e);this.device?.destroy();this.device=null;this.pipeline=null;
    }
    if(this.mode==="gpu")throw Error(this.reason||"GPU unavailable");
    const bytes=new Uint8Array(layers.reduce((n,l)=>n+l.rgba.length,0));let pos=0;
    for(const l of layers){bytes.set(l.rgba,pos);pos+=l.rgba.length;}
    return this.cpu(w,h,JSON.stringify(layers.map(({rgba,...l})=>l)),bytes,transparent);
  }
  async gpu(w,h,layers,transparent=false) {
    const d=this.device,p=this.pipeline,bufs=[];
    const buffer=(size,usage,data)=>{if(size>d.limits.maxBufferSize)throw Error("GPU buffer limit");const b=d.createBuffer({size,usage,mappedAtCreation:!!data});bufs.push(b);if(data){new Uint8Array(b.getMappedRange()).set(new Uint8Array(data.buffer,data.byteOffset,data.byteLength));b.unmap();}return b;};
    const size=w*h*4;
    if(size>d.limits.maxStorageBufferBindingSize)throw Error("GPU storage limit");
    d.pushErrorScope("out-of-memory");d.pushErrorScope("validation");
    let result,error;
    try {
      const initial=new Uint32Array(w*h);initial.fill(transparent?0:0xff000000);
      const canvas=buffer(size,GPUBufferUsage.STORAGE|GPUBufferUsage.COPY_SRC,initial);
      const read=buffer(size,GPUBufferUsage.COPY_DST|GPUBufferUsage.MAP_READ);
      const enc=d.createCommandEncoder();
      for(const l of layers){
        if(l.rgba.byteLength>d.limits.maxStorageBufferBindingSize)throw Error("GPU source storage limit");
        const src=buffer(l.rgba.byteLength,GPUBufferUsage.STORAGE,l.rgba);
        const r=raster(l);
        const params=new Uint32Array([w,h,l.src_width,l.src_height,l.x,l.y,l.width,l.height,l.opacity,l.cos_q??16384,l.sin_q??0,l.blend_code??0,...(l.color??IDENTITY),r.sampling_code,r.offset_x_q8,r.offset_y_q8,0,...r.mask]);
        const uniform=buffer(params.byteLength,GPUBufferUsage.UNIFORM,params);
        const bind=d.createBindGroup({layout:p.getBindGroupLayout(0),entries:[{binding:0,resource:{buffer:canvas}},{binding:1,resource:{buffer:src}},{binding:2,resource:{buffer:uniform}}]});
        const pass=enc.beginComputePass();pass.setPipeline(p);pass.setBindGroup(0,bind);pass.dispatchWorkgroups(Math.ceil(w/16),Math.ceil(h/16));pass.end();
      }
      enc.copyBufferToBuffer(canvas,0,read,0,size);d.queue.submit([enc.finish()]);
      await read.mapAsync(GPUMapMode.READ);result=new Uint8Array(read.getMappedRange().slice(0));read.unmap();
    }catch(e){error=e;}
    finally{for(const b of bufs)b.destroy();}
    const validation=await d.popErrorScope(),oom=await d.popErrorScope();
    if(error||validation||oom)throw error||validation||oom;
    if(d!==this.device)throw Error("GPU device lost");
    return result;
  }
}
