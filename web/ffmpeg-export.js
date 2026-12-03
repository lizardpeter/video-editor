// Optional local software export. Raw staging is deliberately bounded.
import {wav} from "./audio.js";
const MAX_RAW=256*1024*1024;
export const formats={
 mp4:{extension:"mp4",type:"video/mp4",video:["-c:v","libx264","-pix_fmt","yuv420p"],audio:"aac"},
 webm:{extension:"webm",type:"video/webm",video:["-c:v","libvpx-vp9","-pix_fmt","yuv420p"],audio:"libopus"},
 mov:{extension:"mov",type:"video/quicktime",video:["-c:v","prores_ks","-profile:v","3","-pix_fmt","yuv422p10le"],audio:"pcm_s16le"}
};
export async function exportFFmpeg({width,height,fpsNum,fpsDen,frames,render,pcm=null,signal,progress=()=>{},format="mp4",quality=18,preset="fast",audioBitrate=192000,bitrate=null}){
 const f=formats[format];if(!f)throw Error("Unknown FFmpeg format");
 if(![width,height,fpsNum,fpsDen,frames].every(Number.isSafeInteger)||width<2||height<2||width%2||height%2||fpsNum<1||fpsDen<1||frames<1||frames>1000000)throw Error("Invalid FFmpeg export geometry");
 if(!Number.isInteger(quality)||quality<0||quality>51||!["ultrafast","veryfast","fast","medium","slow"].includes(preset))throw Error("Invalid FFmpeg quality or preset");
 if(!Number.isInteger(audioBitrate)||audioBitrate<32000||audioBitrate>320000)throw Error("Invalid audio bitrate");
 if(bitrate!==null&&(!Number.isInteger(bitrate)||bitrate<100000||bitrate>200000000))throw Error("Invalid video bitrate");
 const size=width*height*4*frames;
 if(!Number.isSafeInteger(size)||size>MAX_RAW)throw Error("Raw FFmpeg WASM staging exceeds 256 MiB; use WebCodecs or native export for this duration/resolution");
 signal?.throwIfAborted();
 const {FFmpeg}=await import("./ffmpeg-runtime/wrapper/index.js");
 const ff=new FFmpeg();const cancel=()=>ff.terminate();signal?.addEventListener("abort",cancel,{once:true});
 try{
   signal?.throwIfAborted();
   progress({phase:"Loading local FFmpeg"});
   await ff.load({coreURL:new URL("./ffmpeg-runtime/core/ffmpeg-core.js",import.meta.url).href,wasmURL:new URL("./ffmpeg-runtime/core/ffmpeg-core.wasm",import.meta.url).href});
   signal?.throwIfAborted();
   // Stage once; writeFile transfers the backing buffer into the worker.
   const raw=new Uint8Array(size),stride=width*height*4;
   for(let i=0;i<frames;i++){
     signal?.throwIfAborted();const rgba=await render(i);
     if(rgba.byteLength!==stride)throw Error("Invalid rendered frame length");
     raw.set(rgba,i*stride);progress({phase:"Rendering",frame:i+1,frames});
   }
   await ff.writeFile("frames.rgba",raw);
   const args=["-hide_banner","-y","-f","rawvideo","-pixel_format","rgba","-video_size",width+"x"+height,"-framerate",fpsNum+"/"+fpsDen,"-i","frames.rgba"];
   if(pcm){await ff.writeFile("mix.wav",new Uint8Array(await wav(pcm).arrayBuffer()));args.push("-i","mix.wav","-map","0:v:0","-map","1:a:0");}
   else args.push("-map","0:v:0","-an");
   args.push(...f.video);
   if(format==="mp4"){args.push("-preset",preset);if(bitrate===null)args.push("-crf",String(quality));}
   if(format==="webm"){args.push("-deadline","good","-cpu-used",preset==="slow"?"1":"4");if(bitrate===null)args.push("-crf",String(quality),"-b:v","0");}
   if(bitrate!==null&&format!=="mov")args.push("-b:v",String(bitrate));
   if(pcm){args.push("-c:a",f.audio);if(format!=="mov")args.push("-b:a",String(audioBitrate));}
   if(format==="mp4")args.push("-movflags","+faststart");
   const name="output."+f.extension;args.push(name);
   let last="";ff.on("log",({message})=>{last=message;});ff.on("progress",({progress:value})=>progress({phase:"Encoding",fraction:value}));
   signal?.throwIfAborted();const code=await ff.exec(args);
   if(code!==0)throw Error("FFmpeg encoding failed ("+code+"): "+last);
   const data=await ff.readFile(name);signal?.throwIfAborted();
   if(!(data instanceof Uint8Array)||!data.length)throw Error("Empty FFmpeg output");
   return {blob:new Blob([data],{type:f.type}),extension:f.extension,codec:f.video[1],preference:"software",frames};
 }finally{signal?.removeEventListener("abort",cancel);ff.terminate();}
}
