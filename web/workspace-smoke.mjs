import {chromium} from "playwright";
import assert from "node:assert/strict";
const browser=await chromium.launch({headless:true,args:["--disable-gpu"]});
try{
 const page=await browser.newPage({viewport:{width:1440,height:900},deviceScaleFactor:1});page.on("pageerror",e=>console.error(e));page.on("console",m=>{if(m.type()==="warning"||m.type()==="error")console.log(m.type()+": "+m.text());});
 await page.goto("http://127.0.0.1:8080/web/tools.html");await page.waitForSelector('body[data-ready="true"]');await page.selectOption("#mode","cpu");await page.waitForFunction(()=>window.editorTest.compositor.mode==="cpu");
 const img=await page.evaluate(()=>{const c=document.createElement("canvas");c.width=640;c.height=360;const x=c.getContext("2d");const g=x.createLinearGradient(0,0,640,360);g.addColorStop(0,"#254a61");g.addColorStop(1,"#673b6d");x.fillStyle=g;x.fillRect(0,0,640,360);x.fillStyle="#d9b47e";x.beginPath();x.arc(468,125,73,0,Math.PI*2);x.fill();x.fillStyle="white";x.font="bold 54px sans-serif";x.fillText("CREATE.",42,170);x.font="19px sans-serif";x.fillText("YOUR NEXT STORY",45,203);return c.toDataURL().split(",")[1];});
 await page.locator("#import").setInputFiles({name:"opening-card.png",mimeType:"image/png",buffer:Buffer.from(img,"base64")});
 await page.locator(".asset-preview img").waitFor();await page.locator("#assets .asset").first().getByRole("button",{name:"Source",exact:true}).click();await page.locator("#source-panel").waitFor();
 await page.locator("#source-in").fill("1");await page.locator("#source-out").fill("3");await page.getByRole("button",{name:"Insert range",exact:true}).click();
 await page.waitForFunction(()=>window.editorTest.getProject().clips.length===1);let p=await page.evaluate(()=>window.editorTest.getProject());assert.equal(p.clips[0].source_in,240000);assert.equal(p.clips[0].duration,480000);
 await page.locator("#source-toggle").click();await page.locator("#timeline .clip").first().click();
 const pos=page.locator('[data-property="x"]');await pos.fill("20");await pos.press("Enter");await page.waitForFunction(()=>window.editorTest.getProject().clips[0].x.default===20);
 await page.getByRole("button",{name:"Toggle Position X keyframe",exact:true}).click();await page.waitForFunction(()=>window.editorTest.getProject().clips[0].x.keys.length===1);
 const keyTime=page.getByRole("spinbutton",{name:"Key time in seconds",exact:true}).first();await keyTime.fill("0.125");await keyTime.press("Enter");await page.waitForFunction(()=>window.editorTest.getProject().clips[0].x.keys[0].tick===30000);
 await page.locator("#next-frame").click();await page.waitForFunction(()=>document.getElementById("scrub").value==="1");
 await page.locator("#timeline-zoom").evaluate(e=>{e.value=2;e.dispatchEvent(new Event("input",{bubbles:true}));});assert.ok(await page.locator("#timeline").evaluate(e=>e.scrollWidth>e.clientWidth));
 await page.locator("#fit-timeline").click();
 await page.getByRole("button",{name:"Video visible track 0",exact:true}).click();await page.waitForFunction(()=>window.editorTest.getProject().tracks["0"].visible===false);
 await page.waitForFunction(()=>{const c=document.getElementById("view");return c.getContext("2d").getImageData(c.width/2,c.height/2,1,1).data.slice(0,3).every(v=>v===0);});
 await page.getByRole("button",{name:"Video visible track 0",exact:true}).click();
 await page.getByRole("button",{name:"Lock track track 0",exact:true}).click();await page.waitForFunction(()=>window.editorTest.getProject().tracks["0"].locked===true);
 assert.equal(await page.locator("#delete-tool").isDisabled(),true);
 await page.getByRole("button",{name:"Lock track track 0",exact:true}).click();
 // Insert an actual short stereo tone and assert a real waveform is drawn.
 const pcm=Buffer.alloc(44+48000*4);pcm.write("RIFF",0);pcm.writeUInt32LE(pcm.length-8,4);pcm.write("WAVEfmt ",8);pcm.writeUInt32LE(16,16);pcm.writeUInt16LE(1,20);pcm.writeUInt16LE(2,22);pcm.writeUInt32LE(48000,24);pcm.writeUInt32LE(192000,28);pcm.writeUInt16LE(4,32);pcm.writeUInt16LE(16,34);pcm.write("data",36);pcm.writeUInt32LE(pcm.length-44,40);for(let i=0;i<48000;i++){const v=Math.round(18000*Math.sin(i*2*Math.PI*440/48000));pcm.writeInt16LE(v,44+i*4);pcm.writeInt16LE(v,46+i*4);}
 await page.locator("#import").setInputFiles({name:"tone.wav",mimeType:"audio/wav",buffer:pcm});const tone=page.locator("#assets .asset").filter({hasText:"tone.wav"});await tone.getByRole("button",{name:"Insert",exact:true}).click();
 await page.locator(".clip[data-kind=audio] canvas.clip-waveform").waitFor();
 await page.locator("#first-frame").click();await page.locator("#timeline .clip[data-kind=image]").click();
 await page.screenshot({path:"web-workspace-edit.png"});
 await page.locator("#page-color").click();await page.locator("#scopes-panel").waitFor();await page.waitForFunction(()=>{const c=document.getElementById("scope-view");return c.getContext("2d").getImageData(0,0,c.width,c.height).data.some((v,i)=>i%4===1&&v>120);});
 await page.selectOption("#scope-mode","parade");await page.waitForFunction(()=>document.getElementById("scope-view").width===384);
 await page.screenshot({path:"web-workspace-color.png"});
 await page.locator("#page-deliver").click();await page.locator("#deliver-settings").waitFor();assert.ok((await page.locator("#delivery-summary").textContent()).includes("1280 × 720"));
 const beforeDelivery=await page.evaluate(()=>JSON.stringify(window.editorTest.getProject()));
 await page.locator("#out-size").selectOption("custom");await page.locator("#out-width").fill("320");await page.locator("#out-height").fill("320");
 await page.locator("#out-fps").selectOption("24/1");await page.locator("#out-range").selectOption("custom");
 await page.locator("#out-in").fill("0.25");await page.locator("#out-out").fill("0.75");
 const delivery=await page.evaluate(()=>window.editorTest.deliveryPlan());
 assert.deepEqual(delivery,{width:320,height:320,fpsNum:24,fpsDen:1,start:60000,end:180000,frames:12,audioStart:12000,audioEnd:36000});
 await page.locator("#out-format").selectOption("webm");
 await page.locator("#out-audio").uncheck();await page.locator("#out-accel").selectOption("cpu");
 await page.locator("#deliver-video").click();
 await page.locator("#export-result[open]").waitFor({timeout:90000});
 await page.waitForFunction(()=>document.getElementById("export-result-video").readyState>=1);
 const url=await page.locator("#export-result-download").getAttribute("href");
 // Reproduce the old one-second URL expiry: close and reopen the result
 // after that deadline, and verify the original blob remains readable.
 await page.waitForTimeout(1600);
 await page.locator("#export-result-close").click();await page.locator("#last-export").click();
 assert.equal(await page.locator("#export-result-open").getAttribute("href"),url);
 const preview=await page.evaluate(async()=>{const v=document.getElementById("export-result-video");await v.play();v.pause();return {w:v.videoWidth,h:v.videoHeight,bytes:(await (await fetch(v.src)).blob()).size};});
 assert.equal(preview.w,320);assert.equal(preview.h,320);assert.ok(preview.bytes>0);
 const download=page.waitForEvent("download",{timeout:90000});await page.locator("#export-result-download").click();const delivered=await download;
 assert.equal(delivered.suggestedFilename(),"output.webm");
 const stream=await delivered.createReadStream();const chunks=[];for await(const chunk of stream)chunks.push(chunk);
 const meta=await page.evaluate(async bytes=>{const v=document.createElement("video");const url=URL.createObjectURL(new Blob([new Uint8Array(bytes)],{type:"video/webm"}));try{const ready=new Promise((resolve,reject)=>{v.onloadedmetadata=resolve;v.onerror=()=>reject(Error("Delivery decode failed"));});v.src=url;await ready;return {w:v.videoWidth,h:v.videoHeight,duration:v.duration};}finally{URL.revokeObjectURL(url);}},Array.from(Buffer.concat(chunks)));
 assert.equal(meta.w,320);assert.equal(meta.h,320);assert.ok(Math.abs(meta.duration-0.5)<0.04);
 assert.equal(await page.evaluate(()=>JSON.stringify(window.editorTest.getProject())),beforeDelivery);
 await page.locator("#export-result-close").click();
 await page.setViewportSize({width:390,height:844});await page.locator("#page-edit").click();assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth+1));await page.screenshot({path:"web-workspace-mobile.png",fullPage:true});
 console.log("Workspace: source range, direct keyframe edits, transport, timeline zoom, track controls, true PCM waveform, scopes and mobile layout passed");
}finally{await browser.close();}
