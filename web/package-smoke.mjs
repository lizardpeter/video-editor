import {chromium} from "playwright";
import assert from "node:assert/strict";
const build=process.env.GITHUB_SHA;
assert.match(build,/^[a-f0-9]{40}$/);
const browser=await chromium.launch({headless:true,args:["--disable-gpu"]});
try{
 const page=await browser.newPage();
 // Poison the old unversioned module URLs. The packaged app must never use them.
 await page.route("**/app.js",route=>{if(!route.request().url().includes("/assets/"+build+"/"))return route.abort();return route.continue();});
 await page.goto("http://127.0.0.1:8080/dist/web/");
 await page.waitForSelector('body[data-ready="true"]',{timeout:60000});
 assert.equal(await page.locator('meta[name=editor-build]').getAttribute("content"),build);
 assert.equal(await page.locator('script[type=module]').getAttribute("src"),"assets/"+build+"/app.js");
 await page.locator("#page-deliver").click();
 await page.locator("#out-backend").selectOption("webcodecs");
 assert.equal(await page.locator("#out-format option[value=mp4]").isDisabled(),false);
 await page.locator("#out-format").selectOption("mp4");
 for(const codec of ["h264","hevc","av1"]){
   assert.equal(await page.locator("#out-codec option[value="+codec+"]").isDisabled(),false);
   await page.locator("#out-codec").selectOption(codec);
   assert.equal(await page.locator("#out-codec").inputValue(),codec);
 }
 assert.equal(await page.locator("#out-format option[value=mov]").isDisabled(),true);
 await page.locator("#out-backend").selectOption("ffmpeg");
 assert.equal(await page.locator("#out-format option[value=mov]").isDisabled(),false);
 await page.screenshot({path:"web-workspace-packaged-export.png"});
 const before=await page.evaluate(()=>JSON.stringify(window.editorTest.getProject()));
 await page.locator("#out-name").fill("unchanged-name");
 await page.locator("#out-range").selectOption("custom");await page.locator("#out-in").fill("1");await page.locator("#out-out").fill("2");
 await page.locator("#out-profile").selectOption("mp4-vertical");await page.locator("#out-profile-apply").click();
 assert.equal(await page.locator("#out-format").inputValue(),"mp4");
 assert.equal(await page.locator("#out-codec").inputValue(),"h264");
 assert.equal(await page.locator("#out-width").inputValue(),"1080");
 assert.equal(await page.locator("#out-height").inputValue(),"1920");
 assert.equal(await page.locator("#out-name").inputValue(),"unchanged-name");
 assert.equal(await page.locator("#out-in").inputValue(),"1");
 assert.equal(await page.locator("#out-out").inputValue(),"2");
 assert.ok((await page.locator("#out-estimate").textContent()).includes("Black bars"));
 assert.ok((await page.locator("#out-estimate").textContent()).includes("Estimated file size"));
 await page.locator("#out-bitrate").fill("16");
 await page.locator("#out-profile-name").fill("My vertical export");
 await page.locator("#out-profile-save").click();
 await page.waitForFunction(()=>document.getElementById("out-profile-status").textContent.startsWith("Saved locally:"));
 const custom=await page.locator("#out-profile").inputValue();
 assert.equal(await page.evaluate(()=>JSON.stringify(window.editorTest.getProject())),before);
 await page.reload();await page.waitForSelector('body[data-ready="true"]',{timeout:60000});
 await page.locator("#page-deliver").click();
 await page.locator("#out-profile").selectOption(custom);await page.locator("#out-profile-apply").click();
 assert.equal(await page.locator("#out-bitrate").inputValue(),"16");
 assert.equal(await page.locator("#out-height").inputValue(),"1920");
 assert.equal(await page.locator("#out-range").inputValue(),"entire");
 await page.locator("#out-profile-delete").click();
 await page.waitForFunction(()=>document.getElementById("out-profile-status").textContent==="Saved preset deleted.");
 assert.equal(await page.locator("#out-profile option").filter({hasText:"My vertical export"}).count(),0);
 await page.screenshot({path:"web-workspace-delivery-presets.png"});
 console.log("Packaged versioned module graph and MP4/AVC/HEVC controls passed");
}finally{await browser.close();}
