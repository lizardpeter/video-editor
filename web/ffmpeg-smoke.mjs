import {assertFastStart} from "./container-check.mjs";
import {chromium} from "playwright";
import assert from "node:assert/strict";
import fs from "node:fs/promises";
const browser=await chromium.launch({headless:true,args:["--disable-gpu"]});
try{
 const page=await browser.newPage();
 await page.goto("http://127.0.0.1:8080/web/tools.html");
 await page.waitForSelector('body[data-ready="true"]',{timeout:60000});
 page.on("console",m=>console.log("browser:",m.text()));
 const result=await page.evaluate(async()=>{
   let workers=0;
   const Original=window.Worker;window.Worker=new Proxy(Original,{construct(){workers++;throw Error("Worker not permitted in local export test");}});
   try{
     const {exportFFmpeg,exportAudioFFmpeg}=await import("/web/ffmpeg-export.js");
     const pcm=new Float32Array(48000*2);for(let i=0;i<48000;i++)pcm[i*2]=pcm[i*2+1]=0.1*Math.sin(i*Math.PI*440/24000);
     const options={width:160,height:90,fpsNum:30,fpsDen:1,frames:30,pcm,render:async i=>{const a=new Uint8Array(160*90*4);for(let p=0;p<a.length;p+=4){a[p+(i<15?0:1)]=255;a[p+3]=255;}return a;}};
     const files={};for(const format of ["mp4","mov"]){console.log("Starting FFmpeg video "+format);const r=await exportFFmpeg({...options,format,preset:"ultrafast"});console.log("Completed FFmpeg video "+format);files[format]=Array.from(new Uint8Array(await r.blob.arrayBuffer()));}
     const alphaFiles={};
     const alphaOptions={width:32,height:16,fpsNum:10,fpsDen:1,frames:2,transparent:true,render:async i=>{const a=new Uint8Array(32*16*4);for(let y=0;y<16;y++)for(let x=0;x<16;x++){const at=(y*32+x)*4;a[at+(i?2:0)]=255;a[at+3]=128;}return a;}};
     for(const format of ["gif","mov4444"]){
       console.log("Starting alpha export "+format);
       const out=await exportFFmpeg({...alphaOptions,format});
       alphaFiles[format]=Array.from(new Uint8Array(await out.blob.arrayBuffer()));
     }
     let vp9Blocked=false;try{await exportFFmpeg({...alphaOptions,format:"webm-alpha"});}catch(e){vp9Blocked=String(e).includes("disabled");}if(!vp9Blocked)throw Error("Unsafe WASM VP9 path was not blocked");
     const gif=new ImageDecoder({data:new Uint8Array(alphaFiles.gif),type:"image/gif"});
     let gifPixels;
     try{await gif.tracks.ready;const {image}=await gif.decode({frameIndex:0});try{const c=document.createElement("canvas");c.width=32;c.height=16;const ctx=c.getContext("2d");ctx.drawImage(image,0,0);gifPixels=Array.from(ctx.getImageData(0,0,32,16).data.slice(0,32*4));}finally{image.close();}}finally{gif.close();}
     const audioFiles={};
     for(const format of ["m4a","flac","mp3","opus"]){
       console.log("Starting FFmpeg audio "+format);
       const r=await exportAudioFFmpeg({pcm,format,bitrate:192000});
       console.log("Completed FFmpeg audio "+format);
       audioFiles[format]=Array.from(new Uint8Array(await r.blob.arrayBuffer()));
     }
     return {files,alphaFiles,gifPixels,audioFiles,workers};
   }finally{window.Worker=Original;}
 });
 assert.equal(result.workers,0);
 assert.equal(Buffer.from(result.alphaFiles.gif).toString("ascii",0,3),"GIF");assert.equal(result.gifPixels[3],255);assert.equal(result.gifPixels[16*4+3],0);
 assert.equal(Buffer.from(result.alphaFiles.mov4444).toString("ascii",4,8),"ftyp");assertFastStart(result.alphaFiles.mov4444);
 await fs.writeFile("web-alpha.gif",Buffer.from(result.alphaFiles.gif));await fs.writeFile("web-alpha.mov",Buffer.from(result.alphaFiles.mov4444));
 for(const [format,bytes] of Object.entries(result.files)){const file=Buffer.from(bytes);assert.equal(file.toString("ascii",4,8),"ftyp");assertFastStart(file);await fs.writeFile("web-ffmpeg."+format,file);}
 for(const [format,bytes] of Object.entries(result.audioFiles)){
   const file=Buffer.from(bytes);assert.ok(file.length>500);
   if(format==="m4a"){assert.equal(file.toString("ascii",4,8),"ftyp");assertFastStart(file);}
   if(format==="flac")assert.equal(file.toString("ascii",0,4),"fLaC");
   if(format==="opus"){assert.equal(file.toString("ascii",0,4),"OggS");let p=0,seq=0,granule=0n,skip=0;while(p<file.length){assert.equal(file.toString("ascii",p,p+4),"OggS");const n=file[p+26],size=27+n+file.subarray(p+27,p+27+n).reduce((a,b)=>a+b,0);assert.equal(file.readUInt32LE(p+18),seq++);if(p===0)skip=file.readUInt16LE(p+27+n+10);granule=file.readBigUInt64LE(p+6);if(p+size===file.length)assert.equal(file[p+5]&4,4);p+=size;}assert.equal(granule,48000n+BigInt(skip));}
   if(format==="mp3")assert.ok(file.toString("ascii",0,3)==="ID3"||(file[0]===255&&(file[1]&224)===224));
   await fs.writeFile("web-audio-only."+format,file);
 }
 await page.locator("#page-deliver").click();
 assert.equal(await page.locator("#out-format").inputValue(),"mp4");
 assert.equal(await page.locator("#out-codec").inputValue(),"h264");
 assert.match(await page.locator("#out-audio-codec").textContent(),/AAC-LC/);
 await page.locator("#out-format").selectOption("webm");
 assert.match(await page.locator("#out-audio-codec").textContent(),/Opus/);
 await page.locator("#out-format").selectOption("mp4");
 await page.locator("#audio-format").selectOption("flac");
 assert.equal(await page.locator("#audio-bitrate").isDisabled(),true);
 await page.locator("#audio-format").selectOption("m4a");
 assert.equal(await page.locator("#audio-bitrate").isDisabled(),false);
 await page.locator("#out-backend").selectOption("ffmpeg");
 await page.locator("#out-format").selectOption("mp4");
 assert.equal(await page.locator("#out-codec").isDisabled(),true);
 await page.locator("#out-backend").selectOption("webcodecs");
 assert.equal(await page.locator("#out-format").inputValue(),"mp4");
 console.log("Local direct-core FFmpeg MP4/MOV and export controls passed without Worker creation");
}finally{await browser.close();}
