import {muxWebM} from "./webm.js";
import {encodeOpus} from "./opus.js";
import {encodeAac,muxMP4} from "./mp4-export.js";
// Codec levels include conservative candidates for common HD and UHD dimensions.
function candidates(format,choice){
 const choices=format==="mp4"?{h264:["avc1.640034","avc1.4d0034","avc1.420034","avc1.42001f"],hevc:["hvc1.1.6.L153.B0","hvc1.1.6.L120.B0"],av1:["av01.0.13M.08","av01.0.08M.08"]}:{vp8:["vp8"],vp9:["vp09.00.51.08"],av1:["av01.0.13M.08","av01.0.08M.08"]};
 if(choice==="auto")return format==="mp4"?[...choices.h264,...choices.hevc,...choices.av1]:[...choices.vp8,...choices.vp9];
 return choices[choice]??[];
}
function configuration(codec,width,height,fps,bitrate,hardwareAcceleration,latencyMode,bitrateMode){
 return {codec,width,height,framerate:fps,bitrate,hardwareAcceleration,latencyMode,bitrateMode,...(codec.startsWith("avc1")?{avc:{format:"avc"}}:codec.startsWith("hvc1")?{hevc:{format:"hevc"}}:{})};
}
export async function probeOutput({format="webm",width,height,fpsNum,fpsDen,bitrate=null,mode="auto",latencyMode="quality",bitrateMode="variable",audioBitrate=192000}){
 const fps=fpsNum/fpsDen;bitrate??=Math.max(250000,Math.min(60000000,Math.round(width*height*fps*0.12)));
 const choices=format==="mp4"?["h264","hevc","av1"]:["vp8","vp9","av1"];
 const video={};
 for(const choice of choices){video[choice]=false;if(typeof VideoEncoder==="undefined")continue;
   for(const codec of candidates(format,choice)){try{if((await VideoEncoder.isConfigSupported(configuration(codec,width,height,fps,bitrate,mode==="cpu"?"prefer-software":"no-preference",latencyMode,bitrateMode))).supported){video[choice]=true;break;}}catch{}}
 }
 let audio=false;try{audio=(await AudioEncoder.isConfigSupported({codec:format==="mp4"?"mp4a.40.2":"opus",sampleRate:48000,numberOfChannels:2,bitrate:audioBitrate})).supported;}catch{}
 return {video,audio};
}
// Reject any silent resolution substitution by the device encoder.
export function assertOutputSize(actual,width,height,where="Encoder"){
 if(actual.width!==width||actual.height!==height)throw Error(where+" returned "+actual.width+" × "+actual.height+" instead of requested "+width+" × "+height);
}
// Verify a decoded keyframe's visible dimensions. Coded H.264 sizes may
// include macroblock padding; visible size is the intended raster.
async function verifyEncodedSize(chunk,decoderConfig,width,height,signal){
 if(!decoderConfig)throw Error("Encoder did not provide decoder configuration for resolution verification");
 const dw=decoderConfig.displayAspectWidth,dh=decoderConfig.displayAspectHeight;
 if(dw&&dh&&Math.abs(dw/dh-width/height)>0.002)throw Error("Encoder changed display aspect ratio");
 if(typeof VideoDecoder==="undefined")throw Error("Cannot verify encoded resolution on this device");
 const support=await VideoDecoder.isConfigSupported(decoderConfig);
 if(!support.supported)throw Error("Device cannot decode the requested output for resolution verification");
 let visible=null,failure=null;
 const decoder=new VideoDecoder({output:f=>{try{visible={width:f.visibleRect.width,height:f.visibleRect.height};}finally{f.close();}},error:e=>{failure=e;}});
 try{
   signal?.throwIfAborted();decoder.configure(support.config);decoder.decode(chunk);await decoder.flush();
   signal?.throwIfAborted();if(failure)throw failure;
   if(!visible)throw Error("No decoded keyframe for resolution verification");
   assertOutputSize(visible,width,height,"Decoded video");
 }finally{if(decoder.state!=="closed")decoder.close();}
}
// Explicit frame clock, bounded encoder queue, real codec probing, software retry.
export async function exportVideo({width,height,fpsNum,fpsDen,frames,render,progress=()=>{},signal,mode="auto",pcm=null,format="webm",codecChoice="auto",bitrate:requestedBitrate=null,bitrateMode="variable",latencyMode="quality",keyframeSeconds=2,audioBitrate=192000}){
 if(typeof VideoEncoder==="undefined"||typeof VideoFrame==="undefined")throw Error("WebCodecs video encoding unavailable on this browser; use native export");
 if(!Number.isSafeInteger(frames)||frames<1||frames>1000000)throw Error("Invalid export frame count");
 const fps=fpsNum/fpsDen,durationUs=Math.round(frames*1000000*fpsDen/fpsNum);
 const bitrate=requestedBitrate??Math.max(250000,Math.min(60000000,Math.round(width*height*fps*0.12)));
 if(!["webm","mp4"].includes(format)||!candidates(format,codecChoice).length||!["constant","variable"].includes(bitrateMode)||!["quality","realtime"].includes(latencyMode)||!Number.isFinite(keyframeSeconds)||keyframeSeconds<0.1||keyframeSeconds>60||!Number.isInteger(bitrate)||bitrate<100000||bitrate>200000000)throw Error("Invalid WebCodecs export settings");
 const preferences=mode==="cpu"?["prefer-software"]:["prefer-hardware","prefer-software","no-preference"];
 const audio=pcm?(format==="mp4"?await encodeAac(pcm,audioBitrate,signal):await encodeOpus(pcm,signal,audioBitrate)):null;
 const errors=[];
 for(const codec of candidates(format,codecChoice)){
   for(const hardwareAcceleration of preferences){
     signal?.throwIfAborted();
     const config=configuration(codec,width,height,fps,bitrate,hardwareAcceleration,latencyMode,bitrateMode);
     let supported;
     try{supported=await VideoEncoder.isConfigSupported(config);}catch(e){errors.push(String(e));continue;}
     if(!supported.supported)continue;
     try{assertOutputSize(supported.config,width,height,"Supported encoder configuration");}catch(e){errors.push(String(e));continue;}
     const chunks=[];const checks=[];let decoderConfig=null,bytes=0,failure=null;
     const encoder=new VideoEncoder({output:(chunk,metadata)=>{
       if(failure)return;
       bytes+=chunk.byteLength;
       if(bytes>512*1024*1024){failure=Error("Browser export exceeds 512 MiB encoded data limit");return;}
       if(metadata?.decoderConfig)decoderConfig=metadata.decoderConfig;
       if(chunk.type==="key"&&(checks.length===0||metadata?.decoderConfig))checks.push({chunk,config:decoderConfig});
       if(format==="mp4"){chunks.push({chunk,metadata,timestamp:chunk.timestamp});return;}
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
       const timestamps=chunks.map(c=>c.timestamp);if(format==="mp4")timestamps.sort((a,b)=>a-b);
       if(timestamps.some((t,i)=>t!==Math.round(i*1000000*fpsDen/fpsNum)))throw Error("Encoder timestamp mismatch");
       if(!checks.length)throw Error("Missing keyframe for resolution verification");
       for(const check of checks)await verifyEncodedSize(check.chunk,check.config??decoderConfig,width,height,signal);
       if(format==="mp4")return {blob:await muxMP4(chunks,{codec,audio,signal}),extension:"mp4",codec,preference:hardwareAcceleration,frames};
       return {blob:muxWebM(chunks,{width,height,fpsNum,fpsDen,codec:codec==="vp8"?"V_VP8":codec.startsWith("av01")?"V_AV1":"V_VP9",durationUs,audio}),extension:"webm",codec,preference:hardwareAcceleration,frames};
     }catch(e){
       if(signal?.aborted||pipelineFailure)throw e;
       errors.push(codec+"/"+hardwareAcceleration+": "+e);
     }finally{if(encoder.state!=="closed")encoder.close();}
   }
 }
 throw Error("No working WebCodecs encoder. "+errors.join("; "));
}
