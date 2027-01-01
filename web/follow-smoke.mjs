import {chromium} from "playwright";
import assert from "node:assert/strict";
import {fileURLToPath} from "node:url";
const browser=await chromium.launch({headless:true,args:["--disable-gpu"],executablePath:process.env.CHROMIUM_PATH});
const errors=[];
try {
  const page=await browser.newPage({viewport:{width:1440,height:900}});
  page.setDefaultTimeout(15000);
  page.on("pageerror",e=>errors.push(e.message));
  await page.goto((process.env.TEST_ORIGIN??"http://127.0.0.1:8080")+"/web/tools.html");
  await page.waitForSelector('body[data-ready="true"]');
  await page.selectOption("#mode","cpu");
  async function load(name){
    await page.setInputFiles("#open",fileURLToPath(new URL("../examples/"+name+".json",import.meta.url)));
    await page.locator('[data-clip-id="dot"]').click();
    await page.locator("#inspect summary").filter({hasText:"Track •"}).click();
  }
  await load("follow");
  const box=page.locator(".track-box");
  const panel=box.locator("..");
  const button=name=>panel.getByRole("button",{name,exact:true});
  await button("Load frame").click();
  await panel.getByText(/Frame 0 ·/).waitFor();
  async function drag(l,t,r,b){
    await box.scrollIntoViewIfNeeded();
    const {x,y,width:w,height:h}=await box.boundingBox();
    await page.mouse.move(x+l*w,y+t*h);
    await page.mouse.down();
    await page.mouse.move(x+r*w,y+b*h,{steps:8});
    await page.mouse.up();
  }
  await drag(.12,.35,.28,.65);
  await panel.getByLabel("Frames",{exact:true}).fill("60");
  await button("Track forward").click();
  await panel.getByText(/60 of 60/).waitFor();
  await button("View last match").click();
  await button("Apply track").click();
  const clips=()=>page.evaluate(()=>window.editorTest.getProject().clips);
  const matte=(await clips()).find(c=>c.track===2);
  assert.equal(matte.mask.kind,"ellipse");
  const keys=matte.mask.left.layers[0].keys;
  assert.equal(keys.length,60);
  assert.ok(Math.abs(keys.at(-1).value-keys[0].value-.6)<.012);
  await page.evaluate(async()=>{const e=window.editorTest;for(const f of [0,29,59])
    await e.deliveryFrame({width:480,height:270,start:0,end:480000,fpsNum:30,fpsDen:1},"fit",f)});
  await page.click("#undo");
  assert.equal((await clips()).length,2);
  await page.reload();
  await page.waitForSelector('body[data-ready="true"]');
  await page.selectOption("#mode","cpu");
  await load("recovery");
  await button("Load frame").click();
  await panel.getByText(/Frame 0 ·/).waitFor();
  await drag(.12,.35,.28,.65);
  await panel.getByLabel("Frames",{exact:true}).fill("60");
  await panel.getByLabel("Retry frames").fill("3");
  await panel.getByLabel("Inspect frame").fill("45");
  await button("Inspect").click();
  await panel.getByText(/Frame 45 ·/).waitFor();
  await drag(.553,.15,.763,.55);
  await button("Remove 45").waitFor();
  await button("Track forward").click();
  await panel.getByText(/57 of 60 frames tracked. 3 estimated/).waitFor();
  await button("Inspect").click();
  await panel.getByText(/Frame 24 · Estimated/).waitFor();
  assert.ok(await button("Apply track").isDisabled());
  await button("Return to start").click();
  await button("Apply track").click();
  const mask=(await clips()).find(c=>c.track===2).mask;
  const width=i=>mask.right.layers[0].keys[i].value-mask.left.layers[0].keys[i].value;
  assert.ok(Math.abs(width(45)-.21)<.01);
  assert.ok(Math.abs(width(59)-width(45))<1e-6);
  assert.ok(Math.abs(width(15)-(width(0)*2+width(45))/3)<1e-6);
  await page.click("#undo");
  assert.equal((await clips()).length,2);
  assert.deepEqual(errors,[]);
  console.log("Tracked 60 frames, recovered after a three-frame loss, resized, rendered and undid.");
} finally {await browser.close()}
