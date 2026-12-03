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
 console.log("Packaged versioned module graph and MP4/AVC/HEVC controls passed");
}finally{await browser.close();}
