import { chromium } from "playwright";
import assert from "node:assert/strict";
import fs from "node:fs/promises";
const browser=await chromium.launch({headless:true,args:["--disable-gpu"]});
try{
 const page=await browser.newPage();page.on("pageerror",e=>console.error(e));
 await page.goto("http://127.0.0.1:8080/web/tools.html");
 await page.waitForSelector('body[data-ready="true"]',{timeout:60000});
 await page.selectOption("#mode","cpu");
 await page.waitForFunction(()=>window.editorTest.compositor.mode==="cpu");
 const fontPath=process.env.VE_TEST_FONT;
 assert.ok(fontPath,"Pinned test font path required");
 const before=await page.evaluate(()=>window.editorTest.fontIds());
 await page.getByRole("tab",{name:"Fonts",exact:true}).click();await page.locator("#font").setInputFiles(fontPath);
 await page.waitForFunction(n=>window.editorTest.fontIds().length>n,before.length);
 const fontId=await page.evaluate(before=>window.editorTest.fontIds().find(id=>!before.includes(id)),before);
 await page.getByRole("button",{name:"Set default",exact:true}).last().click();
 assert.equal(fontId.length,64);
 const result=await page.evaluate(async()=>{
   const e=window.editorTest;
   const layer={src_width:1,src_height:1,x:0,y:0,width:2,height:2,opacity:128,rgba:new Uint8Array([200,0,0,128])};
   const rgba=await e.compositor.compose(2,2,[layer]);
   e.apply([{op:"set_duration",duration:480000}]);
   return {pixel:Array.from(rgba.slice(0,4)),duration:e.getProject().duration,backend:e.compositor.backend};
 });
 assert.deepEqual(result.pixel,[50,0,0,255]);assert.equal(result.duration,480000);assert.equal(result.backend,"wasm-cpu");
 // Import a real local PNG, link it, and preview through the shared engine.
 
 // Use a browser-generated PNG to avoid external test assets.
 const generated=await page.evaluate(()=>{const c=document.createElement("canvas");c.width=2;c.height=2;const x=c.getContext("2d");x.fillStyle="#ff0000";x.fillRect(0,0,2,2);return c.toDataURL().split(",")[1];});
 await page.getByRole("tab",{name:"Media",exact:true}).click();await page.locator("#import").setInputFiles({name:"red.png",mimeType:"image/png",buffer:Buffer.from(generated,"base64")});
 await page.getByRole("button",{name:"Insert",exact:true}).click();
 await page.waitForFunction(()=>{const c=document.getElementById("view");return c.getContext("2d").getImageData(c.width/2,c.height/2,1,1).data[0]===255;});
 await page.evaluate(()=>window.editorTest.apply([{op:"add_caption",caption:{id:"test-caption",words:[{text:"Hello",start:0,end:240000}]}}]));
 await page.waitForFunction(()=>window.editorTest.getProject().captions[0]?.font_id);
 assert.equal(await page.evaluate(()=>window.editorTest.getProject().captions[0].font_id),fontId);
 await page.screenshot({path:"web-smoke.png"});
 // Insert extends the two-second project to include the complete five-second still.
 const inserted=await page.evaluate(()=>{const p=window.editorTest.getProject();return [p.duration,p.clips[0].duration];});
 assert.deepEqual(inserted,[1200000,1200000]);
 await page.evaluate(()=>window.editorTest.flushDraft());
 await page.reload();await page.waitForSelector('body[data-ready="true"]');
 assert.equal(await page.evaluate(()=>window.editorTest.getProject().duration),inserted[0]);
 assert.equal(await page.evaluate(()=>Object.keys(window.editorTest.getProject().assets).length),1);
 await page.getByText("red.png · not linked").waitFor();
 assert.ok((await page.evaluate(()=>window.editorTest.fontIds())).includes(fontId));
 assert.equal(await page.evaluate(()=>window.editorTest.defaultFont()),fontId);
 // Open a tiny real project for an end-to-end UI video export.
 const project=await page.evaluate(()=>window.editorTest.getProject());
 project.width=160;project.height=90;project.duration=240000;project.clips[0].duration=240000;
 await page.locator("#open").setInputFiles({name:"small.json",mimeType:"application/json",buffer:Buffer.from(JSON.stringify(project))});
 await page.waitForFunction(()=>window.editorTest.getProject().width===160);
 await page.locator(".asset input[type=file]").first().setInputFiles({name:"red.png",mimeType:"image/png",buffer:Buffer.from(generated,"base64")});
 await page.getByText("red.png · linked",{exact:false}).waitFor();
 await page.selectOption("#mode","cpu");
 await page.waitForFunction(()=>window.editorTest.compositor.mode==="cpu");
 await page.locator("#page-deliver").click();await page.locator("#out-format").selectOption("webm");
 await page.getByRole("button",{name:"Export video"}).click();
 await page.locator("#export-result[open]").waitFor({timeout:90000});
 const download=page.waitForEvent("download",{timeout:90000});
 await page.locator("#export-result-download").click();
 const file=await download;await file.saveAs("web-project-export.webm");
 assert.ok((await fs.stat("web-project-export.webm")).size>100);
 console.log("WASM project transaction, CPU pixels and local media preview passed");
}finally{await browser.close();}
