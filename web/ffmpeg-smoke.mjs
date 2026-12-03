import {chromium} from "playwright";
import assert from "node:assert/strict";
import fs from "node:fs/promises";
const browser=await chromium.launch({headless:true,args:["--disable-gpu"]});
try{
 const page=await browser.newPage();
 await page.goto("http://127.0.0.1:8080/web/");
 await page.waitForSelector('body[data-ready="true"]',{timeout:60000});
 const result=await page.evaluate(async()=>{
   let workers=0;
   const Original=window.Worker;window.Worker=new Proxy(Original,{construct(){workers++;throw Error("Worker not permitted in local export test");}});
   try{
     const {exportFFmpeg}=await import("/web/ffmpeg-export.js");
     const pcm=new Float32Array(48000*2);for(let i=0;i<48000;i++)pcm[i*2]=pcm[i*2+1]=0.1*Math.sin(i*Math.PI*440/24000);
     const options={width:160,height:90,fpsNum:30,fpsDen:1,frames:30,pcm,render:async i=>{const a=new Uint8Array(160*90*4);for(let p=0;p<a.length;p+=4){a[p+(i<15?0:1)]=255;a[p+3]=255;}return a;}};
     const files={};for(const format of ["mp4","mov"]){const r=await exportFFmpeg({...options,format,preset:"ultrafast"});files[format]=Array.from(new Uint8Array(await r.blob.arrayBuffer()));}
     return {files,workers};
   }finally{window.Worker=Original;}
 });
 assert.equal(result.workers,0);
 for(const [format,bytes] of Object.entries(result.files)){const file=Buffer.from(bytes);assert.equal(file.toString("ascii",4,8),"ftyp");await fs.writeFile("web-ffmpeg."+format,file);}
 await page.locator("#page-deliver").click();
 await page.locator("#out-backend").selectOption("ffmpeg");
 await page.locator("#out-format").selectOption("mp4");
 assert.equal(await page.locator("#out-codec").isDisabled(),true);
 await page.locator("#out-backend").selectOption("webcodecs");
 assert.equal(await page.locator("#out-format").inputValue(),"webm");
 console.log("Local direct-core FFmpeg MP4/MOV and export controls passed without Worker creation");
}finally{await browser.close();}
