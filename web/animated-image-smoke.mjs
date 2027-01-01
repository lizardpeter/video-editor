import {chromium} from "playwright";
import assert from "node:assert/strict";
const fixtures=[
 ["clip.gif","image/gif","R0lGODlhBAAEAIEAAAAAAP8AAAAAAAAAACH/C05FVFNDQVBFMi4wAwEAAAAh+QQJCgAAACwAAAAABAAEAAAIDgADBAAAQCBBgwUHAggIACH5BAkUAAAALAAAAAAEAAQAgQAAAAAA/wAAAAAAAAgOAAMEAABAIEGDBQcCCAgAOw=="],
 ["clip.webp","image/webp","UklGRoQAAABXRUJQVlA4WAoAAAACAAAAAwAAAwAAQU5JTQYAAAAAAAAAAABBTk1GKAAAAAAAAAAAAAEAAAMAAGQAAAJWUDhMDwAAAC8BwAAABxD9j/4HIqL/AQBBTk1GKAAAAAAAAAAAAAEAAAMAAMgAAABWUDhMDwAAAC8BwAAABxDR//4HIqL/AQA="]
];
const browser=await chromium.launch({headless:true,args:["--disable-gpu"]});
try{
 const page=await browser.newPage();
 await page.goto("http://127.0.0.1:8080/web/tools.html");
 await page.waitForSelector('body[data-ready="true"]',{timeout:60000});
 for(const [name,mimeType,base64] of [...fixtures,...fixtures.map(([n,m,b])=>["fallback-"+n,m,b])]){
   if(name.startsWith("fallback-"))await page.evaluate(()=>Object.defineProperty(window,"ImageDecoder",{value:undefined,configurable:true}));
   await page.locator("#import").setInputFiles({name,mimeType,buffer:Buffer.from(base64,"base64")});
   await page.waitForFunction(n=>Object.values(window.editorTest.getProject().assets).some(a=>a.path===n),name);
   const result=await page.evaluate(async n=>{
     const [id,a]=Object.entries(window.editorTest.getProject().assets).find(([_,a])=>a.path===n);
     const frames=[];
     for(const tick of [0,23999,24000,71999,0]){
       const f=await window.editorTest.readMedia(id,tick);frames.push([Array.from(f.rgba.slice(0,4)),f.rgba[11]]);
     }
     return {asset:a,frames};
   },name);
   assert.equal(result.asset.kind,"video");assert.equal(result.asset.has_audio,false);assert.equal(result.asset.duration,72000);
   for(const [i,[pixel,alpha]] of result.frames.entries()){assert.deepEqual(pixel,i===2||i===3?[0,0,255,255]:[255,0,0,255]);assert.equal(alpha,0,name+" frame "+i+" alpha");}
 }
 await page.locator("#import").setInputFiles({name:"alpha.jxl",mimeType:"image/jxl",buffer:Buffer.from("/woYELASCBAQAHgASxiLFcIR4m2ouAvIAED83TahHklWbh6fBYcqHQ0A","base64")});
 await page.waitForFunction(()=>Object.values(window.editorTest.getProject().assets).some(a=>a.path==="alpha.jxl"));
 const jxl=await page.evaluate(async()=>{const [id,a]=Object.entries(window.editorTest.getProject().assets).find(([_,a])=>a.path==="alpha.jxl");const f=await window.editorTest.readMedia(id,0);return {asset:a,width:f.src_width,height:f.src_height,pixel:Array.from(f.rgba.slice(0,8)),transparent:f.rgba[11]};});
 assert.equal(jxl.asset.kind,"image");assert.equal(jxl.asset.duration,1200000);assert.equal(jxl.width,4);assert.equal(jxl.height,4);assert.equal(jxl.pixel[3],128);assert.equal(jxl.pixel[7],255);assert.equal(jxl.transparent,0);assert.ok(jxl.pixel[0]>250&&jxl.pixel[6]>250,JSON.stringify(jxl));
 const verified=await page.evaluate(async()=>{
   const {exportWebp}=await import("/web/webp-export.js");const {PortableImage}=await import("/web/animated-image.js");
   const r=await exportWebp({width:4,height:4,fpsNum:10,fpsDen:1,frames:2,render:async i=>{const a=new Uint8Array(64);a.set(i?[0,0,255,255]:[255,0,0,128]);return a;}});
   const d=await PortableImage.open(r.blob);
   try{return {duration:d.durationTicks,frames:await Promise.all([0,24000,0].map(async t=>Array.from((await d.frame(t)).rgba.slice(0,8))))};}finally{d.close();}
 });
 assert.equal(verified.duration,48000);assert.deepEqual(verified.frames,[[255,0,0,128,0,0,0,0],[0,0,255,255,0,0,0,0],[255,0,0,128,0,0,0,0]]);
 console.log("Deterministic GIF/WebP and JPEG XL imports plus lossless WebP export roundtrip passed");
}finally{await browser.close();}
