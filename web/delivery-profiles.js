// Reusable delivery profiles intentionally exclude filenames and timeline ranges.
export const defaults=Object.freeze({size:"project",fit:"fit",colorRange:"auto",width:1920,height:1080,rate:"project",backend:"webcodecs",format:"mp4",codec:"h264",bitrate:0,rateMode:"variable",latency:"quality",accel:"auto",keyframe:2,crf:18,preset:"fast",audioBitrate:192,audio:true});
const make=(id,name,fields)=>({id,name,settings:{...defaults,...fields}});
export const builtins=Object.freeze([
 make("match","Match project · H.264 MP4",{}),
 make("mp4-hd","MP4 H.264 · 1080p", {size:"1080p",format:"mp4",codec:"h264",bitrate:12}),
 make("mp4-vertical","MP4 H.264 · vertical 1080p",{size:"vertical1080",format:"mp4",codec:"h264",bitrate:12}),
 make("mp4-uhd","MP4 HEVC · 4K",{size:"4k",format:"mp4",codec:"hevc",bitrate:40}),
 make("webm-av1","WebM AV1 · 1080p",{size:"1080p",format:"webm",codec:"av1",bitrate:8}),
 make("webm-match","Match project · automatic WebM",{format:"webm",codec:"auto"}),
 make("software-mp4","FFmpeg H.264 · match project",{backend:"ffmpeg",format:"mp4"}),
 make("prores","FFmpeg ProRes · match project",{backend:"ffmpeg",format:"mov"}),
 make("prores-alpha","ProRes 4444 · alpha",{backend:"ffmpeg",format:"mov4444"}),
 make("animated-gif","Animated GIF · silent",{backend:"ffmpeg",format:"gif",audio:false}),
 make("animated-webp","Animated WebP · lossless alpha",{backend:"portable",format:"webp",audio:false,codec:"auto"})
]);
const enums={colorRange:["auto","limited","full"],fit:["fit","fill"],size:["project","720p","1080p","1440p","4k","vertical1080","square1080","custom"],rate:["project","24000/1001","24/1","25/1","30000/1001","30/1","50/1","60000/1001","60/1","120/1"],backend:["webcodecs","ffmpeg","portable"],format:["webm","mp4","mov","mov4444","webm-alpha","gif","webp"],codec:["auto","h264","hevc","av1","vp8","vp9"],rateMode:["variable","constant"],latency:["quality","realtime"],accel:["auto","cpu"],preset:["ultrafast","veryfast","fast","medium","slow"]};
const bounds={width:[2,16384],height:[2,16384],bitrate:[0,200],keyframe:[.1,60],crf:[0,51],audioBitrate:[32,320]};
export function validateProfile(input){
 if(!input||typeof input!=="object")throw Error("Invalid delivery profile");
 const out={};
 for(const [key,values] of Object.entries(enums)){const value=key==="fit"?(input[key]??"fit"):key==="colorRange"?(input[key]??"auto"):input[key];if(!values.includes(value))throw Error("Invalid profile "+key);out[key]=value;}
 for(const [key,[lo,hi]] of Object.entries(bounds)){const n=input[key];if(typeof n!=="number"||!Number.isFinite(n)||n<lo||n>hi)throw Error("Invalid profile "+key);out[key]=n;}
 if(!Number.isInteger(out.width)||!Number.isInteger(out.height)||out.width%2||out.height%2||out.width*out.height>16777216)throw Error("Invalid profile dimensions");
 if(!Number.isInteger(out.crf)||!Number.isInteger(out.audioBitrate)||(out.bitrate>0&&out.bitrate<.1))throw Error("Invalid profile encoding settings");
 if(typeof input.audio!=="boolean")throw Error("Invalid profile audio");out.audio=input.audio;
 if(out.backend==="ffmpeg"&&["webm","webm-alpha"].includes(out.format))throw Error("Software VP9 disabled; use native alpha or WebCodecs opaque WebM");
 if(out.backend==="webcodecs"&&out.colorRange!=="auto")throw Error("Explicit color range requires FFmpeg");
 if(out.backend==="webcodecs"&&(!["mp4","webm"].includes(out.format)||!(out.format==="mp4"?["auto","h264","hevc","av1"]:["auto","vp8","vp9","av1"]).includes(out.codec)))throw Error("Incompatible codec and container");
 if((out.backend==="portable")!==(out.format==="webp"))throw Error("WebP requires portable image encoder");
 if(["gif","webp"].includes(out.format)&&(out.audio||out.colorRange!=="auto"))throw Error("GIF requires silent automatic-range delivery");
 return out;
}
export function sanitizeProfiles(records){
 if(!Array.isArray(records))return [];
 const result=[],ids=new Set();
 for(const item of records.slice(0,64)){
   try{
     if(!item||typeof item.id!=="string"||!/^custom-[a-zA-Z0-9-]{1,80}$/.test(item.id)||ids.has(item.id)||typeof item.name!=="string"||!item.name.trim()||item.name.length>80)continue;
     result.push({id:item.id,name:item.name.trim(),settings:validateProfile(item.settings)});ids.add(item.id);
   }catch{}
 }
 return result;
}
