import {chromium} from "playwright";
import assert from "node:assert/strict";
const browser=await chromium.launch({headless:true,args:["--disable-gpu"]});
try{
 const page=await browser.newPage({viewport:{width:1440,height:900}});
 await page.goto("http://127.0.0.1:8080/web/tools.html");
 await page.waitForSelector('body[data-ready="true"]',{timeout:60000});
 const project=()=>page.evaluate(()=>window.editorTest.getProject());
 const seek=async f=>{await page.locator("#scrub").evaluate((el,f)=>{el.value=f;el.dispatchEvent(new Event("input",{bubbles:true}));},f);await page.locator("#timeline").focus();};
 await seek(60);await page.keyboard.press("i");assert.deepEqual((await project()).timeline_range,{start:240000,end:2400000});
 await seek(179);await page.keyboard.press("o");assert.deepEqual((await project()).timeline_range,{start:240000,end:720000});
 assert.equal(await page.locator("#out-range").inputValue(),"marked");
 assert.equal(await page.evaluate(()=>window.editorTest.deliveryPlan().frames),120);
 assert.equal(await page.locator("#timeline-in-time").inputValue(),"00:00:01:00");
 assert.equal(await page.locator("#timeline-out-time").inputValue(),"00:00:03:00");
 const marker=page.getByRole("button",{name:"Drag timeline in point"});await marker.focus();await page.keyboard.press("ArrowRight");
 assert.equal((await project()).timeline_range.start,244000);
 await page.locator("#timeline").focus();await page.keyboard.press("Alt+x");assert.equal((await project()).timeline_range,undefined);
 await page.getByRole("button",{name:"Undo",exact:true}).click();assert.equal((await project()).timeline_range.start,244000);
 await page.evaluate(async()=>{const {generator_options}=await import("/web/pkg/video_editor.js");const g=JSON.parse(generator_options()).default;window.editorTest.apply([{op:"add_asset",id:"long",asset:{path:"Long graphic",kind:"image",duration:4800000,has_audio:false,generator:g}}]);});
 await seek(0);await page.getByRole("tab",{name:"Media",exact:true}).click();await page.getByRole("button",{name:"Insert",exact:true}).click();
 let p=await project();assert.equal(p.duration,4800000);assert.equal(p.clips[0].duration,4800000);
 await page.evaluate(()=>window.editorTest.apply([{op:"set_duration",duration:7200000}]));
 await page.locator("#fit-duration").click();p=await project();assert.equal(p.duration,4800000);
 await page.evaluate(()=>window.editorTest.flushDraft());await page.reload();await page.waitForSelector('body[data-ready="true"]',{timeout:60000});assert.equal((await project()).timeline_range.start,244000);
 console.log("Timeline keyboard marks, frame nudging, undo, persistence, delivery and auto-extension passed");
}finally{await browser.close();}
