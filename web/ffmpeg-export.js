// Optional local software export. Raw staging is deliberately bounded.
import {wav} from "./audio.js";
import {exportOggOpus} from "./ogg-opus.js";
const MAX_RAW=256*1024*1024;
let corePromise=null,coreBusy=false;
async function acquireCore(){
 if(coreBusy)throw Error("Local FFmpeg already encoding");
 coreBusy=true;
 try{
   if(!corePromise)corePromise=(async()=>{
     const {default:createFFmpegCore}=await import("./ffmpeg-runtime/core/ffmpeg-core.js");
     const coreURL=new URL("./ffmpeg-runtime/core/ffmpeg-core.js",import.meta.url).href,wasmURL=new URL("./ffmpeg-runtime/core/ffmpeg-core.wasm",import.meta.url).href;
     return createFFmpegCore({mainScriptUrlOrBlob:coreURL+"#"+btoa(JSON.stringify({wasmURL,workerURL:""}))});
   })();
   return await corePromise;
 }catch(e){corePromise=null;coreBusy=false;throw e;}
}
function releaseCore(ff,names){
 if(!ff)return;
 try{ff.reset();for(const name of names)try{ff.FS.unlink(name);}catch{}ff.setLogger(()=>{});ff.setProgress(()=>{});}
 finally{coreBusy=false;}
}

export const formats={
 mp4:{extension:"mp4",type:"video/mp4",video:["-c:v","libx264","-pix_fmt","yuv420p"],audio:"aac"},
 webm:{extension:"webm",type:"video/webm",video:["-c:v","libvpx-vp9","-pix_fmt","yuv420p"],audio:"copy"},
 mov:{extension:"mov",type:"video/quicktime",video:["-c:v","prores_ks","-profile:v","3","-pix_fmt","yuv422p10le"],audio:"pcm_s16le"},
 mov4444:{extension:"mov",type:"video/quicktime",video:["-c:v","prores_ks","-profile:v","4","-pix_fmt","yuva444p10le","-alpha_bits","16"],audio:"pcm_f32le",alpha:true},
 "webm-alpha":{extension:"webm",type:"video/webm",video:["-c:v","libvpx-vp9","-pix_fmt","yuva420p","-auto-alt-ref","0"],audio:"copy",alpha:true},
 gif:{extension:"gif",type:"image/gif",video:["-c:v","gif","-vf","split[a][b];[a]palettegen=stats_mode=single:reserve_transparent=1[p];[b][p]paletteuse=new=1:alpha_threshold=128","-loop","0"],audio:null,alpha:true}
};
export async function exportFFmpeg({width,height,fpsNum,fpsDen,frames,render,pcm=null,signal,progress=()=>{},format="mp4",quality=18,preset="fast",audioBitrate=192000,bitrate=null,colorRange="auto",transparent=false}){
 if(format==="webm-alpha"||format==="webm")throw Error("Software VP9 WASM is disabled after a reproducible browser crash; use WebCodecs WebM for opaque video or native ProRes 4444 alpha export");
 const f=formats[format];if(!f)throw Error("Unknown FFmpeg format");
 if(!["auto","limited","full"].includes(colorRange))throw Error("Invalid output color range");
 if(transparent&&!f.alpha)throw Error("Selected container cannot preserve alpha");
 if(format==="gif"&&(pcm||colorRange!=="auto"))throw Error("GIF is silent RGB palette animation; no YUV range override");
 if(![width,height,fpsNum,fpsDen,frames].every(Number.isSafeInteger)||width<2||height<2||width%2||height%2||fpsNum<1||fpsDen<1||frames<1||frames>1000000)throw Error("Invalid FFmpeg export geometry");
 if(!Number.isInteger(quality)||quality<0||quality>51||!["ultrafast","veryfast","fast","medium","slow"].includes(preset))throw Error("Invalid FFmpeg quality or preset");
 if(!Number.isInteger(audioBitrate)||audioBitrate<32000||audioBitrate>320000)throw Error("Invalid audio bitrate");
 if(bitrate!==null&&(!Number.isInteger(bitrate)||bitrate<100000||bitrate>200000000))throw Error("Invalid video bitrate");
 const size=width*height*4*frames;
 if(!Number.isSafeInteger(size)||size>MAX_RAW)throw Error("Raw FFmpeg WASM staging exceeds 256 MiB; use WebCodecs or native export for this duration/resolution");
 signal?.throwIfAborted();
 let ff;
 try{
   signal?.throwIfAborted();
   progress({phase:"Loading local FFmpeg"});
   ff=await acquireCore();
   signal?.throwIfAborted();
   // Stage in local memory; the direct core runs synchronously during encoding.
   const raw=new Uint8Array(size),stride=width*height*4;
   for(let i=0;i<frames;i++){
     signal?.throwIfAborted();const rgba=await render(i);
     if(rgba.byteLength!==stride)throw Error("Invalid rendered frame length");
     raw.set(rgba,i*stride);progress({phase:"Rendering",frame:i+1,frames});
   }
   ff.FS.writeFile("frames.rgba",raw);
   const args=["-hide_banner","-y","-f","rawvideo","-pixel_format","rgba","-video_size",width+"x"+height,"-framerate",fpsNum+"/"+fpsDen,"-i","frames.rgba"];
   if(pcm){
     // Encode Opus through WebCodecs, not the crashing WASM libopus encoder.
     const input=f.audio==="copy"?"mix.opus":"mix.wav";
     const audioBlob=f.audio==="copy"?(await exportOggOpus({pcm,bitrate:audioBitrate,signal})).blob:wav(pcm);
     ff.FS.writeFile(input,new Uint8Array(await audioBlob.arrayBuffer()));args.push("-i",input,"-map","0:v:0","-map","1:a:0");
   }
   else args.push("-map","0:v:0","-an");
   args.push(...f.video);
   if(colorRange!=="auto"){const range=colorRange==="full"?"pc":"tv";args.push("-vf","scale=in_range=pc:out_range="+range+":out_color_matrix=bt709","-color_range",range,"-colorspace","bt709","-color_primaries","bt709","-color_trc","iec61966-2-1");}
   if(format==="mp4"){args.push("-preset",preset);if(bitrate===null)args.push("-crf",String(quality));}
   if(f.extension==="webm"){args.push("-deadline","good","-cpu-used",preset==="slow"?"1":"4");if(bitrate===null)args.push("-crf",String(quality),"-b:v","0");}
   if(bitrate!==null&&f.extension!=="mov"&&format!=="gif")args.push("-b:v",String(bitrate));
   if(pcm){args.push("-c:a",f.audio);if(f.audio==="aac")args.push("-b:a",String(audioBitrate));}
   if(["mp4","mov"].includes(f.extension))args.push("-movflags","+faststart");
   const name="output."+f.extension;args.push(name);
   let last="";ff.setLogger(({message})=>{last=message;});ff.setProgress(()=>{});
   progress({phase:"Encoding locally (page may be unresponsive)"});await new Promise(r=>setTimeout(r,50));
   signal?.throwIfAborted();ff.exec(...args);const code=ff.ret;ff.reset();
   if(code!==0)throw Error("FFmpeg encoding failed ("+code+"): "+last);
   const data=ff.FS.readFile(name);signal?.throwIfAborted();
   if(!(data instanceof Uint8Array)||!data.length)throw Error("Empty FFmpeg output");
   return {blob:new Blob([data],{type:f.type}),extension:f.extension,codec:f.video[1],preference:"software",frames};
 }finally{releaseCore(ff,["frames.rgba","mix.wav","mix.opus","output."+f.extension]);}
}


