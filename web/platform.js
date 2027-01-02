// Browser file handles, audio device, decoded frames and encoded downloads.
// Editor state, widgets, timing decisions and commands live in Rust.
import {exportVideo} from "./export.js";
import {audio_peaks} from "./pkg/video_editor.js";

function packed(w,h,rgba){
  const data=new Uint8Array(8+rgba.length),view=new DataView(data.buffer);
  view.setUint32(0,w,true);view.setUint32(4,h,true);data.set(rgba,8);
  return data;
}
function dispose(src){
  src?.animation?.close();
  if(src?.url)URL.revokeObjectURL(src.url);
}
export function installHost(api){
  const {media,audio,download,model,library}=api;
  const queue=[],staged=new Map(),presets=[];
  let generation=0,clock=null,playing=0,pending=false,dirty=false;
  let wake;
  window.editorSetWake=callback=>{
    wake=callback;
    window.editorReady?.();
    if(queue.length)wake();
  };
  function enqueue(event){
    queue.push(event);
    wake?.();
  }
  function report(error){enqueue({action:"error",message:String(error)});}
  function save(name,raw){download(new Blob([raw],{type:"application/json"}),name);}
  async function ingest(files,relink=null){
    const version=generation;
    for(const file of files){
      let key;
      try{
        if(file.name.toLowerCase().endsWith(".json")&&!relink){
          if(dirty&&!confirm("Discard changes and open another project?"))return;
          const project=await file.text();
          if(generation===version)enqueue({action:"open",project,name:file.name});
          return;
        }
        const detected=await api.imageType(file);
        const kind=detected?.animated?"video":detected||file.type.startsWith("image/")?"image":file.type.startsWith("audio/")?"audio":"video";
        const id=relink??"asset-"+crypto.randomUUID();
        key="import-"+crypto.randomUUID();
        const el=await api.bind(key,file,kind);
        const record=media.get(key);
        const duration=kind==="image"?1200000:record.animation?.durationTicks??Math.round(el.duration*240000);
        let has_audio=kind==="audio";
        if(kind==="video"&&!record.animation){
          try{await audio.decode(file);has_audio=true;}catch{}
        }
        if(generation!==version){dispose(record);return;}
        staged.set(id,record);
        enqueue({action:"import",id,relink:!!relink,asset:{path:file.name,kind,duration,has_audio}});
      }catch(e){report(e);}
      finally{if(key)media.delete(key);}
    }
  }
  function choose(project,id){
    const input=document.createElement("input");
    input.type="file";input.multiple=!project&&!id;
    input.accept=project?".json":"video/*,audio/*,image/*,.jxl";
    input.onchange=()=>ingest([...input.files],id);
    input.click();
  }
  // GPUI receives pointer events. File bytes stay with the browser decoders.
  for(const type of ["dragover","drop"])window.addEventListener(type,e=>{
    if(!e.dataTransfer?.types.includes("Files"))return;
    e.preventDefault();e.stopImmediatePropagation();
    if(type==="drop")ingest([...e.dataTransfer.files]);
  },true);
  async function source([id,tick]){
    if(!media.has(id))throw Error("Relink the original media to paint.");
    const {src_width:w,src_height:h,rgba}=await api.read(media.get(id),tick);
    return packed(w,h,rgba);
  }
  async function preview([frame,mode,,,size]){
    const {width,height,rgba}=await api.frame(frame,mode,null,size);
    return packed(width,height,rgba);
  }
  const audible=p=>p.clips.some(c=>c.streams!=="video" && p.assets[c.asset].has_audio && c.gain!==0);
  async function exportMP4([,mode,marked,name]){
    const p=model(),span=marked?p.timeline_range:{start:0,end:p.duration};
    if(p.transparent)throw Error("Use More tools for transparent delivery.");
    const range={audioStart:Math.ceil(span.start/5),audioEnd:Math.ceil(span.end/5)};
    const frames=Math.ceil((span.end-span.start)*p.fps.num/(240000*p.fps.den));
    const pcm=audible(p)?await api.mix(range):null;
    const result=await exportVideo({width:p.width,height:p.height,fpsNum:p.fps.num,fpsDen:p.fps.den,
      frames,format:"mp4",mode,pcm,render:async f=>(await api.frame(f,mode,span)).rgba});
    download(result.blob,name.replace(/\.mp4$/i,"")+".mp4");
  }
  function stop(){playing++;pending=false;clock=null;audio.stop();}
  function play([frame,id,end]){
    const p=model(),asset=id?p.assets[id]:null;
    if(id?!(asset?.has_audio||asset?.kind==="audio"):!audible(p))return false;
    const version=++playing;pending=true;
    audio.resume().then(()=>id?audio.decode(media.get(id).file):api.mix()).then(pcm=>{
      if(version!==playing)return;
      pending=false;
      const samples=f=>Math.ceil(Math.floor(f*240000*p.fps.den/p.fps.num)/5);
      const take=end==null?pcm:pcm.subarray(0,samples(end)*2);
      clock=audio.play(take,samples(frame)/48000,()=>{clock=null;});
    }).catch(e=>{if(version===playing){stop();report(e);}});
    return true;
  }
  let initial=true;
  window.editorHost=(op,payload)=>{
    if(op==="sync"){api.sync(payload);dirty=!initial;initial=false;return;}
    const args=JSON.parse(payload);
    switch(op){
      case "draft":return api.draft();
      case "fonts":return JSON.stringify([...api.fontMetadata.values()]);
      case "font":return api.fonts.get(args);
      case "presets":return JSON.stringify(presets);
      case "preset":presets.push(JSON.parse(args[1]));save(...args);return;
      case "open":return choose(true,null);
      case "pick":return choose(false,args);
      case "event":return queue.length?JSON.stringify(queue.shift()):"";
      case "accept":{
        const [id,ok]=args,record=staged.get(id);
        if(ok){dispose(media.get(id));media.set(id,record);}else dispose(record);
        staged.delete(id);return;
      }
      case "reset":
        generation++;initial=true;queue.length=0;
        media.forEach(dispose);media.clear();staged.forEach(dispose);staged.clear();
        return api.reset();
      case "peaks":return (async()=>{
        const pcm=await audio.decode(media.get(args).file);
        return [pcm.length/2,audio_peaks(pcm,16384)];
      })();
      case "source":return source(args);
      case "preview":return preview(args);
      case "export":return exportMP4(args).catch(e=>Promise.reject(String(e)));
      case "save":save(args,api.draft());dirty=false;return;
      case "play":return play(args);
      case "clock":return pending?-1:clock?Math.floor(clock()*model().fps.num/model().fps.den):-2;
      case "stop":return stop();
      case "tools":
        if(!library){report("Save your project before opening browser tools. Local storage unavailable.");return;}
        if(media.size&&!confirm("Browser tools will reopen the draft. Relink local media there to preview."))return;
        api.save().then(()=>{location.href="tools.html";}).catch(report);return;
    }
  };
}
