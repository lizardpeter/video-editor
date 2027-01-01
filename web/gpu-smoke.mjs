import { chromium } from "playwright";
import assert from "node:assert/strict";
// Software Vulkan is intentionally permitted only in this parity test.
const browser=await chromium.launch({headless:true,args:["--enable-unsafe-webgpu","--enable-features=Vulkan","--use-angle=swiftshader","--enable-dawn-features=allow_unsafe_apis"]});
try{
 const page=await browser.newPage();
 await page.goto("http://127.0.0.1:8080/web/tools.html");
 await page.waitForSelector('body[data-ready="true"]',{timeout:60000});
 const result=await page.evaluate(async()=>{
   const {BrowserCompositor}=await import("/web/compositor.js");
   const {composite_cpu_with_alpha,compositor_shader}=await import("/web/pkg/video_editor.js");
   const gpu=new BrowserCompositor(composite_cpu_with_alpha,compositor_shader()),cpu=new BrowserCompositor(composite_cpu_with_alpha,compositor_shader());
   await gpu.init("gpu",true);await cpu.init("cpu");
   const layers=[{src_width:2,src_height:1,x:-1,y:1,width:6,height:3,opacity:173,cos_q:11585,sin_q:11585,color:[1024,0,0,4096,0,512,512,-512,0,0,2048,0],blend_code:2,raster:{sampling_code:1,offset_x_q8:64,offset_y_q8:-32,mask:[1,0,0,0,32768,32768,2048,0]},rgba:new Uint8Array([255,30,10,128,40,60,80,255])},{src_width:1,src_height:1,x:2,y:0,width:3,height:4,opacity:255,blend_code:3,rgba:new Uint8Array([20,140,90,190])},{src_width:1,src_height:1,x:0,y:0,width:8,height:6,opacity:150,blend_code:8,rgba:new Uint8Array([255,90,200,128])}];
   const g=await gpu.compose(19,11,layers),c=await cpu.compose(19,11,layers);
   const ga=await gpu.compose(19,11,layers,true),ca=await cpu.compose(19,11,layers,true);
   const cubic=layers.map(l=>({...l,raster:{...l.raster,sampling_code:2}}));const cg=await gpu.compose(19,11,cubic,true),cc=await cpu.compose(19,11,cubic,true);
   return {cubicEqual:cg.length===cc.length&&cg.every((v,i)=>v===cc[i]),backend:gpu.backend,equal:g.length===c.length&&g.every((v,i)=>v===c[i]),alphaEqual:ga.length===ca.length&&ga.every((v,i)=>v===ca[i]),transparent:ca.some((v,i)=>i%4===3&&v<255)};
 });
 assert.equal(result.backend,"webgpu");assert.equal(result.equal,true);assert.equal(result.alphaEqual,true);assert.equal(result.transparent,true);assert.equal(result.cubicEqual,true);
 console.log("WebGPU / WASM CPU pixel parity passed");
}finally{await browser.close();}
