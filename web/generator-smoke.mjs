import {chromium} from "playwright";
import assert from "node:assert/strict";
const browser=await chromium.launch({headless:true,args:["--disable-gpu"]});
try{
 const page=await browser.newPage();page.on("pageerror",e=>console.error(e));
 await page.goto("http://127.0.0.1:8080/web/");await page.waitForSelector('body[data-ready="true"]');
 await page.selectOption("#mode","cpu");await page.waitForFunction(()=>window.editorTest.compositor.mode==="cpu");
 await page.getByRole("button",{name:"Create generated asset",exact:true}).click();await page.getByRole("button",{name:"Insert",exact:true}).click();
 await page.waitForFunction(()=>{const c=document.getElementById("view");const p=c.getContext("2d").getImageData(c.width/2,c.height/2,1,1).data;return p[0]===66&&p[1]===140&&p[2]===250;});
 const project=await page.evaluate(()=>window.editorTest.getProject());const asset=Object.values(project.assets)[0];assert.equal(asset.generator.width,640);
 await page.evaluate(()=>window.editorTest.flushDraft());await page.reload();await page.waitForSelector('body[data-ready="true"]');
 await page.getByText("Rectangle / Solid · generated").waitFor();
 await page.waitForFunction(()=>{const c=document.getElementById("view");return c.getContext("2d").getImageData(c.width/2,c.height/2,1,1).data[0]===66;});
 const result=await page.evaluate(async()=>{const {BrowserProject,generator_options}=await import("./pkg/video_editor.js");const p=BrowserProject.empty(64,64,30,1),g=JSON.parse(generator_options()).default;g.width=64;g.height=64;g.shape="ellipse";g.color_a=[255,0,0,255];p.apply(JSON.stringify([{op:"add_asset",id:"g",asset:{path:"generated",kind:"image",duration:240000,generator:g}}]));const bytes=p.generated_rgba("g",0);const at=8+4*(32*64+32);return {corner:[...bytes.slice(8,12)],center:[...bytes.slice(at,at+4)]};});assert.deepEqual(result.corner,[0,0,0,0]);assert.deepEqual(result.center,[255,0,0,255]);
 await page.evaluate(()=>{const e=window.editorTest,c=e.getProject().clips[0];e.apply([{op:"set_curve",id:c.id,property:"opacity",curve:{default:0,keys:[{tick:0,value:0,easing:{type:"linear"}},{tick:8000,value:1,easing:{type:"linear"}}]}},{op:"set_motion_blur",settings:{samples:4,shutter_angle:180}}]);});
 await page.waitForFunction(()=>{const c=document.getElementById("view");const p=c.getContext("2d").getImageData(c.width/2,c.height/2,1,1).data;return p[0]===4&&p[1]===9&&p[2]===16;});
 assert.equal(await page.locator("#shutter-samples").inputValue(),"4");
 await page.locator("#scrub").evaluate(e=>{e.value=15;e.dispatchEvent(new Event("input",{bubbles:true}));});
 await page.locator("#timeline .clip").first().click();
 await page.getByRole("button",{name:"Split at playhead",exact:true}).click();
 await page.waitForFunction(()=>window.editorTest.getProject().clips.length===2);
 assert.equal(await page.evaluate(()=>window.editorTest.getProject().clips[1].source_in),120000);
 await page.getByRole("button",{name:"Undo",exact:true}).click();
 await page.waitForFunction(()=>window.editorTest.getProject().clips.length===1);
 await page.getByRole("button",{name:"Redo",exact:true}).click();
 await page.waitForFunction(()=>window.editorTest.getProject().clips.length===2);
 console.log("Generated media, temporal accumulation, split and undo/redo passed");
}finally{await browser.close();}
