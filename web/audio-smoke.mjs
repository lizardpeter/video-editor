import { chromium } from "playwright";
import assert from "node:assert/strict";
const browser=await chromium.launch({headless:true,args:["--disable-gpu"]});
try{
 const page=await browser.newPage();await page.goto("http://127.0.0.1:8080/web/");
 await page.waitForSelector('body[data-ready="true"]',{timeout:60000});
 const buffer=Buffer.alloc(44+48000*2*2);
 buffer.write("RIFF",0);buffer.writeUInt32LE(buffer.length-8,4);buffer.write("WAVEfmt ",8);buffer.writeUInt32LE(16,16);buffer.writeUInt16LE(1,20);buffer.writeUInt16LE(2,22);buffer.writeUInt32LE(48000,24);buffer.writeUInt32LE(192000,28);buffer.writeUInt16LE(4,32);buffer.writeUInt16LE(16,34);buffer.write("data",36);buffer.writeUInt32LE(buffer.length-44,40);
 for(let i=0;i<48000;i++){buffer.writeInt16LE(8192,44+i*4);buffer.writeInt16LE(-8192,46+i*4);}
 await page.locator("#import").setInputFiles({name:"tone.wav",mimeType:"audio/wav",buffer});
 await page.getByRole("button",{name:"Insert",exact:true}).click();
 await page.evaluate(()=>{const e=window.editorTest,c=e.getProject().clips[0];e.apply([{op:"move_clip",id:c.id,start:120000,track:0},{op:"set_gain",id:c.id,gain:0.5},{op:"set_duration",duration:480000}]);});
 const result=await page.evaluate(async()=>{const pcm=await window.editorTest.mixAudio();return {length:pcm.length,before:pcm[47998],left:pcm[48000],right:pcm[48001],after:pcm[144000]};});
 assert.equal(result.length,192000);assert.equal(result.before,0);assert.ok(Math.abs(result.left-0.125)<0.00001);assert.ok(Math.abs(result.right+0.125)<0.00001);assert.equal(result.after,0);
 const download=page.waitForEvent("download");await page.getByRole("button",{name:"Export WAV",exact:true}).click();const file=await download;await file.saveAs("web-audio.wav");
 console.log("Browser WAV import, shared trim/gain/delay mixer and export passed");
}finally{await browser.close();}
