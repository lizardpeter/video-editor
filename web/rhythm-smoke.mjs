import {chromium} from "playwright";
import assert from "node:assert/strict";
import {fileURLToPath} from "node:url";
const browser=await chromium.launch({headless:true,args:["--disable-gpu"],executablePath:process.env.CHROMIUM_PATH});
const errors=[];
try {
  const page=await browser.newPage({viewport:{width:1440,height:900}});
  page.setDefaultTimeout(12000);
  page.on("pageerror",e=>errors.push(e.message));
  await page.goto((process.env.TEST_ORIGIN??"http://127.0.0.1:8080")+"/web/tools.html");
  await page.waitForSelector('body[data-ready="true"]');
  await page.selectOption("#mode","cpu");
  await page.setInputFiles("#open",fileURLToPath(new URL("../examples/surface-pin.json",import.meta.url)));
  await page.waitForFunction(()=>window.editorTest.getProject().assets.panel);
  await page.locator('[data-clip-id="panel"]').click();
  await page.locator("#inspect summary").filter({hasText:"Rhythm"}).click();
  const press=name=>page.getByRole("button",{name,exact:true}).click();
  await press("Add marker");
  await press("Animate hits");
  const project=()=>page.evaluate(()=>window.editorTest.getProject());
  assert.equal((await project()).clips.at(-1).scale_x.layers.length,1);
  await page.click("#undo");
  assert.equal((await project()).clips.at(-1).scale_x.layers,undefined);
  await press("Clear markers");
  assert.equal((await project()).markers,undefined);
  await page.getByRole("tab",{name:"Media",exact:true}).click();
 const buffer=Buffer.alloc(44+48000*2*2);
 buffer.write("RIFF",0);buffer.writeUInt32LE(buffer.length-8,4);buffer.write("WAVEfmt ",8);buffer.writeUInt32LE(16,16);buffer.writeUInt16LE(1,20);buffer.writeUInt16LE(2,22);buffer.writeUInt32LE(48000,24);buffer.writeUInt32LE(192000,28);buffer.writeUInt16LE(4,32);buffer.writeUInt16LE(16,34);buffer.write("data",36);buffer.writeUInt32LE(buffer.length-44,40);
  for(const i of [4800,16800,36000]){
    for(let k=0;k<220;k++){buffer.writeInt16LE(12000,44+(i+k)*4);buffer.writeInt16LE(12000,46+(i+k)*4);}
  }
  await page.locator("#import").setInputFiles({name:"hits.wav",mimeType:"audio/wav",buffer});
  const asset=page.locator(".asset").filter({hasText:"hits.wav"});
  await asset.getByRole("button",{name:"Insert",exact:true}).click();
  await page.locator('[data-clip-id="panel"]').click();
  const summary=page.locator("#inspect summary").filter({hasText:"Rhythm"});
  if(!(await page.locator(".rhythm").isVisible()))await summary.click();
  await press("Analyze mix");
  await press("Add hits");
  assert.deepEqual((await project()).markers.map(m=>m.tick),[24000,84000,180000]);
  await press("Animate hits");
  assert.equal((await project()).clips.find(c=>c.id==="panel").scale_x.layers[0].keys.length,9);
  await page.locator("#inspect summary").filter({hasText:"Effects • Motion"}).click();
  await page.getByLabel("Source effect",{exact:true}).selectOption("ripple");
  await press("Add effect");
  assert.equal((await project()).version,3);
  await page.evaluate(async()=>{const e=window.editorTest;await e.deliveryFrame({width:320,height:180,start:0,end:720000,fpsNum:30,fpsDen:1},"fit",2)});
  await press("Set key");
  await page.locator("#inspect details").filter({hasText:"Effects • Motion"}).getByRole("button",{name:"Remove",exact:true}).click();
  assert.equal((await project()).version,2);
  assert.deepEqual(errors,[]);
  console.log("Detected three timed accents, edited markers, added and undid a motion layer");
} finally {await browser.close();}
