import assert from "node:assert/strict";
import {deliveryPlan,fitGeometry,renderFitGeometry,deliveryEstimate,defaultVideoBitrate,hasDeliveryAudio} from "./delivery.js";
import {builtins,defaults,validateProfile,sanitizeProfiles} from "./delivery-profiles.js";
const project={width:1280,height:720,fps:{num:30,den:1},duration:2400000,clips:[{start:240000,duration:240000,track:1,asset:"voice",gain:1}],assets:{voice:{kind:"audio",has_audio:true}}};
const q=deliveryPlan(project,{size:"vertical1080",range:"custom",from:1,to:2});
assert.deepEqual([q.width,q.height,q.frames],[1080,1920,30]);
assert.deepEqual(fitGeometry(1280,720,1080,1920),{x:0,y:656,width:1080,height:608});
assert.deepEqual(fitGeometry(1280,720,1080,1920,"fill"),{x:-1167,y:0,width:3413,height:1920});
assert.deepEqual(renderFitGeometry(1280,720,1080,1920,"fill"),{x:-1167,y:0,width:3414,height:1920});
assert.deepEqual(renderFitGeometry(1280,720,1080,1920),{x:0,y:656,width:1080,height:608});
assert.deepEqual(fitGeometry(1920,1080,1920,1080,"fill"),{x:0,y:0,width:1920,height:1080});
assert.throws(()=>fitGeometry(16384,2,1080,1920,"fill"),/geometry limit/);
const settings={backend:"webcodecs",format:"mp4",bitrate:12000000,audioBitrate:192000,includeAudio:true};
assert.equal(hasDeliveryAudio(project,q,settings,new Set([1])),true);
assert.equal(hasDeliveryAudio(project,q,settings,new Set()),false);
assert.equal(hasDeliveryAudio(project,deliveryPlan(project,{range:"custom",from:2,to:3}),settings,new Set([1])),false);
assert.equal(deliveryEstimate(q,settings,true).estimatedBytes,1524000);
assert.equal(deliveryEstimate(q,settings,false).estimatedBytes,1500000);
assert.equal(deliveryEstimate(q,{...settings,bitrate:null},true).videoBitrate,defaultVideoBitrate(1080,1920,30));
assert.equal(deliveryEstimate(q,{...settings,backend:"ffmpeg",bitrate:null},true).estimatedBytes,null);
assert.equal(deliveryEstimate(q,{...settings,backend:"ffmpeg",format:"mov"},true).estimatedBytes,null);
assert.equal(defaults.format,"mp4");assert.equal(defaults.codec,"h264");assert.equal(defaults.audioBitrate,192);
for(const p of builtins)assert.deepEqual(validateProfile(p.settings),p.settings);
assert.throws(()=>validateProfile({...defaults,format:"mp4",codec:"vp8"}),/Incompatible/);
assert.throws(()=>validateProfile({...defaults,width:911}),/dimensions/);
const valid={id:"custom-abc",name:"Personal",settings:{...defaults,fit:"fill"}};
assert.deepEqual(sanitizeProfiles([valid,valid,{...valid,id:"invalid"},null]),[valid]);
console.log("Delivery sizing, centered framing, estimate arithmetic and profile validation passed");

{

 // Verify front-loaded WebM Cues and actual relative cluster offsets.
 const {muxWebM}=await import("./webm.js");
 const blob=muxWebM([0,1,2].map(i=>({timestamp:i*1000000,key:true,data:Uint8Array.of(i)})),{width:16,height:16,fpsNum:1,fpsDen:1,codec:"V_VP9",durationUs:3000000});
 const data=Buffer.from(await blob.arrayBuffer());
 function elements(start,end){
   const list=[];
   function vint(at,isSize){
     assert.ok(at<end);let n=1,mask=128;
     while(!(data[at]&mask)){n++;mask>>=1;assert.ok(n<=8);}
     assert.ok(at+n<=end);
     let value=BigInt(isSize?data[at]& (mask-1):data[at]);
     for(let k=1;k<n;k++)value=(value<<8n)|BigInt(data[at+k]);
     return [Number(value),n];
   }
   while(start<end){const [id,i]=vint(start,false),[size,s]=vint(start+i,true),payload=start+i+s;assert.ok(payload+size<=end);list.push({id,start,payload,end:payload+size});start=payload+size;}
   return list;
 }
 const segment=elements(0,data.length).find(e=>e.id===0x18538067);
 const children=elements(segment.payload,segment.end);
 const cues=children.find(e=>e.id===0x1c53bb6b),clusters=children.filter(e=>e.id===0x1f43b675);
 assert.equal(clusters.length,3);assert.ok(cues.end<=clusters[0].start);
 const points=elements(cues.payload,cues.end);
 assert.equal(points.length,3);
 for(let i=0;i<points.length;i++){
   const track=elements(points[i].payload,points[i].end).find(e=>e.id===0xb7);
   const pos=elements(track.payload,track.end).find(e=>e.id===0xf1);
   assert.equal(Number(data.readBigUInt64BE(pos.payload)),clusters[i].start-segment.payload);
 }
 const seek=children.find(e=>e.id===0x114d9b74);
 for(const entry of elements(seek.payload,seek.end)){
   const fields=elements(entry.payload,entry.end),id=fields.find(e=>e.id===0x53ab),pos=fields.find(e=>e.id===0x53ac);
   const target=children.find(e=>e.start-segment.payload===Number(data.readBigUInt64BE(pos.payload)));
   assert.ok(target);assert.equal(target.id,parseInt(data.subarray(id.payload,id.end).toString("hex"),16));
 }
 console.log("WebM front metadata and cue/seek offsets passed");
}

{
 const {frameTick,formatTimecode,parseTimecode,markRange}=await import("./timeline-range.js");
 const p={...project,fps:{num:30000,den:1001},duration:2400000};
 assert.equal(frameTick(30,p),240240);
 assert.equal(formatTimecode(240240,p),"00:00:01:00");
 assert.equal(parseTimecode("00:00:01:00",p),240240);
 assert.throws(()=>parseTimecode("00:00:01:30",p),/nominal FPS/);
 assert.equal(parseTimecode(formatTimecode(p.duration,p),p),p.duration);
 const r=markRange(p,"in",240240);
 assert.deepEqual(r,{start:240240,end:p.duration});
 const q=deliveryPlan({...p,timeline_range:{start:240240,end:480480}},{range:"marked"});
 assert.equal(q.frames,30);assert.equal(q.start,240240);assert.equal(q.end,480480);
 assert.throws(()=>deliveryPlan(p,{range:"marked"}),/Invalid export/);
}
