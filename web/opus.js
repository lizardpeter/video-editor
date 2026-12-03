// Encode the exact 48 kHz stereo mix, with explicit Opus pre-skip and tail trimming.
export async function encodeOpus(pcm,signal,bitrate=192000){
 if(typeof AudioEncoder==="undefined"||typeof AudioData==="undefined")throw Error("WebCodecs audio encoder unavailable; use WAV or native MP4 export");
 if(!(pcm instanceof Float32Array)||!pcm.length||pcm.length%2)throw Error("Invalid stereo PCM");
 if(!Number.isInteger(bitrate)||bitrate<32000||bitrate>320000)throw Error("Invalid Opus bitrate");
 const config={codec:"opus",sampleRate:48000,numberOfChannels:2,bitrate,opus:{format:"opus",frameDuration:20000,usedtx:false}};
 // Chromium supports raw Opus packets, not Ogg-formatted encoder output. WebM muxing is handled separately.
 const support=await AudioEncoder.isConfigSupported(config);
 if(!support.supported)throw Error("Opus encoding unavailable; use WAV or native MP4 export");
 let header=null,failure=null,bytes=0,firstTimestamp=null;
 const packets=[];
 const encoder=new AudioEncoder({error:e=>{failure=e;},output:(chunk,metadata)=>{
   if(metadata?.decoderConfig?.description){const desc=metadata.decoderConfig.description;const d=ArrayBuffer.isView(desc)?new Uint8Array(desc.buffer,desc.byteOffset,desc.byteLength):new Uint8Array(desc);header=d.slice();}
   bytes+=chunk.byteLength;if(bytes>128*1024*1024){failure=Error("Encoded audio exceeds memory limit");return;}
   if(chunk.duration!==null&&chunk.duration!==20000){failure=Error("Unexpected Opus packet duration");return;}
   if(firstTimestamp===null)firstTimestamp=chunk.timestamp;
   const expected=firstTimestamp+packets.length*20000;
   if(Math.abs(chunk.timestamp-expected)>1){failure=Error("Non-contiguous Opus timestamp: packet "+packets.length+", first="+firstTimestamp+", expected="+expected+", actual="+chunk.timestamp);return;}
   const data=new Uint8Array(chunk.byteLength);chunk.copyTo(data);packets.push(data);
 }});
 try{
   encoder.configure(support.config);
   const samples=pcm.length/2,step=960;
   // One extra zero packet ensures that the codec's lookahead is included.
   const padded=Math.ceil(samples/step)*step+step;
   for(let pos=0;pos<padded;pos+=step){
     signal?.throwIfAborted();if(failure)throw failure;
     const block=new Float32Array(step*2);
     block.set(pcm.subarray(pos*2,Math.min(pcm.length,(pos+step)*2)));
     const input=new AudioData({format:"f32",sampleRate:48000,numberOfFrames:step,numberOfChannels:2,timestamp:pos/48*1000,data:block});
     try{encoder.encode(input);}finally{input.close();}
     if(encoder.encodeQueueSize>16){await new Promise((resolve,reject)=>{const timer=setTimeout(()=>{encoder.removeEventListener("dequeue",done);reject(Error("Audio encoder stalled"));},30000);function done(){clearTimeout(timer);resolve();}encoder.addEventListener("dequeue",done,{once:true});});}
   }
   await encoder.flush();signal?.throwIfAborted();if(failure)throw failure;
   if(!header||header.length<19||new TextDecoder().decode(header.subarray(0,8))!=="OpusHead"||header[9]!==2)throw Error("Encoder did not supply valid stereo Opus metadata");
   const skip=new DataView(header.buffer,header.byteOffset,header.byteLength).getUint16(10,true);
   // The WebM CodecDelay carries priming. Normalize packets to the encoded sample clock.
   const primingUs=Math.round(skip*1000000/48000);
   if(firstTimestamp===null||Math.min(Math.abs(firstTimestamp),Math.abs(firstTimestamp+primingUs))>1)throw Error("Unexpected first Opus timestamp "+firstTimestamp+" (pre-skip "+skip+")");
   const count=Math.ceil((samples+skip)/step);
   if(packets.length<count)throw Error("Incomplete Opus stream");
   const tail=count*step-skip-samples;
   return {header,delayNs:Math.round(skip*1e9/48000),discardNs:Math.round(tail*1e9/48000),packets:packets.slice(0,count).map((data,i)=>({data,timestamp:i*20000,key:true,track:2}))};
 }finally{if(encoder.state!=="closed")encoder.close();}
}
