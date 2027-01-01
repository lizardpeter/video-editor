import {assertFastStart} from "./container-check.mjs";
import {chromium} from "playwright";
import assert from "node:assert/strict";
import fs from "node:fs/promises";
const browser=await chromium.launch({headless:true,args:["--disable-gpu"]});
try{
 const page=await browser.newPage();await page.goto("http://127.0.0.1:8080/web/tools.html");
 await page.waitForSelector('body[data-ready="true"]',{timeout:60000});
 const result=await page.evaluate(async()=>{
   const Original=window.Worker;let workers=0;window.Worker=new Proxy(Original,{construct(){workers++;throw Error("Unexpected Worker");}});
   try{
     const {exportVideo,probeOutput}=await import("/web/export.js");
     const options={format:"mp4",width:160,height:90,fpsNum:30,fpsDen:1,frames:30,mode:"cpu",bitrate:500000,keyframeSeconds:0.5,latencyMode:"realtime",render:async i=>{const a=new Uint8Array(160*90*4);for(let p=0;p<a.length;p+=4){a[p+(i<15?0:1)]=255;a[p+3]=255;}return a;}};
     const support=await probeOutput(options),files={};
     const pcm=new Float32Array(48000*2);for(let i=0;i<48000;i++)pcm[i*2]=pcm[i*2+1]=0.1*Math.sin(i*Math.PI*440/24000);
     for(const [codecChoice,ok] of Object.entries(support.video)){
       if(!ok)continue;
       const result=await exportVideo({...options,codecChoice,pcm:support.audio?pcm:null});
       const video=document.createElement("video");video.muted=true;video.playsInline=true;document.body.append(video);
       const url=URL.createObjectURL(result.blob);
       try{
         const loaded=new Promise((resolve,reject)=>{const timeout=setTimeout(()=>reject(Error("MP4 decode timeout")),15000);video.onloadeddata=()=>{clearTimeout(timeout);resolve();};video.onerror=()=>{clearTimeout(timeout);reject(Error("MP4 decode failed: "+codecChoice));};});
         video.src=url;await loaded;
         if(Math.abs(video.duration-1)>0.1||video.videoWidth!==160||video.videoHeight!==90)throw Error("Incorrect MP4 duration or dimensions");
         const canvas=document.createElement("canvas");canvas.width=160;canvas.height=90;const ctx=canvas.getContext("2d");ctx.drawImage(video,0,0);
         for(const [at,channel] of [[0.25,0],[0.75,1]]){
           const sought=new Promise((resolve,reject)=>{const timer=setTimeout(()=>reject(Error("MP4 seek timeout")),15000);video.addEventListener("seeked",()=>{clearTimeout(timer);resolve();},{once:true});});
           video.currentTime=at;await sought;
           const presented=new Promise((resolve,reject)=>{const timer=setTimeout(()=>reject(Error("MP4 presentation timeout")),15000);const cb=(_,m)=>{if(m.mediaTime>=at-0.05){clearTimeout(timer);video.pause();ctx.drawImage(video,0,0);resolve(Array.from(ctx.getImageData(80,45,1,1).data));}else video.requestVideoFrameCallback(cb);};video.requestVideoFrameCallback(cb);});
           await video.play();const pixel=await presented;
           if(pixel[channel]<180||pixel[1-channel]>60||pixel[2]>60)throw Error("Unexpected decoded MP4 pixel: "+JSON.stringify({codecChoice,at,pixel}));
         }
         files[codecChoice]=Array.from(new Uint8Array(await result.blob.arrayBuffer()));
       }finally{video.remove();URL.revokeObjectURL(url);}
     }
     return {support,files,workers};
   }finally{window.Worker=Original;}
 });
 console.log("WebCodecs MP4 capability",result.support);
 assert.equal(result.workers,0);assert.ok(Object.keys(result.files).length>0,"CI needs at least one working WebCodecs MP4 encoder");
 for(const [name,bytes] of Object.entries(result.files)){const file=Buffer.from(bytes);assert.equal(file.toString("ascii",4,8),"ftyp");assertFastStart(file);await fs.writeFile("web-codecs-"+name+".mp4",file);}
 await page.locator("#page-deliver").click();await page.locator("#out-format").selectOption("mp4");
 await page.locator("#out-probe").click();await page.waitForFunction(()=>document.getElementById("out-capabilities").textContent.includes("Audio:"));
 assert.equal(await page.locator("#out-codec option[value=h264]").isDisabled(),false);
 // Exercise the actual UI result on the current browser, not just the encoder API.
 await page.evaluate(()=>window.editorTest.apply([{op:"set_canvas",width:160,height:90,fps:{num:30,den:1}},{op:"set_duration",duration:120000}]));
 await page.locator("#out-audio").uncheck();
 await page.locator("#out-accel").selectOption("cpu");
 await page.locator("#out-latency").selectOption("realtime");
 await page.locator("#out-codec").selectOption(Object.keys(result.files)[0]);
 await page.locator("#deliver-video").click();
 await page.locator("#export-result[open]").waitFor({timeout:90000});
 await page.waitForFunction(()=>document.getElementById("export-result-video").readyState>=2);
 await page.waitForTimeout(1600);
 const preview=await page.evaluate(async()=>{const v=document.getElementById("export-result-video");const b=await (await fetch(v.src)).blob();await v.play();v.pause();return {width:v.videoWidth,height:v.videoHeight,type:b.type,size:b.size};});
 assert.equal(preview.width,160);assert.equal(preview.height,90);assert.equal(preview.type,"video/mp4");assert.ok(preview.size>0);
 const save=page.waitForEvent("download");await page.locator("#export-result-download").click();assert.equal((await save).suggestedFilename(),"output.mp4");
 await page.locator("#export-result-close").click();
 const checks=await page.evaluate(async()=>{const {assertOutputSize}=await import("/web/export.js");assertOutputSize({width:1920,height:1080},1920,1080);assertOutputSize({width:910,height:512},910,512);try{assertOutputSize({width:910,height:512},1920,1080);return false;}catch(e){return String(e).includes("910 × 512 instead of requested 1920 × 1080");}});
 assert.equal(checks,true,"Silent resolution changes must be rejected");
 console.log("Direct WebCodecs MP4 encode/decode and device probe passed without Workers");
}finally{await browser.close();}
