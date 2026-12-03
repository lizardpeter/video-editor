import {muxWebM} from "./webm.js";
import {encodeOpus} from "./opus.js";
// Explicit frame clock, bounded encoder queue, real codec probing, software retry.
export async function exportVideo({width,height,fpsNum,fpsDen,frames,render,progress=()=>{},signal,mode="auto",pcm=null,codecChoice="auto",bitrate:requestedBitrate=null,bitrateMode="variable",latencyMode="quality",keyframeSeconds=2,audioBitrate=192000}){
 if(typeof VideoEncoder==="undefined"||typeof VideoFrame==="undefined")throw Error("WebCodecs video encoding unavailable on this browser; use native export");
 if(!Number.isSafeInteger(frames)||frames<1||frames>1000000)throw Error("Invalid export frame count");
 const fps=fpsNum/fpsDen,durationUs=Math.round(frames*1000000*fpsDen/fpsNum);
 const bitrate=requestedBitrate??Math.max(250000,Math.min(60000000,Math.round(width*height*fps*0.12)));
 if(!["auto","vp8","vp9","av1"].includes(codecChoice)||!["constant","variable"].includes(bitrateMode)||!["quality","realtime"].includes(latencyMode)||!Number.isFinite(keyframeSeconds)||keyframeSeconds<0.1||keyframeSeconds>60||!Number.isInteger(bitrate)||bitrate<100000||bitrate>200000000)throw Error("Invalid WebCodecs export settings");
 const preferences=mode==="cpu"?["prefer-software"]:["prefer-hardware","prefer-software","no-preference"];
 const audio=pcm?await encodeOpus(pcm,signal,audioBitrate):null;
 const errors=[];
 for(const codec of (codecChoice==="auto"?["vp8","vp09.00.51.08"]: [{vp8:"vp8",vp9:"vp09.00.51.08",av1:"av01.0.13M.08"}[codecChoice]])){
   for(const hardwareAcceleration of preferences){
     signal?.throwIfAborted();
     const config={codec,width,height,framerate:fps,bitrate,hardwareAcceleration,latencyMode,bitrateMode};
     let supported;
     try{supported=await VideoEncoder.isConfigSupported(config);}catch(e){errors.push(String(e));continue;}
     if(!supported.supported)continue;
     const chunks=[];let bytes=0,failure=null;
     const encoder=new VideoEncoder({output:chunk=>{
       if(failure)return;
       bytes+=chunk.byteLength;
       if(bytes>512*1024*1024){failure=Error("Browser export exceeds 512 MiB encoded data limit");return;}
       const data=new Uint8Array(chunk.byteLength);chunk.copyTo(data);
       chunks.push({timestamp:chunk.timestamp,key:chunk.type==="key",data});
     },error:e=>{failure=e;}});
     let pipelineFailure=null;
     try{
       encoder.configure(supported.config);
       for(let i=0;i<frames;i++){
         signal?.throwIfAborted();if(failure)throw failure;
         let rgba;
         try{rgba=await render(i);}catch(e){pipelineFailure=e;throw e;}
         signal?.throwIfAborted();
         if(rgba.byteLength!==width*height*4)throw Error("Invalid rendered frame length");
         const timestamp=Math.round(i*1000000*fpsDen/fpsNum),next=Math.round((i+1)*1000000*fpsDen/fpsNum);
         const frame=new VideoFrame(rgba,{format:"RGBA",codedWidth:width,codedHeight:height,timestamp,duration:next-timestamp});
         try{encoder.encode(frame,{keyFrame:i===0||i%Math.max(1,Math.round(fps*keyframeSeconds))===0});}finally{frame.close();}
         if(encoder.encodeQueueSize>=4)await encoder.flush();
         progress({frame:i+1,frames,codec,preference:hardwareAcceleration});
       }
       await encoder.flush();if(failure)throw failure;
       if(chunks.length!==frames)throw Error("Encoder dropped frames: "+chunks.length+"/"+frames);
       const timestamps=chunks.map(c=>c.timestamp);
       if(timestamps.some((t,i)=>t!==Math.round(i*1000000*fpsDen/fpsNum)))throw Error("Encoder timestamp mismatch");
       return {blob:muxWebM(chunks,{width,height,fpsNum,fpsDen,codec:codec==="vp8"?"V_VP8":codec.startsWith("av01")?"V_AV1":"V_VP9",durationUs,audio}),extension:"webm",codec,preference:hardwareAcceleration,frames};
     }catch(e){
       if(signal?.aborted||pipelineFailure)throw e;
       errors.push(codec+"/"+hardwareAcceleration+": "+e);
     }finally{if(encoder.state!=="closed")encoder.close();}
   }
 }
 throw Error("No working WebCodecs encoder. "+errors.join("; "));
}
