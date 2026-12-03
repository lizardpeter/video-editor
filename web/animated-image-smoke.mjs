import {chromium} from "playwright";
import assert from "node:assert/strict";
const fixtures=[
 ["clip.gif","image/gif","R0lGODlhBAAEAIEAAAAAAP8AAAAAAAAAACH/C05FVFNDQVBFMi4wAwEAAAAh+QQJCgAAACwAAAAABAAEAAAIDgADBAAAQCBBgwUHAggIACH5BAkUAAAALAAAAAAEAAQAgQAAAAAA/wAAAAAAAAgOAAMEAABAIEGDBQcCCAgAOw=="],
 ["clip.webp","image/webp","UklGRoQAAABXRUJQVlA4WAoAAAACAAAAAwAAAwAAQU5JTQYAAAAAAAAAAABBTk1GKAAAAAAAAAAAAAEAAAMAAGQAAAJWUDhMDwAAAC8BwAAABxD9j/4HIqL/AQBBTk1GKAAAAAAAAAAAAAEAAAMAAMgAAABWUDhMDwAAAC8BwAAABxDR//4HIqL/AQA="]
];
const browser=await chromium.launch({headless:true,args:["--disable-gpu"]});
try{
 const page=await browser.newPage();
 await page.goto("http://127.0.0.1:8080/web/");
 await page.waitForSelector('body[data-ready="true"]',{timeout:60000});
 for(const [name,mimeType,base64] of fixtures){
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
   for(const [i,[pixel,alpha]] of result.frames.entries()){assert.deepEqual(pixel,i===2||i===3?[0,0,255,255]:[255,0,0,255]);assert.equal(alpha,0);}
 }
 console.log("Deterministic transparent GIF and WebP timeline import and reverse seeks passed");
}finally{await browser.close();}
