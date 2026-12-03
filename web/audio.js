// Read-only local media decoding; shared Rust sample clock/mixing via WASM.
import {MasterAudioProcessor} from "./pkg/video_editor.js";
const RATE=48000,BLOCK=4096,MAX_BYTES=128*1024*1024;
export class BrowserAudio {
  constructor(){this.cache=new WeakMap();this.context=null;this.source=null;this.generation=0;}
  async decode(file){
    if(this.cache.has(file))return this.cache.get(file);
    const promise=(async()=>{
      if(file.size>MAX_BYTES)throw Error("Audio source exceeds browser decode limit");
      const ctx=new OfflineAudioContext(2,1,RATE);
      const buffer=await ctx.decodeAudioData(await file.arrayBuffer());
      if(buffer.length*8>MAX_BYTES)throw Error("Decoded source exceeds browser audio memory limit");
      const left=buffer.getChannelData(0),right=buffer.numberOfChannels>1?buffer.getChannelData(1):left;
      if(buffer.numberOfChannels>2)throw Error("Multichannel audio requires native export");
      const pcm=new Float32Array(buffer.length*2);
      for(let i=0;i<buffer.length;i++){pcm[i*2]=left[i];pcm[i*2+1]=right[i];}
      return pcm;
    })();
    this.cache.set(file,promise);
    try{return await promise;}catch(e){this.cache.delete(file);throw e;}
  }
  async mix(engine,project,media,progress=()=>{},signal,range=null,headroom=false){
    const first=range?.audioStart??0,last=range?.audioEnd??Math.ceil(project.duration/5),total=last-first;
    if(!Number.isSafeInteger(first)||!Number.isSafeInteger(last)||first<0||last>Math.ceil(project.duration/5)||last<=first||last>0xffffffff)throw Error("Invalid audio export range");
    if(!Number.isSafeInteger(total)||total<1||total*8>MAX_BYTES)throw Error("Browser mix exceeds 128 MiB PCM limit; use native export");
    const effects=project.master_audio,active=!!(effects?.eq?.some(b=>b.gain_db!==0)||effects?.compressor?.enabled||effects?.limiter?.enabled),mixStart=active?0:first;
    const sources=new Map();let sourceBytes=0;const audible=new Set(JSON.parse(engine.audible_tracks()));
    for(const clip of project.clips){
      const asset=project.assets[clip.asset];
      if(!audible.has(clip.track)||clip.gain===0||asset.kind==="image"||(!asset.has_audio&&asset.kind!=="audio"))continue;
      if(clip.start+clip.duration<=mixStart*5||clip.start>=last*5)continue;
      if(sources.has(clip.asset))continue;
      signal?.throwIfAborted();
      const file=media.get(clip.asset)?.file;
      if(!file)throw Error("Relink audio source "+asset.path);
      const decoded=await this.decode(file);signal?.throwIfAborted();sourceBytes+=decoded.byteLength;if(sourceBytes>MAX_BYTES)throw Error("Combined decoded audio exceeds browser memory budget; use native export");sources.set(clip.asset,decoded);
    }
    const out=new Float32Array(total*2);
    const processor=active?new MasterAudioProcessor(JSON.stringify(effects)):null;
    try{for(let at=mixStart;at<last;){
      signal?.throwIfAborted();
      const frames=Math.min(BLOCK,last-at),spans=JSON.parse(engine.audio_plan(at,frames));
      const pieces=spans.map(s=>{
        const pcm=sources.get(s.asset);
        if(!pcm)throw Error("Missing decoded audio");
        return pcm.subarray(s.source_sample*2,(s.source_sample+s.frames)*2);
      });
      const lengths=Uint32Array.from(pieces,p=>p.length),samples=lengths.reduce((a,b)=>a+b,0);if(samples*4>MAX_BYTES)throw Error("Overlapping audio exceeds browser block memory budget");const input=new Float32Array(samples);let pos=0;
      for(const piece of pieces){input.set(piece,pos);pos+=piece.length;}
      const block=processor?processor.process(engine.mix_audio_raw(at,frames,input,lengths),headroom):headroom?engine.mix_audio_float(at,frames,input,lengths):engine.mix_audio(at,frames,input,lengths);
      const left=Math.max(at,first);if(left<at+frames)out.set(block.subarray((left-at)*2),(left-first)*2);
      if((at-mixStart)%(BLOCK*16)===0){progress(at-mixStart,last-mixStart);await new Promise(r=>setTimeout(r,0));}at+=frames;
    }}finally{processor?.free();}
    progress(total,total);return out;
  }
  async resume(){
    if(!this.context||this.context.state==="closed")this.context=new AudioContext();
    await this.context.resume();return this.context;
  }
  stop(){this.generation++;if(this.source){try{this.source.stop();}catch{}this.source.disconnect();this.source=null;}}
  play(pcm,offset,onEnd){
    const ctx=this.context;if(!ctx||ctx.state!=="running")throw Error("Audio device unavailable");
    this.stop();const token=this.generation;
    const b=ctx.createBuffer(2,pcm.length/2,RATE);
    const l=b.getChannelData(0),r=b.getChannelData(1);
    for(let i=0;i<l.length;i++){l[i]=pcm[i*2];r[i]=pcm[i*2+1];}
    const source=ctx.createBufferSource();source.buffer=b;source.connect(ctx.destination);
    const start=ctx.currentTime+0.05,from=Math.min(Math.max(0,offset),b.duration);
    this.source=source;source.onended=()=>{if(token===this.generation){this.source=null;source.disconnect();onEnd?.();}};
    source.start(start,from);
    return ()=>from+Math.max(0,ctx.currentTime-start);
  }
}
export function wav(pcm){
  if(pcm.length%2||pcm.byteLength>0xffffffff-36)throw Error("Invalid WAV size");
  const data=new ArrayBuffer(44+pcm.byteLength),v=new DataView(data);
  const str=(at,s)=>{for(let i=0;i<s.length;i++)v.setUint8(at+i,s.charCodeAt(i));};
  str(0,"RIFF");v.setUint32(4,36+pcm.byteLength,true);str(8,"WAVEfmt ");v.setUint32(16,16,true);
  v.setUint16(20,3,true);v.setUint16(22,2,true);v.setUint32(24,RATE,true);v.setUint32(28,RATE*8,true);v.setUint16(32,8,true);v.setUint16(34,32,true);str(36,"data");v.setUint32(40,pcm.byteLength,true);
  for(let i=0;i<pcm.length;i++)v.setFloat32(44+i*4,pcm[i],true);
  return new Blob([data],{type:"audio/wav"});
}
