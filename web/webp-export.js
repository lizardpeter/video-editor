import {WebpAnimationWriter} from "./pkg/video_editor.js";
export async function exportWebp({width,height,fpsNum,fpsDen,frames,render,pcm=null,signal,progress=()=>{}}){
 if(pcm)throw Error("Animated WebP cannot contain audio");
 if(!Number.isSafeInteger(frames)||frames<1||frames>10000)throw Error("WebP animation limited to 10000 frames");
 const w=new WebpAnimationWriter(width,height,fpsNum,fpsDen);
 try{
   for(let f=0;f<frames;f++){signal?.throwIfAborted();w.add(await render(f));progress({phase:"Encoding lossless WebP",frame:f+1,frames});if(f%4===0)await new Promise(r=>setTimeout(r,0));}
   signal?.throwIfAborted();return {blob:new Blob([w.finish()],{type:"image/webp"}),extension:"webp",codec:"VP8L lossless",preference:"software",frames};
 }finally{w.free();}
}
