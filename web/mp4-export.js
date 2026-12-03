// Encoded packets only. This path uses WebCodecs, not FFmpeg or Workers.
export async function encodeAac(pcm,bitrate,signal){
 if(typeof AudioEncoder==="undefined"||typeof AudioData==="undefined")throw Error("AAC WebCodecs unavailable; select local FFmpeg or disable audio");
 if(!(pcm instanceof Float32Array)||!pcm.length||pcm.length%2||!Number.isInteger(bitrate)||bitrate<32000||bitrate>320000)throw Error("Invalid AAC settings");
 const config={codec:"mp4a.40.2",sampleRate:48000,numberOfChannels:2,bitrate};
 const support=await AudioEncoder.isConfigSupported(config);
 if(!support.supported)throw Error("AAC encoding unavailable on this device; select local FFmpeg or disable audio");
 const packets=[];let failure=null,bytes=0;
 const encoder=new AudioEncoder({error:e=>{failure=e;},output:(chunk,metadata)=>{
   if(failure)return;
   bytes+=chunk.byteLength;if(bytes>128*1024*1024){failure=Error("Encoded AAC exceeds memory limit");return;}
   packets.push({chunk,metadata});
 }});
 try{
   encoder.configure(support.config);
   const total=pcm.length/2;
   for(let pos=0;pos<total;pos+=1024){
     signal?.throwIfAborted();if(failure)throw failure;
     const n=Math.min(1024,total-pos),data=pcm.subarray(pos*2,(pos+n)*2);
     const input=new AudioData({format:"f32",sampleRate:48000,numberOfFrames:n,numberOfChannels:2,timestamp:Math.round(pos*1000000/48000),data});
     try{encoder.encode(input);}finally{input.close();}
     while(encoder.encodeQueueSize>16){signal?.throwIfAborted();if(failure)throw failure;await new Promise(r=>setTimeout(r,10));}
   }
   await encoder.flush();signal?.throwIfAborted();if(failure)throw failure;
   if(!packets.length||!packets.some(p=>p.metadata?.decoderConfig?.description))throw Error("AAC encoder did not supply decoder configuration");
   return packets;
 }finally{if(encoder.state!=="closed")encoder.close();}
}
export async function muxMP4(video,{codec,audio,signal}){
 const {Output,Mp4OutputFormat,BufferTarget,EncodedVideoPacketSource,EncodedAudioPacketSource,EncodedPacket}=await import("./mp4-mux.js");
 const family=codec.startsWith("avc1")?"avc":codec.startsWith("hvc1")?"hevc":codec.startsWith("av01")?"av1":null;
 if(!family||!video.length||video[0].chunk.type!=="key")throw Error("Invalid MP4 video stream");
 const target=new BufferTarget();
 const output=new Output({format:new Mp4OutputFormat({fastStart:"in-memory"}),target});
 const v=new EncodedVideoPacketSource(family);output.addVideoTrack(v);
 const a=audio?new EncodedAudioPacketSource("aac"):null;if(a)output.addAudioTrack(a);
 await output.start();
 try{
   // Preserve encoder decode order; timestamps remain presentation timestamps.
   const add=async(source,packets)=>{for(const {chunk,metadata} of packets){signal?.throwIfAborted();await source.add(EncodedPacket.fromEncodedChunk(chunk),metadata);}source.close();};
   await Promise.all([add(v,video),a?add(a,audio):Promise.resolve()]);
   await output.finalize();signal?.throwIfAborted();
   if(!target.buffer)throw Error("MP4 muxer produced no output");
   return new Blob([target.buffer],{type:"video/mp4"});
 }catch(e){try{await output.cancel();}catch{}throw e;}
}
