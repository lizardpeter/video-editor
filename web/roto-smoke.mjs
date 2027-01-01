import {chromium} from "playwright";
import assert from "node:assert/strict";
import {consistent,followPoint,paint,replaceFrame} from "./rotoscope.js";

const old={start:1,end:12,alpha:"A"},mid={start:3,end:9,alpha:"B"};
assert.deepEqual(replaceFrame([old],mid),[{...old,end:3},mid,{...old,start:9}]);
const w=128,h=96,mask=new Uint8Array(w*h);
paint(mask,w,h,{value:255,radius:3,points:[{x:12,y:40},{x:55,y:40}]});
assert.equal(mask[40*w+34],255);
assert.ok(consistent(mask,mask,w,h,{x:0,y:0}));
assert.ok(!consistent(mask,new Uint8Array(w*h),w,h,{x:0,y:0}));
const prev=new Uint8Array(w*h*4),next=new Uint8Array(w*h*4);
for(let j=30;j<42;j++)for(let i=32;i<44;i++){
  const k=(j*w+i)*4;
  prev.fill(255,k,k+3);next.fill(255,k+16,k+19);
}
assert.deepEqual(followPoint(prev,next,w,h,{x:38,y:36}),{x:42,y:36});

const browser=await chromium.launch({headless:true,executablePath:process.env.CHROMIUM_PATH,args:["--disable-gpu"]});
const errors=[];
try{
  const page=await browser.newPage({viewport:{width:1280,height:900}});
  page.setDefaultTimeout(30000);
  page.on("pageerror",e=>errors.push(e.message));
  await page.goto((process.env.TEST_ORIGIN??"http://127.0.0.1:8080")+"/web/tools.html");
  await page.waitForSelector('body[data-ready="true"]');
  await page.selectOption("#mode","cpu");
  const open=p=>page.setInputFiles("#open",{name:"mask.json",mimeType:"application/json",buffer:Buffer.from(JSON.stringify(p))});
  const project=()=>page.evaluate(()=>window.editorTest.getProject());
  const p={version:1,width:160,height:160,duration:48000,fps:{num:30,den:1},transparent:true,
    assets:{a:{path:"Disc",kind:"image",duration:48000,generator:{width:160,height:160,shape:"ellipse",color_a:[255,78,0,255]}}},
    clips:[{id:"disc",asset:"a",start:0,source_in:0,duration:48000,track:0}]};
  await open(p);
  const panel=page.locator("dialog.roto"),canvas=panel.locator("canvas");
  const button=name=>page.getByRole("button",{name,exact:true});
  async function click(x,y){
    const box=await canvas.boundingBox();
    await canvas.click({position:{x:x*box.width,y:y*box.height}});
  }
  await page.locator('[data-clip-id="disc"]').click();
  await page.locator("#inspect summary").filter({hasText:"Rotoscope"}).click();
  await button("Open rotoscope").click();
  await panel.getByText(/Click inside/).waitFor();
  await panel.getByLabel("Frame",{exact:true}).fill("2");
  await button("Go").click();
  await panel.getByText(/Click inside/).waitFor();
  await click(.5,.5);
  await panel.getByText(/Refine with/).waitFor();
  await button("Paint out").click();
  await click(.48,.48);
  await button("Undo stroke").click();
  await button("Paint in").click();
  await click(.25,.5);
  await button("Paint out").click();
  await click(.55,.55);
  await panel.getByLabel("Steps").fill("2");
  await button("Track backward").click();
  await panel.getByText("3 masked",{exact:false}).waitFor();
  await panel.getByText(/Tracked 2/).waitFor();
  await panel.getByLabel("Steps").fill("5");
  await button("Track forward").click();
  await panel.getByText(/Tracked 5/).waitFor();
  await panel.getByLabel("Mask view").selectOption("Matte");
  await panel.getByLabel("Invert").check();
  await panel.getByLabel("Invert").uncheck();
  await button("Apply masks").click();
  const result=await project(),copy=result.clips.find(c=>c.track===2);
  assert.equal(result.version,4);
  assert.equal(copy.gain,0);assert.equal(copy.roto.frames.length,6);
  assert.equal(result.clips[0].roto,undefined);
  await page.click("#undo");
  assert.equal((await project()).clips.length,1);
  await page.click("#redo");
  assert.deepEqual((await project()).clips,result.clips);
  result.clips=[copy];
  await open(result);
  await page.locator('[data-clip-id="'+copy.id+'"]').waitFor();
  await page.waitForFunction(()=>window.editorTest.getProject().clips.length===1);
  const pixels=await page.evaluate(async()=>{
    const values=[];
    for(const f of [0,2,5]){
      const data=await window.editorTest.deliveryFrame({width:160,height:160,start:0,end:48000,fpsNum:30,fpsDen:1},"fit",f);
      values.push([data[(80*160+40)*4+3],data[(88*160+88)*4+3]]);
    }
    return values;
  });
  assert.deepEqual(pixels,[[255,0],[255,0],[255,0]]);
  assert.deepEqual(errors,[]);
  console.log("Rotoscope selection, paint, correction propagation, both directions, undo, reopen and delivery passed.");
}finally{await browser.close()}
