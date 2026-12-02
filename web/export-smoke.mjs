import { chromium } from "playwright";
import assert from "node:assert/strict";
import fs from "node:fs/promises";
const browser=await chromium.launch({headless:true,args:["--disable-gpu"]});
try{
 const page=await browser.newPage();
 await page.goto("http://127.0.0.1:8080/web/");
 await page.waitForSelector('body[data-ready="true"]',{timeout:60000});
 const result=await page.evaluate(async()=>{
   const {exportVideo}=await import("/web/export.js");
   const result=await exportVideo({width:160,height:90,fpsNum:30,fpsDen:1,frames:30,mode:"cpu",render:async i=>{
     const bytes=new Uint8Array(160*90*4);
     for(let p=0;p<bytes.length;p+=4){bytes[p]=i<15?255:0;bytes[p+1]=i<15?0:255;bytes[p+3]=255;}return bytes;
   }});
   const video=document.createElement("video");video.muted=true;video.src=URL.createObjectURL(result.blob);
   await new Promise((resolve,reject)=>{video.onloadeddata=resolve;video.onerror=()=>reject(Error("WebM could not be decoded"));});
   const duration=video.duration;
   const seek=new Promise((resolve,reject)=>{video.onseeked=resolve;video.onerror=reject;});video.currentTime=0.75;await seek;
   const canvas=document.createElement("canvas");canvas.width=160;canvas.height=90;const ctx=canvas.getContext("2d");ctx.drawImage(video,0,0);
   const pixel=Array.from(ctx.getImageData(80,45,1,1).data);
   URL.revokeObjectURL(video.src);
   return {duration,pixel,frames:result.frames,bytes:Array.from(new Uint8Array(await result.blob.arrayBuffer()))};
 });
 assert.ok(Math.abs(result.duration-1)<0.05);assert.equal(result.frames,30);assert.ok(result.pixel[1]>200&&result.pixel[0]<40);
 await fs.writeFile("web-export.webm",Buffer.from(result.bytes));
 console.log("WebCodecs frame-driven export and WebM playback passed");
}finally{await browser.close();}