// Audio-only encoding reuses the exact 48 kHz stereo timeline mix.
// No raw video staging or Worker is involved.
export const audioFormats=Object.freeze({
 m4a:{extension:"m4a",type:"audio/mp4",codec:"aac",options:["-profile:a","aac_low","-movflags","+faststart"],lossy:true},
 mp3:{extension:"mp3",type:"audio/mpeg",codec:"libmp3lame",options:[],lossy:true},
 opus:{extension:"opus",type:"audio/ogg",codec:"libopus",options:["-f","ogg"],lossy:true},
 flac:{extension:"flac",type:"audio/flac",codec:"flac",options:["-sample_fmt","s32","-bits_per_raw_sample","24"],lossy:false}
});
export async function exportAudioFFmpeg({pcm,format="m4a",bitrate=192000,signal,progress=()=>{}}){
 if(format==="opus")return exportOggOpus({pcm,bitrate,signal,progress});
 const f=audioFormats[format];
 if(!f||!(pcm instanceof Float32Array)||!pcm.length||pcm.length%2||pcm.byteLength>128*1024*1024)throw Error("Invalid audio-only export");
 if(f.lossy&&(!Number.isInteger(bitrate)||bitrate<32000||bitrate>320000))throw Error("Invalid audio bitrate");
 signal?.throwIfAborted();
 progress({phase:"Loading local FFmpeg"});
 let ff;
 const name="mix."+f.extension;
 try{
   ff=await acquireCore();
   signal?.throwIfAborted();
   ff.FS.writeFile("mix.wav",new Uint8Array(await wav(pcm).arrayBuffer()));
   const args=["-hide_banner","-y","-i","mix.wav","-map","0:a:0","-vn","-ar","48000","-ac","2","-c:a",f.codec,...f.options];
   if(f.lossy)args.push("-b:a",String(bitrate));
   args.push(name);
   let last="";ff.setLogger(({message})=>{last=message;});ff.setProgress(()=>{});
   progress({phase:"Encoding audio locally (page may be unresponsive)"});
   await new Promise(r=>setTimeout(r,50));signal?.throwIfAborted();
   ff.exec(...args);const code=ff.ret;ff.reset();
   if(code!==0)throw Error("Audio encoding failed ("+code+"): "+last);
   const data=ff.FS.readFile(name);signal?.throwIfAborted();
   if(!(data instanceof Uint8Array)||!data.length)throw Error("Empty audio output");
   return {blob:new Blob([data],{type:f.type}),extension:f.extension,codec:f.codec};
 }finally{releaseCore(ff,["mix.wav",name]);}
}
