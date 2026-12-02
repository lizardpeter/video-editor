import { chromium } from "playwright";
import assert from "node:assert/strict";
const browser=await chromium.launch({headless:true,args:["--disable-gpu"]});
try{
 const page=await browser.newPage();page.on("pageerror",e=>console.error(e));
 await page.goto("http://127.0.0.1:8080/web/");
 await page.waitForSelector('body[data-ready="true"]',{timeout:60000});
 await page.selectOption("#mode","cpu");
 await page.waitForFunction(()=>window.editorTest.compositor.mode==="cpu");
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
 await page.locator("#import").setInputFiles({name:"red.png",mimeType:"image/png",buffer:Buffer.from(generated,"base64")});
 await page.getByRole("button",{name:"Insert",exact:true}).click();
 await page.waitForFunction(()=>{const c=document.getElementById("view");return c.getContext("2d").getImageData(c.width/2,c.height/2,1,1).data[0]===255;});
 await page.screenshot({path:"web-smoke.png"});
 await page.evaluate(()=>window.editorTest.flushDraft());
 await page.reload();await page.waitForSelector('body[data-ready="true"]');
 assert.equal(await page.evaluate(()=>window.editorTest.getProject().duration),480000);
 assert.equal(await page.evaluate(()=>Object.keys(window.editorTest.getProject().assets).length),1);
 await page.getByText("red.png · not linked").waitFor();
 console.log("WASM project transaction, CPU pixels and local media preview passed");
}finally{await browser.close();}
