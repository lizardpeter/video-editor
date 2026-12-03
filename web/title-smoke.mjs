import {chromium} from "playwright";
import assert from "node:assert/strict";
const browser=await chromium.launch({headless:true,args:["--disable-gpu"]});
try{
 const page=await browser.newPage({viewport:{width:1440,height:900}});page.on("pageerror",e=>console.error(e));
 await page.goto("http://127.0.0.1:8080/web/");await page.waitForSelector('body[data-ready="true"]');
 await page.selectOption("#mode","cpu");await page.waitForFunction(()=>window.editorTest.compositor.mode==="cpu");
 await page.getByRole("tab",{name:"Generators",exact:true}).click();
 const create=page.locator("#generator .title-editor");
 await create.getByLabel("Title text",{exact:true}).fill("STUDIO MOTION");
 await create.getByLabel("Text reveal",{exact:true}).selectOption("character");
 await create.getByRole("button",{name:"Preview title",exact:true}).click();
 await page.waitForFunction(()=>{const c=document.querySelector("#generator .title-preview");if(!c||c.width!==1280)return false;const d=c.getContext("2d").getImageData(0,0,c.width,c.height).data;for(let i=3;i<d.length;i+=4)if(d[i]===255)return true;return false;});
 await create.getByRole("button",{name:"Create title asset",exact:true}).click();
 await page.getByRole("tab",{name:"Media",exact:true}).click();
 const card=page.locator("#assets .asset").filter({has:page.locator(".asset-label").filter({hasText:/^Title: STUDIO MOTION · generated$/})});
 await card.waitFor();
 const created=await page.evaluate(()=>Object.values(window.editorTest.getProject().assets));assert.equal(created.length,1);assert.equal(created[0].generator.title.text,"STUDIO MOTION");assert.equal(created[0].generator.title.reveal.mode,"character");
 await card.getByRole("button",{name:"Source",exact:true}).click();
 await page.waitForSelector("#source-preview canvas");
 await card.getByRole("button",{name:"Insert",exact:true}).click();
 await page.locator("#timeline .clip").first().click();
 await page.locator("#scrub").evaluate(e=>{e.value=22;e.dispatchEvent(new Event("input",{bubbles:true}));});
 await page.waitForFunction(()=>{const c=document.getElementById("view"),d=c.getContext("2d").getImageData(0,0,c.width,c.height).data;for(let i=0;i<d.length;i+=4)if(d[i]>240&&d[i+1]>240&&d[i+2]>240)return true;return false;});
 const inspector=page.locator("#inspect .title-editor");await inspector.getByLabel("Title text",{exact:true}).fill("EDITED TITLE");await inspector.getByRole("button",{name:"Apply title changes",exact:true}).click();
 await page.waitForFunction(()=>Object.values(window.editorTest.getProject().assets)[0].generator.title.text==="EDITED TITLE");
 // Verify opt-in wrapping with a narrow title canvas. This text cannot fit on one line.
 const wrapped=page.locator("#inspect .title-editor");
 await wrapped.getByLabel("Title text",{exact:true}).fill("MOTION DESIGN");
 await wrapped.getByLabel("Title canvas width",{exact:true}).fill("400");
 await wrapped.getByLabel("Font size (px)",{exact:true}).fill("88");
 await wrapped.getByLabel("Wrap words to canvas",{exact:true}).check();
 await wrapped.getByRole("button",{name:"Apply title changes",exact:true}).click();
 await page.waitForFunction(()=>{const a=Object.values(window.editorTest.getProject().assets)[0];return a.generator.width===400&&a.generator.title.wrap_words===true&&a.generator.title.text==="MOTION DESIGN";});
 await page.screenshot({path:"web-title.png"});
 await page.evaluate(()=>window.editorTest.flushDraft());await page.reload();await page.waitForSelector('body[data-ready="true"]');
 const restored=await page.evaluate(()=>Object.values(window.editorTest.getProject().assets)[0].generator);assert.equal(restored.title.text,"MOTION DESIGN");assert.equal(restored.title.wrap_words,true);assert.equal(restored.width,400);
 console.log("Title generator UI, real font preview, source monitor, timeline reveal, editing and persistence passed");
}finally{await browser.close();}
