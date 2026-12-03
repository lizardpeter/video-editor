// Deterministic animated image decoding. Frame selection uses the file's
// durations rather than the wall clock of an HTMLImageElement.
import {PortableAnimation} from "./pkg/video_editor.js";
const LIMIT=128*1024*1024,MAX_FRAMES=10000,T=240000;
export async function imageType(file){
 const bytes=new Uint8Array(await file.slice(0,32).arrayBuffer()),s=(a,b)=>String.fromCharCode(...bytes.subarray(a,b));
 if(s(0,6)==="GIF87a"||s(0,6)==="GIF89a")return {type:"image/gif",animated:true};
 if(s(0,4)==="RIFF"&&s(8,12)==="WEBP")return {type:"image/webp",animated:s(12,16)==="VP8X"&&!!(bytes[20]&2)};
 if((bytes[0]===255&&bytes[1]===10)||(s(4,8)==="JXL "&&bytes[8]===13&&bytes[9]===10&&bytes[10]===135&&bytes[11]===10))return {type:"image/jxl",animated:false};
 return null;
}
export class AnimatedImage{
 static async open(file,type){
   if(typeof ImageDecoder==="undefined"||!await ImageDecoder.isTypeSupported(type))return PortableImage.open(file);
   if(file.size>LIMIT)throw Error("Animated image exceeds 128 MiB input limit");
   const decoder=new ImageDecoder({data:await file.arrayBuffer(),type,preferAnimation:true});
   try{
     await decoder.tracks.ready;
     const track=decoder.tracks.selectedTrack,count=track?.frameCount??0;
     if(!Number.isInteger(count)||count<1||count>MAX_FRAMES)throw Error("Unsupported animated image frame count");
     const ends=[];let total=0,width=0,height=0;
     for(let i=0;i<count;i++){
       const {image}=await decoder.decode({frameIndex:i,completeFramesOnly:true});
       try{
         if(i===0){width=image.displayWidth;height=image.displayHeight;}
         if(image.displayWidth!==width||image.displayHeight!==height||!width||!height||width*height>16*1024*1024)throw Error("Unsupported animated image dimensions");
         // Missing/zero frame duration is not a wall-clock animation.
         const us=image.duration??100000;
         if(!Number.isFinite(us)||us<0)throw Error("Invalid animated image duration");
         total+=Math.max(1,Math.round((us||100000)*T/1000000));
         if(!Number.isSafeInteger(total))throw Error("Animated image duration overflow");
         ends.push(total);
       }finally{image.close();}
     }
     return new AnimatedImage(decoder,ends,width,height);
   }catch(e){decoder.close();throw e;}
 }
 constructor(decoder,ends,width,height){this.decoder=decoder;this.ends=ends;this.width=width;this.height=height;this.durationTicks=ends.at(-1);this.cached=null;this.index=-1;}
 frameIndex(tick){let lo=0,hi=this.ends.length-1;while(lo<hi){const mid=(lo+hi)>>>1;if(tick<this.ends[mid])hi=mid;else lo=mid+1;}return lo;}
 async frame(tick){
   const index=this.frameIndex(tick);if(this.index===index&&this.cached)return this.cached;
   const {image}=await this.decoder.decode({frameIndex:index,completeFramesOnly:true});
   try{
     // Canvas gives the browser's normal color conversion and unpremultiplied RGBA.
     const c=document.createElement("canvas");c.width=this.width;c.height=this.height;
     const ctx=c.getContext("2d",{willReadFrequently:true});ctx.drawImage(image,0,0);
     this.cached={src_width:this.width,src_height:this.height,rgba:new Uint8Array(ctx.getImageData(0,0,this.width,this.height).data)};
     this.index=index;return this.cached;
   }finally{image.close();}
 }
 close(){this.decoder.close();this.cached=null;}
}

export class PortableImage{
 static async open(file){
   if(file.size>LIMIT)throw Error("Animated image exceeds 128 MiB input limit");
   return new PortableImage(new PortableAnimation(new Uint8Array(await file.arrayBuffer())));
 }
 constructor(inner){this.inner=inner;this.durationTicks=inner.duration_ticks();this.width=inner.width();this.height=inner.height();}
 async frame(tick){return {src_width:this.width,src_height:this.height,rgba:this.inner.rgba(Math.max(0,Math.round(tick)))};}
 close(){this.inner?.free();this.inner=null;}
}
