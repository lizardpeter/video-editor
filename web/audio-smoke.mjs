import { chromium } from "playwright";
import assert from "node:assert/strict";
const browser=await chromium.launch({headless:true,args:["--disable-gpu"]});
try{
 const page=await browser.newPage();await page.goto("http://127.0.0.1:8080/web/tools.html");
 await page.waitForSelector('body[data-ready="true"]',{timeout:60000});
 const buffer=Buffer.alloc(44+48000*2*2);
 buffer.write("RIFF",0);buffer.writeUInt32LE(buffer.length-8,4);buffer.write("WAVEfmt ",8);buffer.writeUInt32LE(16,16);buffer.writeUInt16LE(1,20);buffer.writeUInt16LE(2,22);buffer.writeUInt32LE(48000,24);buffer.writeUInt32LE(192000,28);buffer.writeUInt16LE(4,32);buffer.writeUInt16LE(16,34);buffer.write("data",36);buffer.writeUInt32LE(buffer.length-44,40);
 // A real sine wave is preserved by a perceptual codec; DC test samples are not.
 for(let i=0;i<48000;i++){const v=Math.round(8192*Math.sin(2*Math.PI*440*i/48000));buffer.writeInt16LE(v,44+i*4);buffer.writeInt16LE(-v,46+i*4);}
 await page.locator("#import").setInputFiles({name:"tone.wav",mimeType:"audio/wav",buffer});
 await page.getByRole("button",{name:"Insert",exact:true}).click();
 await page.evaluate(()=>{const e=window.editorTest,c=e.getProject().clips[0];e.apply([{op:"move_clip",id:c.id,start:120000,track:0},{op:"set_gain",id:c.id,gain:0.5},{op:"set_duration",duration:480000}]);});
 const result=await page.evaluate(async()=>{const pcm=await window.editorTest.mixAudio();return {length:pcm.length,before:pcm[47998],left:pcm[48600],right:pcm[48601],after:pcm[144000]};});
 const rangeCheck=await page.evaluate(async()=>{const e=window.editorTest,whole=await e.mixAudio(),part=await e.mixAudio({audioStart:24000,audioEnd:48000});return {length:part.length,exact:part.every((v,i)=>v===whole[48000+i])};});
 assert.deepEqual(rangeCheck,{length:48000,exact:true});
 assert.equal(result.length,192000);assert.equal(result.before,0);assert.ok(Math.abs(result.left+0.125)<0.00001);assert.ok(Math.abs(result.right-0.125)<0.00001);assert.equal(result.after,0);
 const download=page.waitForEvent("download");await page.getByRole("button",{name:"Export WAV",exact:true}).click();const file=await download;await file.saveAs("web-audio.wav");
 await page.selectOption("#mode","cpu");
 await page.waitForFunction(()=>window.editorTest.compositor.mode==="cpu");
 const av=await page.evaluate(async()=>{
   const {exportVideo}=await import("./export.js");
   const pcm=await window.editorTest.mixAudio();
   const result=await exportVideo({width:160,height:90,fpsNum:30,fpsDen:1,frames:60,mode:"cpu",pcm,render:async()=>{const frame=new Uint8Array(160*90*4);for(let i=3;i<frame.length;i+=4)frame[i]=255;return frame;}});
   const bytes=await result.blob.arrayBuffer();
   const ctx=new OfflineAudioContext(2,1,48000),decoded=await ctx.decodeAudioData(bytes.slice(0));
   const mean=(a,b)=>{let s=0;const ch=decoded.getChannelData(0);for(let i=a;i<b;i++)s+=Math.abs(ch[i]);return s/(b-a);};
   return {length:decoded.length,silent:mean(4800,19200),active:mean(30000,60000),tail:mean(80000,90000)};
 });
 assert.ok(Math.abs(av.length-96000)<=960,JSON.stringify(av));
 assert.ok(av.silent<0.01&&av.active>0.05&&av.tail<0.01,JSON.stringify(av));
 // The same real decoded sine is used on the two tracks, with silent narration
 // samples simulated by a zero-volume automation curve (not gain=0, which excludes a source).
 await page.evaluate(()=>{const e=window.editorTest,p=e.getProject(),c=p.clips[0];e.apply([
   {op:"duplicate_clip",id:c.id,new_id:"voice",start:120000,track:1},
   {op:"set_curve",id:"voice",property:"volume",curve:{default:0,keys:[],layers:[]}},
   {op:"add_linked_caption",clip_id:"voice",caption:{id:"word",words:[{text:"Test",start:48000,end:96000}]}},
   {op:"set_ducking",rules:[{source_track:1,target_track:0,source:"words",reduction_db:20,attack_ticks:0,hold_ticks:0,release_ticks:0}]}
 ]);});
 const ducked=await page.evaluate(async()=>{const pcm=await window.editorTest.mixAudio();const mean=(a,b)=>{let sum=0;for(let i=a;i<b;i++)sum+=Math.abs(pcm[i*2]);return sum/(b-a);};return [mean(26400,28800),mean(34800,37200),mean(46800,49200)];});
 assert.ok(ducked[0]>0.05&&ducked[1]<ducked[0]*0.12&&ducked[2]>ducked[0]*0.9,JSON.stringify(ducked));

 // Exercise actual project DSP and a range beginning after nonzero filter history.
 const master=await page.evaluate(async()=>{
   const e=window.editorTest;
   e.apply([{op:"set_master_audio",settings:{eq:[{hz:440,q:1,gain_db:6}],compressor:{enabled:true,threshold_db:-24,ratio:3,attack_ms:1,release_ms:80,makeup_db:12},limiter:{enabled:true,ceiling_db:-12,release_ms:60}}}]);
   const full=await e.mixAudio(),part=await e.mixAudio({audioStart:35001,audioEnd:46003});
   const peak=full.reduce((m,v)=>Math.max(m,Math.abs(v)),0);
   const same=part.every((v,i)=>v===full[35001*2+i]);
   e.apply([{op:"set_master_audio",settings:{}}]);
   return {peak,same,length:part.length};
 });
 assert.equal(master.same,true);assert.equal(master.length,22004);assert.ok(master.peak<=Math.pow(10,-12/20)+1e-7&&master.peak>0.15,JSON.stringify(master));
 const trackFx=await page.evaluate(async()=>{
   const e=window.editorTest;
   const settings={eq:[{hz:440,q:1,gain_db:12}],limiter:{enabled:true,ceiling_db:-24,release_ms:60}};
   e.apply([{op:"set_track_audio",track:0,settings}]);
   const full=await e.mixAudio(),part=await e.mixAudio({audioStart:35001,audioEnd:46003});
   const peak=full.reduce((m,v)=>Math.max(m,Math.abs(v)),0),same=part.every((v,i)=>v===full[70002+i]);
   e.apply([{op:"set_track",track:0,settings:{muted:true}}]);
   const muted=await e.mixAudio();e.apply([{op:"set_track",track:0,settings:{}},{op:"set_track_audio",track:0,settings:{}}]);
   return {peak,same,muted:muted.every(v=>v===0)};
 });
 assert.equal(trackFx.same,true);assert.equal(trackFx.muted,true);
 assert.ok(trackFx.peak<=Math.pow(10,-24/20)+1e-7&&trackFx.peak>0.04,JSON.stringify(trackFx));
 // A real decoded 440 Hz tone: a high-pass filter removes the low component;
 // a gate above the source level further attenuates the track.
 const cleanup=await page.evaluate(async()=>{
   const e=window.editorTest;
   const baseline=await e.mixAudio();
   e.apply([{op:"set_track_audio",track:0,settings:{filters:{highpass_hz:4000},gate:{enabled:true,threshold_db:-10,range_db:60},deesser:{enabled:true}}}]);
   const full=await e.mixAudio(),part=await e.mixAudio({audioStart:35001,audioEnd:46003});
   const measure=x=>{let sum=0;for(let i=60000;i<68000;i++)sum+=x[i]*x[i];return Math.sqrt(sum/8000);};
   const answer={baseline:measure(baseline),processed:measure(full),same:part.every((v,i)=>v===full[70002+i])};
   e.apply([{op:"set_track_audio",track:0,settings:{}}]);return answer;
 });
 assert.ok(cleanup.baseline>0.01&&cleanup.processed<cleanup.baseline*0.02,JSON.stringify(cleanup));assert.equal(cleanup.same,true);
 const clipFx=await page.evaluate(async()=>{
   const e=window.editorTest,c=e.getProject().clips[0];e.apply([{op:"set_clip_audio",id:c.id,settings:{output_gain_db:-6,filters:{highpass_hz:80}}}]);
   const full=await e.mixAudio(),part=await e.mixAudio({audioStart:35001,audioEnd:46003});
   const peak=full.reduce((m,v)=>Math.max(m,Math.abs(v)),0),same=part.every((v,i)=>v===full[70002+i]);
   e.apply([{op:"set_clip_audio",id:c.id,settings:{}}]);return {peak,same};
 });
 assert.equal(clipFx.same,true);assert.ok(clipFx.peak>0.03&&clipFx.peak<0.08,JSON.stringify(clipFx));
 const pause=Buffer.from(buffer);pause.fill(0,44+12000*4,44+36000*4);
 await page.locator("#import").setInputFiles({name:"pause.wav",mimeType:"audio/wav",buffer:pause});
 await page.locator("#assets .asset").filter({hasText:"pause.wav"}).getByRole("button",{name:"Insert",exact:true}).click();
 const snapshot=await page.evaluate(()=>JSON.stringify(window.editorTest.getProject()));
 await page.getByText("Optional silence removal",{exact:true}).click();
 await page.getByRole("button",{name:"Analyze silence",exact:true}).click();
 await page.getByText("1 proposed cuts · 0.300 s removed",{exact:true}).waitFor();
 assert.equal(await page.evaluate(()=>JSON.stringify(window.editorTest.getProject())),snapshot);
 await page.getByRole("button",{name:"Apply reviewed silence cuts",exact:true}).click();
 const parts=await page.evaluate(()=>{const p=window.editorTest.getProject();return p.clips.filter(c=>p.assets[c.asset].path.includes("pause.wav"));});
 assert.equal(parts.length,2);
 assert.equal(parts[0].duration,84000);assert.equal(parts[1].source_in,156000);
 assert.equal(parts[1].start-parts[0].start,156000);
 console.log("Browser audio mixing, WAV and synchronized WebM audio decode passed");
}finally{await browser.close();}
