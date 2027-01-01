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
  await pick(118,151,{name:"subject.png",mimeType:"image/png",buffer:Buffer.from(png,"base64")});
  await waitFor(()=>Object.keys(JSON.parse(window.editorHost("draft","null")).assets).length===1);
  assert.deepEqual((await project()).fps,{num:60,den:1});
  await page.waitForTimeout(500);await snapshot("imported");
  // The collapsed Templates row uses the shared 28 px control height and 7 px gap.
  await click(85,287); // First media row inserts at playhead
  await waitFor(()=>JSON.parse(window.editorHost("draft","null")).clips.length===1);
  await page.waitForTimeout(800);await snapshot("inserted");
  await click(1117,178);
  await page.waitForTimeout(650);await snapshot("studio");
  await page.mouse.move(580,492);await page.mouse.down();
  await page.mouse.move(795,492,{steps:10});await page.mouse.up();
  await page.waitForTimeout(450);await snapshot("painted");
  await click(1321,22);
  await waitFor(()=>JSON.parse(window.editorHost("draft","null")).clips.length===2);
  const p=await project(),fg=p.clips.find(c=>c.roto);
  assert.equal(fg.gain,0);assert.equal(fg.roto.frames.length,1);
  const raw=inflateSync(Buffer.from(fg.roto.frames[0].alpha,"hex"));
  assert.equal(raw.length,320*180);
  assert.equal(raw[90*320+160],255);assert.equal(raw[0],0);
  await page.waitForTimeout(700);
  const download=page.waitForEvent("download");
  await click(1210,27);
  const saved=await fs.readFile(await (await download).path());
  assert.deepEqual(JSON.parse(saved),p);
  await click(1090,28);
  await waitFor(()=>JSON.parse(window.editorHost("draft","null")).clips.length===1);
  await click(1143,28);
  await waitFor(()=>JSON.parse(window.editorHost("draft","null")).clips.length===2);
  assert.deepEqual(await project(),p);
  await click(1086,28);
  await waitFor(()=>JSON.parse(window.editorHost("draft","null")).clips.length===1);
  page.on("dialog",dialog=>dialog.accept());
  await pick(1316,28,{name:"saved.json",mimeType:"application/json",buffer:saved});
  await waitFor(()=>JSON.parse(window.editorHost("draft","null")).clips.length===2);
  assert.deepEqual(await project(),p);
  assert.deepEqual(errors,[]);
  console.log("Shared workspace import, source painting, undo, redo and project download passed.");
} finally {await browser.close();}
