import {chromium} from "playwright";
import assert from "node:assert/strict";
const browser=await chromium.launch({headless:true,args:["--disable-gpu"]});
try{
 const page=await browser.newPage();await page.goto("http://127.0.0.1:8080/web/");await page.waitForSelector('body[data-ready="true"]');
 const e=await page.evaluate(async()=>{const w=window.editorTest;const {BrowserProject,sample_easing,sample_curve,merge_presets}=await import("./pkg/video_editor.js");const catalog=w.presets();const p=BrowserProject.empty(1280,720,30,2);
 p.apply(JSON.stringify([{op:"add_asset",id:"a",asset:{path:"a.png",kind:"image",duration:480000,has_audio:false}},{op:"add_clip",clip:{id:"c",asset:"a",start:0,source_in:0,duration:480000,track:0}}]));
 p.apply(p.preset_edits(JSON.stringify(catalog),"c","slide-left",0,120000,false));
 const c=JSON.parse(p.json()).clips[0],pack=JSON.parse(p.capture_preset("c","custom.slide","Custom slide"));const merged=JSON.parse(merge_presets(JSON.stringify(catalog),JSON.stringify(pack)));
 const samples=sample_easing(JSON.stringify(catalog.easings.silk.easing),101);
 return {easings:Object.keys(catalog.easings).length,animations:Object.keys(catalog.animations).length,first:sample_curve(JSON.stringify(c.x),0),last:sample_curve(JSON.stringify(c.x),120000),mid:samples[50],saved:!!merged.animations["custom.slide"]};});
 assert.ok(e.easings>=45&&e.animations>=52);assert.ok(Math.abs(e.first+281.6)<1e-8);assert.equal(e.last,0);assert.equal(e.mid,.5);assert.ok(e.saved);
 const data=await page.evaluate(()=>{const c=document.createElement("canvas");c.width=2;c.height=2;return c.toDataURL().split(",")[1];});
 await page.locator("#import").setInputFiles({name:"test.png",mimeType:"image/png",buffer:Buffer.from(data,"base64")});
 await page.getByRole("button",{name:"Insert",exact:true}).click();
 await page.locator("#timeline .clip").first().click();
 await page.getByRole("button",{name:"Apply animation",exact:true}).click();
 await page.waitForFunction(()=>window.editorTest.getProject().clips[0].scale_x.keys.length===2);
 assert.ok(await page.locator(".curve-graph").isVisible());
 console.log("Shared preset catalog, normalized recipes, custom capture and browser UI passed");
}finally{await browser.close();}
