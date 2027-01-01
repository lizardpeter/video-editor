import { chromium } from "playwright";
import assert from "node:assert/strict";
import fs from "node:fs/promises";
const browser=await chromium.launch({headless:true,args:["--disable-gpu"]});
try{
 const page=await browser.newPage();
 await page.goto("http://127.0.0.1:8080/web/tools.html");
 await page.waitForSelector('body[data-ready="true"]',{timeout:60000});
 const result=await page.evaluate(async()=>{
   const {exportVideo}=await import("/web/export.js");
   const result=await exportVideo({width:160,height:90,fpsNum:30,fpsDen:1,frames:90,mode:"cpu",render:async i=>{
     const bytes=new Uint8Array(160*90*4);
     for(let p=0;p<bytes.length;p+=4){bytes[p+(i<30?0:i<60?1:2)]=255;bytes[p+3]=255;}return bytes;
   }});
   const video=document.createElement("video");video.muted=true;video.playsInline=true;video.style.width="160px";document.body.append(video);
   video.src=URL.createObjectURL(result.blob);
   const event=name=>new Promise((resolve,reject)=>{const timeout=setTimeout(()=>reject(Error("Video "+name+" timeout")),15000);video.addEventListener(name,()=>{clearTimeout(timeout);resolve();},{once:true});video.addEventListener("error",()=>{clearTimeout(timeout);reject(Error("Video decode error"));},{once:true});});
   await event("loadeddata");const duration=video.duration;
   const canvas=document.createElement("canvas");canvas.width=160;canvas.height=90;const ctx=canvas.getContext("2d");
   async function sample(target){
     const sought=event("seeked");video.currentTime=target;await sought;
     // seeked does not guarantee that a new decoded frame has been presented.
     const presented=new Promise((resolve,reject)=>{
       const timeout=setTimeout(()=>reject(Error("No presented frame at "+target)),15000);
       const next=(_,m)=>{if(m.mediaTime>=target-0.05){clearTimeout(timeout);video.pause();ctx.drawImage(video,0,0);resolve({time:m.mediaTime,pixel:Array.from(ctx.getImageData(80,45,1,1).data)});}else video.requestVideoFrameCallback(next);};
       video.requestVideoFrameCallback(next);
     });
     await video.play();return await presented;
   }
   const samples=[];for(const t of [2.25,0.25,1.25])samples.push(await sample(t));
   video.remove();URL.revokeObjectURL(video.src);
   return {duration,samples,frames:result.frames,bytes:Array.from(new Uint8Array(await result.blob.arrayBuffer()))};
 });
 assert.ok(Math.abs(result.duration-3)<0.05);assert.equal(result.frames,90);
 for(const [i,channel] of [2,0,1].entries()){const s=result.samples[i];assert.ok(s.pixel[channel]>200&&s.pixel[(channel+1)%3]<40&&s.pixel[(channel+2)%3]<40,JSON.stringify(s));}
 await fs.writeFile("web-export.webm",Buffer.from(result.bytes));
 console.log("WebCodecs export, indexed forward/backward seeks and presented RGB frames passed");
}finally{await browser.close();}
