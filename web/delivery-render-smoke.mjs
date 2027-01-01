import {chromium} from "playwright";
import assert from "node:assert/strict";
const browser=await chromium.launch({headless:true,args:["--disable-gpu"]});
try{
 const page=await browser.newPage();
 await page.goto("http://127.0.0.1:8080/web/tools.html");
 await page.waitForSelector('body[data-ready="true"]',{timeout:60000});
 await page.selectOption("#mode","cpu");
 await page.waitForFunction(()=>window.editorTest.compositor.mode==="cpu");
 const result=await page.evaluate(async()=>{
   const e=window.editorTest,{BrowserProject,generator_options}=await import("/web/pkg/video_editor.js");
   const g=JSON.parse(generator_options()).default;
   Object.assign(g,{width:64,height:64,shape:"ellipse",color_a:[255,30,10,255]});
   e.apply([{op:"set_canvas",width:64,height:64,fps:{num:30,den:1}},{op:"set_transparent",transparent:true},{op:"add_asset",id:"shape",asset:{path:"shape",kind:"image",duration:240000,has_audio:false,generator:g}},{op:"add_clip",clip:{id:"shape-clip",asset:"shape",start:0,source_in:0,duration:240000,track:0}}]);
   const before=JSON.stringify(e.getProject());
   const q={width:128,height:128,fpsNum:30,fpsDen:1,start:0,end:240000,frames:30};
   const rendered=await e.deliveryFrame(q);
   const project=new BrowserProject(before),variant=project.delivery_variant(128,128);
   const bytes=variant.generated_rgba("shape",0),dv=new DataView(bytes.buffer,bytes.byteOffset,8);
   const reference=bytes.subarray(8);
   const original=project.generated_rgba("shape",0);
   const old=await e.compositor.compose(128,128,[{src_width:64,src_height:64,rgba:original.subarray(8),x:0,y:0,width:128,height:128,opacity:255}],true);
   const fitted=await e.deliveryFrame({...q,height:192},"fit");
   let padding=true,center=true;
   for(let y=0;y<192;y++)for(let x=0;x<128;x++)for(let c=0;c<4;c++){
     const v=fitted[(y*128+x)*4+c];if(y<32||y>=160){if(v!==0)padding=false;}
     else if(v!==rendered[((y-32)*128+x)*4+c])center=false;
   }
   const same=rendered.length===reference.length&&rendered.every((v,i)=>v===reference[i]);
   const sharper=rendered.some((v,i)=>v!==old[i]);
   const dimensions=[dv.getUint32(0,true),dv.getUint32(4,true)];
   variant.free();project.free();
   return {same,sharper,padding,center,dimensions,unchanged:JSON.stringify(e.getProject())===before};
 });
 assert.deepEqual(result.dimensions,[128,128]);assert.equal(result.same,true);assert.equal(result.sharper,true);assert.equal(result.padding,true);assert.equal(result.center,true);assert.equal(result.unchanged,true);
 console.log("Direct-resolution generated geometry, exact rerasterized pixels, transparent letterbox and immutable project passed");
}finally{await browser.close();}
