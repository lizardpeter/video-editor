// Exercise the shipping canvas, including real pointer input and a download.
import {chromium} from "playwright";
import assert from "node:assert/strict";
import fs from "node:fs/promises";
import {inflateSync} from "node:zlib";
const browser=await chromium.launch({headless:true,executablePath:process.env.CHROMIUM_PATH,
  args:["--enable-unsafe-swiftshader","--use-gl=angle","--use-angle=swiftshader"]});
const errors=[];
try {
  const page=await browser.newPage({viewport:{width:1380,height:850},deviceScaleFactor:1,colorScheme:"light"});
  page.on("pageerror",e=>errors.push(e.message));
  page.setDefaultTimeout(15000);
  await page.goto((process.env.TEST_ORIGIN??"http://127.0.0.1:8080")+(process.env.EDITOR_ENTRY??"/web/"));
  await page.waitForSelector('body[data-ready="true"]',{timeout:60000});
  assert.equal(await page.locator("#editor").count(),1);
  const click=async(x,y)=>{await page.mouse.click(x,y,{delay:100});await page.waitForTimeout(350);};
  const snapshot=async n=>{if(process.env.P)await page.screenshot({path:process.env.P+"/"+n+".png"});};
  const project=()=>page.evaluate(()=>JSON.parse(window.editorHost("draft","null")));
  const waitFor=async condition=>page.waitForFunction(condition);
  const pick=async(x,y,file)=>{
    const chooser=page.waitForEvent("filechooser");
    await click(x,y);await (await chooser).setFiles(file);
  };
  const png=await page.evaluate(()=>{
    const canvas=document.createElement("canvas");canvas.width=320;canvas.height=180;
    const ctx=canvas.getContext("2d");ctx.fillStyle="#173959";ctx.fillRect(0,0,320,180);
    ctx.fillStyle="orange";ctx.fillRect(115,50,90,80);
    return canvas.toDataURL().split(",")[1];
  });
  await page.waitForTimeout(800);await snapshot("initial");
  await pick(118,180,{name:"subject.png",mimeType:"image/png",buffer:Buffer.from(png,"base64")});
  await waitFor(()=>Object.keys(JSON.parse(window.editorHost("draft","null")).assets).length===1);
  assert.deepEqual((await project()).fps,{num:60,den:1});
  await page.waitForTimeout(500);await snapshot("imported");
  await click(85,310); // Preview first source independently of the program.
  await page.waitForTimeout(700);await snapshot("source");
  assert.equal((await project()).clips.length,0);
  await page.keyboard.press("Enter");
  await waitFor(()=>JSON.parse(window.editorHost("draft","null")).clips.length===1);
  await page.waitForTimeout(800);await snapshot("inserted");
  await click(1180,212);
  await page.waitForTimeout(650);await snapshot("studio");
  // The canvas is centered between 105 px of tools and the 32 px footer.
  await page.mouse.move(580,461);await page.mouse.down();
  await page.mouse.move(795,461,{steps:10});await page.mouse.up();
  await page.waitForTimeout(450);await snapshot("painted");
  await click(1321,22);
  await waitFor(()=>JSON.parse(window.editorHost("draft","null")).clips.length===2);
  const p=await project(),fg=p.clips.find(c=>c.roto);
  assert.equal(fg.gain,0);assert.equal(fg.roto.frames.length,1);
  const raw=inflateSync(Buffer.from(fg.roto.frames[0].alpha,"hex"));
  assert.equal(raw.length,320*180);
  assert.equal(raw[90*320+160],255);assert.equal(raw[0],0);
  await page.waitForTimeout(700);
  // A draft with a tracked foreground must still use the original mask on save.
  await page.evaluate(()=>{
    const original=window.editorHost;
    window.editorHost=(op,payload)=>{
      const result=original(op,payload);
      if(op==="preview")return result.then(data=>{
        window.maskDraftBytes=data.length;
        return data;
      });
      return result;
    };
  });
  await page.keyboard.press("q");
  await waitFor(()=>window.maskDraftBytes===960*540*4+8);
  const download=page.waitForEvent("download");
  await click(1170,32);
  const saved=await fs.readFile(await (await download).path());
  assert.deepEqual(JSON.parse(saved),p);
  await click(1052,34);
  await waitFor(()=>JSON.parse(window.editorHost("draft","null")).clips.length===1);
  await click(1091,34);
  await waitFor(()=>JSON.parse(window.editorHost("draft","null")).clips.length===2);
  assert.deepEqual(await project(),p);
  await click(1052,34);
  await waitFor(()=>JSON.parse(window.editorHost("draft","null")).clips.length===1);
  page.on("dialog",dialog=>dialog.accept());
  await pick(1305,34,{name:"saved.json",mimeType:"application/json",buffer:saved});
  await waitFor(()=>JSON.parse(window.editorHost("draft","null")).clips.length===2);
  assert.deepEqual(await project(),p);
  // The desktop example has integer track IDs serialized as JSON object keys.
  // Observe the real preview bridge so the test distinguishes a cache hit
  // from an extra render of exactly the same image.
  await page.evaluate(()=>{
    const host=window.editorHost;
    window.previewFrames=[];
    window.previewSizes=[];
    window.editorHost=(op,payload)=>{
      if(op==="preview"){
        window.previewFrames.push(JSON.parse(payload)[0]);
        return host(op,payload).then(data=>{
          const view=new DataView(data.buffer,data.byteOffset,8);
          window.previewSizes.push([view.getUint32(0,true),view.getUint32(4,true)]);
          return data;
        });
      }
      return host(op,payload);
    };
  });
  const studio=await fs.readFile(new URL("../examples/studio-motion.json",import.meta.url));
  await pick(1305,34,{name:"studio-motion.json",mimeType:"application/json",buffer:studio});
  await waitFor(()=>JSON.parse(window.editorHost("draft","null")).clips.length===5);
  const opened=await project();
  assert.equal(opened.tracks["3"].name,"Headline");
  assert.equal(opened.width,960);
  assert.equal(opened.fps.num,30);
  // Exercise shared timeline commands on the native multitrack sample.
  const key=async code=>{await page.keyboard.press(code);await page.waitForTimeout(225);};
  await page.waitForTimeout(500);await click(136,663); // Lock the highest track without selecting a clip.
  await waitFor(()=>JSON.parse(window.editorHost("draft","null")).tracks["4"].locked);
  await click(136,663);
  await waitFor(()=>!JSON.parse(window.editorHost("draft","null")).tracks["4"].locked);
  await click(474,703);
  await click(773,612); // Halfway through 4 seconds at 30 fps.
  await key("m");
  await waitFor(()=>JSON.parse(window.editorHost("draft","null")).markers?.length===1);
  assert.equal((await project()).markers[0].tick,480000);
  await key("i");await key("ArrowRight");await key("o");
  await waitFor(()=>JSON.parse(window.editorHost("draft","null")).timeline_range?.end===496000);
  assert.equal((await project()).timeline_range.start,480000);
  await key("g");await key("f");await snapshot("focus");await key("Escape");await key("g");
  await key("ArrowLeft");
  await key("=");await click(773,612);await key("m");
  await waitFor(()=>!(JSON.parse(window.editorHost("draft","null")).markers?.length));
  await key("0");await key("b");
  await waitFor(()=>JSON.parse(window.editorHost("draft","null")).clips.length===6);
  await click(330,702);await key("Shift+Delete");
  await waitFor(()=>JSON.parse(window.editorHost("draft","null")).clips.length===5);
  const afterRipple=await project();
  const shifted=afterRipple.clips.find(c=>c.track===3);
  assert.equal(shifted.start,0);assert.equal(shifted.duration,480000);
  await key("Control+z");await key("Control+z");
  await waitFor(()=>JSON.parse(window.editorHost("draft","null")).clips.length===5);
  assert.deepEqual((await project()).clips,opened.clips);
  await snapshot("timeline");
  await key("Alt+x");
  await key("Home");await key("i");await click(250,610);await key("o");
  await waitFor(()=>JSON.parse(window.editorHost("draft","null")).timeline_range?.end===56000);
  await page.evaluate(()=>{window.previewFrames=[]});
  await key("Shift+r");
  // Frames 0 and 6 may already be in the cache from navigation.
  await page.waitForFunction(()=>[1,2,3,4,5].every(f=>window.previewFrames.includes(f)),null,{timeout:90000});
  await page.waitForTimeout(1100);
  const rendered=await page.evaluate(()=>window.previewFrames.slice());
  await key("Home");await key("ArrowRight");await key("Shift+Space");
  await page.waitForTimeout(900);
  assert.deepEqual(await page.evaluate(()=>window.previewFrames),rendered);
  await click(400,703);await key("b");
  await waitFor(()=>JSON.parse(window.editorHost("draft","null")).clips.length===6);
  await page.waitForFunction(n=>window.previewFrames.length>n,rendered.length);
  await click(205,702);await key("t");await key(",");
  await waitFor(()=>JSON.parse(window.editorHost("draft","null")).clips.find(c=>c.track===3).duration===40000);
  await key("Control+z");await key("Control+z");
  await waitFor(()=>JSON.parse(window.editorHost("draft","null")).clips.length===5);
  assert.deepEqual((await project()).clips,opened.clips);
  // Read actual frame headers and require a fresh render even at the same tick.
  for(const size of [[480,270],[240,136],[960,540]]){
    const count=await page.evaluate(()=>window.previewSizes.length);
    await key("q");
    await page.waitForFunction(([n,w,h])=>window.previewSizes.length>n&&
      window.previewSizes.at(-1)[0]===w&&window.previewSizes.at(-1)[1]===h,[count,...size]);
    const draft=await project();
    assert.equal(draft.width,960);assert.equal(draft.height,540);
    assert.deepEqual(draft.clips,opened.clips);
  }
  assert.deepEqual(errors,[]);
  console.log("Source selection, mask painting, undo, save, track controls, ranges, ripple editing, preview caching, roll and preview resolution passed.");
} finally {await browser.close();}
