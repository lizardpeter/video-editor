import {frameTick,frameCount,formatTimecode,parseTimecode,markRange} from "./timeline-range.js";
import init,{start_workspace,workspace_colors,BrowserProject,BrowserAccumulator,audio_peaks,composite_cpu,composite_cpu_with_alpha,compositor_shader,font_info,bundled_fonts,bundled_font_bytes,preset_catalog,merge_presets,blend_modes,raster_options,generator_options} from "./pkg/video_editor.js";
import {BrowserCompositor} from "./compositor.js";
import {LocalLibrary} from "./storage.js";
import {exportVideo,probeOutput} from "./export.js";
import {deliveryPlan,fitGeometry,renderFitGeometry,deliveryEstimate,hasDeliveryAudio} from "./delivery.js";
import {builtins,defaults,validateProfile,sanitizeProfiles} from "./delivery-profiles.js";
import {exportFFmpeg,exportAudioFFmpeg} from "./ffmpeg-export.js";
import {exportWebp} from "./webp-export.js";
import {BrowserAudio,wav} from "./audio.js";
import {AnimatedImage,PortableImage,imageType} from "./animated-image.js";
import {AnimationPanel} from "./animation-panel.js";
import {mountGenerator} from "./generator-panel.js";
import {mountTitle} from "./title-panel.js";
import {mountTimeline,updateTimelinePlayhead} from "./timeline.js";
import {mountWorkspace} from "./workspace.js";
import {mountFollow} from "./follow.js";
import {mountRoto} from "./roto-panel.js";
import {mountShots} from "./shot-tools.js";
import {mountEffects} from "./clip-fx.js";
import {rhythmPanel,updateRhythm,clearRhythm} from "./rhythm.js";
import {mountSurface,updateSurface,clearSurface} from "./surface-panel.js";
import {mountProperties,updateProperties,section} from "./property-panel.js";
import {SourceViewer,thumbnail} from "./source-viewer.js";
import {ScopesPanel} from "./scopes-panel.js";
import {updateValueGraph} from "./value-graph.js";
const generatedCache=new Map();
let animationPanel=null,sourceViewer=null,scopesPanel=null,titleCreator=null,importing=false,workspaceMode="edit";
const audio=new BrowserAudio();let audioMix=null,audioVersion=-1,preparing=null;
const $=id=>document.getElementById(id), T=240000, media=new Map(),fonts=new Map(),bundledIds=new Set();
let exporting=null,displayedFrame=null;
const undoStack=[],redoStack=[],HISTORY_LIMIT=32*1024*1024;
let engine,comp,library=null,defaultFont=null,fontMetadata=new Map(),saveChain=Promise.resolve(),frame=0,selected=null,playing=false,epoch=0,busy=false,pending=false,modeChanging=false,projectGeneration=0;
const canvas=$("view"),ctx=canvas?.getContext("2d",{alpha:true}),scratch=document.createElement("canvas"),sc=scratch.getContext("2d",{willReadFrequently:true});
const status=s=>{if($("status"))$("status").textContent=s;else console.warn(s);};
function timecode(f,p){const nominal=Math.max(1,Math.round(p.fps.num/p.fps.den));const sec=Math.floor(f/nominal);return [Math.floor(sec/3600),Math.floor(sec/60)%60,sec%60,f%nominal].map(v=>String(v).padStart(2,"0")).join(":");}
function updateTransport(p=model()){if($("out-size"))refreshOutputPlan();updateValueGraph();updateProperties(Math.floor(frame*T*p.fps.den/p.fps.num));updateSurface();updateRhythm();$("time").textContent=timecode(frame,p);$("total-time").textContent=timecode(maxFrame(p)+1,p);$("viewer-format").textContent=p.width+" × "+p.height+" · "+Number((p.fps.num/p.fps.den).toFixed(3))+" fps";$("delivery-summary").textContent=p.width+" × "+p.height+" · "+Number((p.fps.num/p.fps.den).toFixed(3))+" fps · "+(p.duration/T).toFixed(2)+" s · "+(maxFrame(p)+1)+" frames";updateTimelinePlayhead($("timeline"),Math.floor(frame*T*p.fps.den/p.fps.num),p.duration);const c=p.clips.find(v=>v.id===selected),tick=Math.floor(frame*T*p.fps.den/p.fps.num);$("split-tool").disabled=!c||p.tracks?.[c.track]?.locked||tick<=c.start||tick>=c.start+c.duration;$("delete-tool").disabled=!c||!!p.tracks?.[c.track]?.locked;const split=$("inspector-split");if(split)split.disabled=$("split-tool").disabled;}
function clipAction(id,action){edit(JSON.parse(engine.clip_action(id,JSON.stringify(action))));}
function splitSelected(){const p=model(),c=p.clips.find(v=>v.id===selected),tick=Math.floor(frame*T*p.fps.den/p.fps.num);if(!c||tick<=c.start||tick>=c.start+c.duration)return;const newId=id("clip");clipAction(c.id,{action:"split",frame,new_id:newId});selected=newId;refresh();}
function deleteSelected(){if(!selected)return;const id=selected;clipAction(id,{action:"remove"});selected=null;refresh();}
function seekFrame(f){stopPlayback();setFrame(f);updateTransport();}
function insertAsset(key,source=0,length=null,tick=null,track=null){const p=model(),a=p.assets[key];if(!a)throw Error("Unknown media");const start=tick??Math.floor(frame*T*p.fps.den/p.fps.num);const duration=length??a.duration-source;if(duration<=0||!Number.isSafeInteger(start+duration))throw Error("Invalid media insertion duration");const clip={id:id("clip"),asset:key,start,source_in:source,duration,track:track??(Math.max(-1,...p.clips.map(c=>c.track))+1)};edit([...(start+duration>p.duration?[{op:"set_duration",duration:start+duration}]:[]),{op:"add_clip",clip}]);selected=clip.id;refresh();}
function renderTimeline(p=model()){mountTimeline($("timeline"),p,selected,{
    preview:(id,kind,desired,track,threshold,playhead,snap)=>JSON.parse(engine.timeline_drag(id,kind,desired,track,threshold,playhead,snap)),
    commit:(op,id)=>{try{selected=id;edit([op]);}catch(e){status(String(e));refresh();}},
    select:id=>{selected=id;document.querySelector("[data-tab=inspect]")?.click();refresh();},stop:stopPlayback,playhead:()=>Math.floor(frame*T*p.fps.den/p.fps.num),snap:()=>$("snap").checked,trackEdit:(track,settings)=>{try{edit([{op:"set_track",track,settings}]);}catch(e){status(String(e));}},
    seek:tick=>setFrame(Math.round(tick*p.fps.num/(T*p.fps.den))),zoom:Number($("timeline-zoom").value),peaks:key=>media.get(key)?.peaks,thumbnail:key=>media.get(key)?.thumb,drop:(key,tick,track)=>{try{const start=$("snap").checked?Math.floor(Math.round(tick*p.fps.num/(T*p.fps.den))*T*p.fps.den/p.fps.num):tick;insertAsset(key,0,null,Math.min(p.duration,start),track);}catch(e){status(String(e));}}
    ,rangeEdit:range=>setTimelineRange(range)
  });}

let modelCache=null,modelEngine=null,modelVersion=-1;
function model(){if(modelEngine!==engine||modelVersion!==projectGeneration||!modelCache){modelCache=JSON.parse(engine.json());modelEngine=engine;modelVersion=projectGeneration;}return modelCache;}
function maxFrame(p=model()){return Math.max(0,Math.ceil(p.duration*p.fps.num/(T*p.fps.den))-1);}
function stopPlayback(){playing=false;epoch++;audio.stop();preparing?.abort();preparing=null;$("play").textContent="Play";}
function pushHistory(stack,json){if(json.length*2>HISTORY_LIMIT){stack.length=0;return;}stack.push(json);let size=stack.reduce((n,v)=>n+v.length*2,0);while(stack.length>64||size>HISTORY_LIMIT){size-=stack.shift().length*2;}}
function clearHistory(){clearRhythm();undoStack.length=0;redoStack.length=0;}
function edit(ops){stopPlayback();ops=ops.map(op=>(op.op==="add_caption"||op.op==="add_linked_caption")&&!op.caption.font_id&&defaultFont?{...op,caption:{...op.caption,font_id:defaultFont}}:op);const before=engine.json();engine.apply(JSON.stringify(ops));pushHistory(undoStack,before);redoStack.length=0;projectGeneration++;refresh();request();saveDraft();}
function restoreHistory(from,to){
  if(!from.length||exporting||modeChanging)return;
  const replacement=new BrowserProject(from.at(-1));stopPlayback();pushHistory(to,engine.json());from.pop();engine.free();engine=replacement;projectGeneration++;displayedFrame=null;refresh();request();saveDraft();
}
function saveDraft(){if(!library)return;const json=engine.json();saveChain=saveChain.catch(()=>{}).then(()=>library.set("draft",json)).catch(e=>status("Draft not saved: "+e));}
function titleContext(){return {getFonts:()=>[...fontMetadata.values()],getDefault:()=>defaultFont,getFontBytes:id=>fonts.get(id),getCatalog:()=>animationPanel?.catalog,status};}
function generatedBytes(id,asset,tick,rasterEngine=engine){
 const t=asset.generator.title;if(!t)return rasterEngine.generated_rgba(id,tick);
 const font=fonts.get(t.font_id);if(!font)throw Error("Missing title font "+t.font_id);
 return rasterEngine.generated_title_rgba(id,tick,font);
}
function drawFonts(){
  $("fonts").replaceChildren();titleCreator?.refreshFonts();
  for(const [key,info] of fontMetadata){
    const item=document.createElement("div");item.className="asset";
    item.textContent=info.family+" · "+info.style+" · "+key.slice(0,8)+(defaultFont===key?" · Default":"");
    item.append(document.createElement("br"),button("Set default",async()=>{defaultFont=key;if(library)await library.set("defaultFont",key);drawFonts();request();}));
    if(!bundledIds.has(key))item.append(button("Remove",async()=>{if(library)await library.removeFont(key);fonts.delete(key);fontMetadata.delete(key);if(defaultFont===key){defaultFont=[...fonts.keys()].sort()[0]||null;if(library)await library.set("defaultFont",defaultFont);}drawFonts();request();}));
    $("fonts").append(item);
  }
}
async function importFont(bytes){
  const info=JSON.parse(font_info(bytes));
  if(library)await library.saveFont(info,bytes);
  fonts.set(info.id,bytes);fontMetadata.set(info.id,info);
  if(!defaultFont){defaultFont=info.id;if(library)await library.set("defaultFont",defaultFont);}
  drawFonts();refresh();request();return info;
}
async function restoreLocal(){
  for(const entry of JSON.parse(bundled_fonts())){const bytes=bundled_font_bytes(entry.index);const info=JSON.parse(font_info(bytes));if(info.id!==entry.info.id)throw Error("Bundled font hash mismatch");fonts.set(info.id,bytes);fontMetadata.set(info.id,info);bundledIds.add(info.id);}
  try{
    library=await LocalLibrary.open();
    for(const record of await library.fonts()){
      try{const bytes=new Uint8Array(record.bytes),info=JSON.parse(font_info(bytes));if(info.id!==record.id)throw Error("Font hash mismatch");fonts.set(info.id,bytes);fontMetadata.set(info.id,info);}
      catch(e){console.warn("Invalid stored font",e);}
    }
    const d=await library.get("defaultFont");defaultFont=fonts.has(d)?d:null;
    const draft=await library.get("draft");
    if(draft){const restored=new BrowserProject(draft);engine.free();engine=restored;}
  }catch(e){console.warn("Local storage unavailable",e);status("Local storage unavailable; use manual project save.");}
  if(!defaultFont)defaultFont=[...fonts.keys()].sort()[0]||null;
  if(canvas)drawFonts();
}
function button(text,click){const b=document.createElement("button");b.textContent=text;b.onclick=()=>Promise.resolve().then(click).catch(e=>status(String(e)));return b;}
function id(prefix){return prefix+"-"+crypto.randomUUID();}
function updateBackend(){$("backend").textContent=comp.backend+(comp.reason?" · fallback":"");}
function duckingControls(p){
  const root=$("ducking-rules");root.replaceChildren();
  const rules=p.ducking??[];
  const commit=next=>{try{edit([{op:"set_ducking",rules:next}]);}catch(e){status(String(e));refresh();}};
  rules.forEach((rule,i)=>{
    const panel=document.createElement("div");panel.className="field";
    const title=document.createElement("strong");title.textContent="Ducking rule "+(i+1);panel.append(title);
    const change=(key,value)=>commit(rules.map((r,j)=>j===i?{...r,[key]:value}:r));
    const enabled=document.createElement("label");enabled.className="field";enabled.textContent="Enable ducking";const toggle=document.createElement("input");toggle.type="checkbox";toggle.checked=rule.enabled;toggle.onchange=()=>change("enabled",toggle.checked);enabled.append(toggle);panel.append(enabled);
    for(const [key,label,min,max,step,scale] of [["source_track","Narration track",-2147483648,2147483647,1,1],["target_track","Music track",-2147483648,2147483647,1,1],["reduction_db","Reduction (dB)",0,60,1,1],["attack_ticks","Attack (ms)",0,5000,10,240],["hold_ticks","Hold (ms)",0,5000,10,240],["release_ticks","Release (ms)",0,5000,10,240]]){
      const field=document.createElement("label");field.className="field";field.textContent=label;const input=document.createElement("input");input.type="number";input.min=min;input.max=max;input.step=step;input.value=rule[key]/scale;
      input.onchange=()=>change(key,Math.round(Number(input.value)*scale));field.append(input);panel.append(field);
    }
    const modeLabel=document.createElement("label");modeLabel.className="field";modeLabel.textContent="Speech timing";
    const mode=document.createElement("select");mode.append(new Option("Linked words","words"),new Option("Entire narration clips","clips"));mode.value=rule.source;mode.onchange=()=>change("source",mode.value);modeLabel.append(mode);panel.append(modeLabel);
    panel.append(button("Remove ducking rule",()=>commit(rules.filter((_,j)=>j!==i))));root.append(panel);
  });
  $("add-ducking").disabled=rules.length>=32;
  $("add-ducking").onclick=()=>{const used=new Set(rules.map(r=>r.target_track));const tracks=[...new Set(p.clips.map(c=>c.track))].sort((a,b)=>a-b);let target=tracks.find(t=>!used.has(t));if(target===undefined){target=0;while(used.has(target))target++;}
    const source=tracks.find(t=>t!==target)??(target===1?0:1);
    commit([...rules,{enabled:true,source_track:source,target_track:target,source:"words",reduction_db:12,attack_ticks:19200,hold_ticks:48000,release_ticks:72000}]);};
}
let audioEffectsTarget="master";
function masterAudioControls(p){
 const root=$("master-audio");root.replaceChildren();
 const tracks=[...new Set([...p.clips.map(c=>c.track),...Object.keys(p.tracks??{}).map(Number),...Object.keys(p.track_audio??{}).map(Number)])].sort((a,b)=>a-b);
 const target=document.createElement("select");target.append(new Option("Master","master"));for(const t of tracks)target.append(new Option(p.tracks?.[t]?.name||"Track "+t,String(t)));
 for(const c of p.clips){const asset=p.assets[c.asset];if(c.streams!=="video"&&(asset.kind==="audio"||asset.has_audio))target.append(new Option("Clip · "+asset.path+" · "+c.id,"clip:"+c.id));}
 if(![...target.options].some(o=>o.value===audioEffectsTarget))audioEffectsTarget="master";target.value=audioEffectsTarget;target.onchange=()=>{audioEffectsTarget=target.value;masterAudioControls(p);};root.append(target);
 const clip=audioEffectsTarget.startsWith("clip:")?p.clips.find(c=>c.id===audioEffectsTarget.slice(5)):null;
 const track=audioEffectsTarget==="master"||clip?null:Number(audioEffectsTarget);
 const settings=structuredClone((clip?clip.audio_effects:track===null?p.master_audio:p.track_audio?.[track])??{eq:[],compressor:{enabled:false,threshold_db:-18,ratio:3,attack_ms:10,release_ms:100,makeup_db:0},limiter:{enabled:false,ceiling_db:-1,release_ms:80}});
 settings.output_gain_db??=0;
 settings.filters??={highpass_hz:0,lowpass_hz:0};settings.gate??={enabled:false,threshold_db:-45,hysteresis_db:6,range_db:60,attack_ms:2,hold_ms:80,release_ms:120};settings.deesser??={enabled:false,hz:6000,threshold_db:-24,ratio:4,max_reduction_db:9,attack_ms:1,release_ms:50};
 const op=settings=>clip?{op:"set_clip_audio",id:clip.id,settings}:track===null?{op:"set_master_audio",settings}:{op:"set_track_audio",track,settings};
 const commit=()=>edit([op(settings)]);
 const reset=button("Reset selected effects",()=>{edit([op({})]);});root.append(reset);
 const field=(parent,obj,key,label,min,max,step)=>{
   const l=document.createElement("label");l.className="field";l.textContent=label;const input=document.createElement("input");input.type="number";input.min=min;input.max=max;input.step=step;input.value=obj[key];input.onchange=()=>{obj[key]=Number(input.value);try{commit();}catch(e){status(String(e));refresh();}};l.append(input);parent.append(l);
 };
 const toggle=(parent,obj,label)=>{const l=document.createElement("label");l.className="field";l.textContent=label;const input=document.createElement("input");input.type="checkbox";input.checked=obj.enabled;input.onchange=()=>{obj.enabled=input.checked;commit();};l.append(input);parent.append(l);};
 field(root,settings.filters,"highpass_hz","High-pass (Hz; 0 = bypass)",0,20000,1);field(root,settings.filters,"lowpass_hz","Low-pass (Hz; 0 = bypass)",0,20000,1);
 settings.eq.forEach((b,i)=>{const panel=document.createElement("div");panel.className="field";panel.append("EQ band "+(i+1));field(panel,b,"hz","Frequency (Hz)",20,20000,1);field(panel,b,"q","Q",0.1,12,0.1);field(panel,b,"gain_db","Gain (dB)",-24,24,0.1);panel.append(button("Remove EQ band",()=>{settings.eq.splice(i,1);commit();}));root.append(panel);});
 const add=button("Add EQ band",()=>{settings.eq.push({hz:1000,q:1,gain_db:0});commit();});add.disabled=settings.eq.length>=8;root.append(add);
 const g=settings.gate,d=settings.deesser;
 toggle(root,g,"Enable noise gate");
 for(const [k,n,lo,hi,step] of [["threshold_db","Gate threshold (dBFS)",-100,0,0.1],["hysteresis_db","Gate hysteresis (dB)",0,24,0.1],["range_db","Gate attenuation (dB)",0,100,1],["attack_ms","Gate attack (ms)",0.1,500,0.1],["hold_ms","Gate hold (ms)",0,2000,1],["release_ms","Gate release (ms)",1,5000,1]])field(root,g,k,n,lo,hi,step);
 toggle(root,d,"Enable de-esser");
 for(const [k,n,lo,hi,step] of [["hz","De-esser cutoff (Hz)",2000,16000,1],["threshold_db","De-esser threshold (dBFS)",-80,0,0.1],["ratio","De-esser ratio",1,20,0.1],["max_reduction_db","Maximum reduction (dB)",0,24,0.1],["attack_ms","De-esser attack (ms)",0.1,500,0.1],["release_ms","De-esser release (ms)",1,5000,1]])field(root,d,k,n,lo,hi,step);
 const c=settings.compressor,l=settings.limiter;
 toggle(root,c,"Enable compressor");for(const [k,n,lo,hi,step] of [["threshold_db","Threshold (dBFS)",-80,0,0.1],["ratio","Ratio",1,20,0.1],["attack_ms","Attack (ms)",0.1,500,0.1],["release_ms","Release (ms)",1,5000,1],["makeup_db","Makeup (dB)",-24,24,0.1]])field(root,c,k,n,lo,hi,step);
 field(root,settings,"output_gain_db","Output gain before limiter (dB)",-60,24,0.1);
 toggle(root,l,"Enable sample-peak limiter");field(root,l,"ceiling_db","Ceiling (dBFS)",-24,0,0.1);field(root,l,"release_ms","Limiter release (ms)",1,5000,1);
 if(p.tracks?.[clip?.track??track]?.locked)for(const el of root.querySelectorAll("input,button"))el.disabled=true;
}
function refresh(){
  clearSurface();
  const p=model();syncTimelineRange(p);frame=Math.min(frame,maxFrame(p));$("scrub").max=maxFrame(p);$("scrub").value=frame;
  $("canvas-transparent").checked=!!p.transparent;canvas.classList.toggle("transparent-canvas",!!p.transparent);
  $("canvas-width").value=p.width;$("canvas-height").value=p.height;$("fps-num").value=p.fps.num;$("fps-den").value=p.fps.den;
  $("duration-seconds").value=p.duration/T;
  $("undo").disabled=!undoStack.length;$("redo").disabled=!redoStack.length;
  if(selected&&!p.clips.some(c=>c.id===selected))selected=null;
  const captionSource=$("caption-source"),priorSource=captionSource.value;captionSource.replaceChildren(new Option("Timeline ticks (no clip)",""));
  for(const c of p.clips){const asset=p.assets[c.asset];if(c.streams!=="video"&&(asset.kind==="audio"||asset.has_audio))captionSource.append(new Option(asset.path+" · "+(c.start/T).toFixed(2)+"s · "+c.id,c.id));}
  captionSource.value=[...captionSource.options].some(o=>o.value===priorSource)?priorSource:"";
  $("shutter-samples").value=p.motion_blur.samples;$("shutter-angle").value=p.motion_blur.shutter_angle;
  duckingControls(p);masterAudioControls(p);
  updateTransport(p);$("asset-count").textContent=Object.keys(p.assets).length+" assets";
  $("assets").replaceChildren();sourceViewer?.render();
  for(const key of generatedCache.keys()){if(!p.assets[key]?.generator)generatedCache.delete(key);}
  for(const [key,a] of Object.entries(p.assets)){
    const d=document.createElement("div");d.className="asset";d.dataset.search=(a.path+" "+a.kind).toLowerCase();d.hidden=!d.dataset.search.includes($("asset-search").value.toLowerCase());const label=document.createElement("span");label.className="asset-label";label.textContent=a.path+" · "+(a.generator?"generated":media.has(key)?"linked":"not linked");d.append(label);
    d.dataset.assetId=key;d.draggable=true;d.ondragstart=e=>{e.dataTransfer.setData("application/x-video-editor-asset",key);e.dataTransfer.effectAllowed="copy";};
    const preview=document.createElement("div");preview.className="asset-preview";const thumb=media.get(key)?.thumb;
    if(thumb){const img=document.createElement("img");img.src=thumb;img.alt="";preview.append(img);}else if(a.generator?.title){preview.textContent=a.generator.title.text.slice(0,80);preview.classList.add("title-asset-preview");}else if(a.generator){const g=a.generator;preview.style.background=g.fill==="linear_gradient"?"linear-gradient("+g.angle.default+"deg,rgba("+g.color_a.slice(0,3).join(",")+","+g.color_a[3]/255+"),rgba("+g.color_b.slice(0,3).join(",")+","+g.color_b[3]/255+"))":"rgba("+g.color_a.slice(0,3).join(",")+","+g.color_a[3]/255+")";preview.textContent=g.shape.replaceAll("_"," ");}else{preview.textContent=a.kind==="audio"?"AUDIO":a.kind.toUpperCase();}
    d.prepend(preview);preview.onclick=()=>sourceViewer?.select(key);preview.title="Open source monitor";
    const relink=document.createElement("input");relink.type="file";relink.hidden=true;relink.accept="video/*,image/*,audio/*";relink.onchange=async()=>{try{if(relink.files[0]){
      const file=relink.files[0];
      stopPlayback();
      await bind(key,file,a.kind,el=>{
        const duration=a.kind==="image"?a.duration:Math.round(el.duration*T);
        engine.apply(JSON.stringify([{op:"relink_asset",id:key,asset:{...a,path:file.name,duration}}]));
        clearHistory();projectGeneration++;saveDraft();
      });
    }refresh();request();if(a.kind==="audio"||a.has_audio)loadPeaks(key);}catch(e){status(String(e));}};
    d.append(document.createElement("br"));if(!a.generator)d.append(button("Relink",()=>relink.click()),relink);d.append(button("Insert",()=>insertAsset(key)),button("Source",()=>sourceViewer?.select(key)));
    $("assets").append(d);
  }
  renderTimeline(p);
  const c=p.clips.find(c=>c.id===selected);$("selected-name").textContent=c?p.assets[c.asset].path:"No selection";$("inspect").replaceChildren();
  if(!c){$("inspect").append($("empty-inspector").content.cloneNode(true));drawCaptionFonts();return;}
  if(p.tracks?.[c.track]?.locked){$("inspect").textContent="This track is locked. Unlock the track in the timeline to edit clips.";drawCaptionFonts();return;}
  if(p.assets[c.asset].generator?.title){mountTitle(section($("inspect"),"Title source",true),{generator:p.assets[c.asset].generator,...titleContext(),action:"Apply title changes",save:g=>edit([{op:"set_generator",id:c.asset,generator:g}])});}
  const generationAtMount=projectGeneration;
  rhythmPanel(section($("inspect"),"Rhythm • Sound & markers"),{p,clip:c,engine,
    read:()=>audio.mix(engine,p,media),valid:()=>generationAtMount===projectGeneration,
    edit,seek:seekFrame,tick:()=>Math.floor(frame*T*p.fps.den/p.fps.num),status});
  mountProperties($("inspect"),p,c,()=>Math.floor(frame*T*p.fps.den/p.fps.num),edit,status);
  if(p.assets[c.asset].kind!=="audio"){
    mountRoto(section($("inspect"),"Rotoscope • Object mask"),{p,clip:c,edit,clipAction,run:runTracking,
      current:()=>frame,newId:()=>id("foreground"),valid:()=>generationAtMount===projectGeneration,
      sourceTick:t=>{
        const sample=JSON.parse(engine.plan_at(t)).find(s=>s.clip===c.id);
        if(!sample)throw Error("Show the selected track to edit masks.");
        return sample.source_tick;
      },
      readSource:async tick=>{
        const a=p.assets[c.asset];
        if(!a.generator){
          if(!media.has(c.asset))throw Error("Relink "+a.path+" before masking.");
          return read(media.get(c.asset),tick);
        }
        const bytes=generatedBytes(c.asset,a,tick),dv=new DataView(bytes.buffer,bytes.byteOffset,8);
        return {src_width:dv.getUint32(0,true),src_height:dv.getUint32(4,true),rgba:bytes.subarray(8)};
      }});
    mountFollow(section($("inspect"),"Track • Subject & mask"),{p,clip:c,engine,edit,seek:seekFrame,
      current:()=>frame,valid:()=>generationAtMount===projectGeneration,run:runTracking});
    mountShots(section($("inspect"),"Shot • Transition & source",!!c.effects?.some(f=>f.edge?.side==="out")),{p,clip:c,edit,clipAction,cut:JSON.parse(engine.outgoing_cut(c.id)),status,seek:seekFrame});
    mountEffects(section($("inspect"),"Effects • Motion & speed",!!c.effects?.length||!!c.ramp),{clip:c,asset:p.assets[c.asset],edit,status,tick:()=>Math.floor(frame*T*p.fps.den/p.fps.num)});
    mountSurface(section($("inspect"),"Perspective • Corner pin",!!c.surface),c,engine,
      ()=>Math.max(0,Math.min(c.duration,Math.floor(frame*T*p.fps.den/p.fps.num)-c.start)),edit,status);
  }
  let group=section($("inspect"),"Timing",true);
  const field=(name,value,apply)=>{const l=document.createElement("label");l.className="field";l.textContent=name;const input=document.createElement("input");input.type="number";input.step="0.01";input.value=value;input.onchange=()=>{try{apply(Number(input.value));}catch(e){status(String(e));}};l.append(input);group.append(l);};
  field("Start (s)",c.start/T,v=>edit([{op:"move_clip",id:c.id,start:Math.round(v*T),track:c.track}]));
  field("Length (s)",c.duration/T,v=>edit([{op:"trim_clip",id:c.id,source_in:c.source_in,duration:Math.round(v*T)}]));
  field("Source in (s)",c.source_in/T,v=>edit([{op:"trim_clip",id:c.id,source_in:Math.round(v*T),duration:c.duration}]));
  group=section($("inspect"),"Audio settings",false);
  field("Audio gain",c.gain,v=>edit([{op:"set_gain",id:c.id,gain:v}]));
  field("Fade in (s)",Math.min(c.fade_in,c.duration)/T,v=>edit([{op:"set_audio_fades",id:c.id,fade_in:Math.round(v*T),fade_out:Math.min(c.fade_out,c.duration)}]));
  field("Fade out (s)",Math.min(c.fade_out,c.duration)/T,v=>edit([{op:"set_audio_fades",id:c.id,fade_in:Math.min(c.fade_in,c.duration),fade_out:Math.round(v*T)}]));
  if(c.streams!=="video"&&(p.assets[c.asset].kind==="audio"||p.assets[c.asset].has_audio))mountSilence(section($("inspect"),"Optional silence removal",false),c);
  group=section($("inspect"),"Compositing",false);
  field("Anchor X",c.anchor_x,v=>edit([{op:"set_anchor",id:c.id,x:v,y:c.anchor_y}]));
  field("Anchor Y",c.anchor_y,v=>edit([{op:"set_anchor",id:c.id,x:c.anchor_x,y:v}]));
  const blendLabel=document.createElement("label");blendLabel.className="field";blendLabel.textContent="Blend mode";const blend=document.createElement("select");
  for(const m of JSON.parse(blend_modes())){const o=document.createElement("option");o.value=m.id;o.textContent=m.name;blend.append(o);}
  blend.value=c.blend;blend.onchange=()=>{try{edit([{op:"set_blend",id:c.id,blend:blend.value}]);}catch(e){status(String(e));}};blendLabel.append(blend);group.append(blendLabel);
  const ro=JSON.parse(raster_options());
  function selectSetting(name,items,current,apply){const label=document.createElement("label");label.className="field";label.textContent=name;const s=document.createElement("select");for(const m of items){const o=document.createElement("option");o.value=m.id;o.textContent=m.name;s.append(o);}s.value=current;s.onchange=()=>{try{apply(s.value);}catch(e){status(String(e));}};label.append(s);group.append(label);}
  selectSetting("Sampling",ro.sampling,c.sampling,v=>edit([{op:"set_sampling",id:c.id,sampling:v}]));
  selectSetting("Mask shape",ro.masks,c.mask.kind,v=>edit([{op:"set_mask",id:c.id,kind:v,invert:c.mask.invert}]));
  const inv=document.createElement("label");inv.className="field";inv.textContent="Invert mask";const check=document.createElement("input");check.type="checkbox";check.checked=c.mask.invert;check.onchange=()=>edit([{op:"set_mask",id:c.id,kind:c.mask.kind,invert:check.checked}]);inv.append(check);group.append(inv);
  if(animationPanel)animationPanel.mount(section($("inspect"),"Animation and curves",true),p,c,()=>Math.min(c.duration,Math.max(0,Math.floor(frame*T*p.fps.den/p.fps.num)-c.start)));
  const split=button("Split at playhead",()=>{try{const newId=id("clip"),tick=Math.floor(frame*T*p.fps.den/p.fps.num);clipAction(c.id,{action:"split",frame,new_id:newId});selected=newId;refresh();}catch(e){status(String(e));}});
  const local=Math.floor(frame*T*p.fps.den/p.fps.num)-c.start;split.id="inspector-split";split.disabled=local<=0||local>=c.duration;
  const duplicate=button("Duplicate on new track",()=>{try{const newId=id("clip");clipAction(c.id,{action:"duplicate",new_id:newId});selected=newId;refresh();}catch(e){status(String(e));}});
  const actions=section($("inspect"),"Clip actions",true);actions.append(split,duplicate,button("Remove clip",()=>{deleteSelected();}));
  drawCaptionFonts();
  if(workspaceMode==="color"){const detail=[...$("inspect").querySelectorAll("details")].find(d=>d.querySelector("summary")?.textContent==="Color correction");if(detail)detail.open=true;}
}
function roundSigned(n){return Math.sign(n)*Math.round(Math.abs(n));}
function mountSilence(root,clip){
  const num=(label,value,min,max,step)=>{const l=document.createElement("label");l.className="field";l.textContent=label;const input=document.createElement("input");input.type="number";input.value=value;input.min=min;input.max=max;input.step=step;l.append(input);root.append(l);return input;};
  const flag=(label,checked)=>{const l=document.createElement("label");l.className="field";l.textContent=label;const input=document.createElement("input");input.type="checkbox";input.checked=checked;l.append(input);root.append(l);return input;};
  const threshold=num("Silence threshold (dBFS)",-42,-100,-6,1),minimum=num("Minimum silence (ms)",450,50,60000,10),padding=num("Keep padding (ms)",100,0,5000,10);
  const compact=flag("Close gaps in this clip only",false),protect=flag("Protect linked spoken words",true);
  const hint=document.createElement("p");hint.className="hint";hint.textContent="Analysis does not change the timeline. Other clips and project duration never move.";root.append(hint);
  const results=document.createElement("div");let plan=null,version=-1;
  const apply=button("Apply reviewed silence cuts",()=>{if(!plan||version!==projectGeneration)throw Error("Project changed; analyze again");edit(plan.edits);});
  apply.disabled=true;
  const invalidate=()=>{plan=null;apply.disabled=true;results.replaceChildren();};
  for(const input of [threshold,minimum,padding,compact,protect])input.oninput=invalidate;
  const analyze=button("Analyze silence",async()=>{
    invalidate();analyze.disabled=true;const generation=projectGeneration,source=media.get(clip.asset);
    try{
      if(!source?.file)throw Error("Relink the clip's source audio first");
      const options={threshold_db:Number(threshold.value),minimum_ms:Number(minimum.value),padding_ms:Number(padding.value),compact:compact.checked,protect_words:protect.checked};
      const pcm=await audio.decode(source.file);
      if(generation!==projectGeneration||media.get(clip.asset)!==source||!root.isConnected)throw Error("Project changed; analyze again");
      if(JSON.stringify(options)!==JSON.stringify({threshold_db:Number(threshold.value),minimum_ms:Number(minimum.value),padding_ms:Number(padding.value),compact:compact.checked,protect_words:protect.checked}))throw Error("Options changed; analyze again");
      const first=Math.ceil(clip.source_in/5),last=Math.floor((clip.source_in+clip.duration)/5);
      if(last*2>pcm.length)throw Error("Decoded audio does not cover the selected clip");
      plan=JSON.parse(engine.silence_plan(clip.id,JSON.stringify(options),pcm.subarray(first*2,last*2)));version=generation;
      const summary=document.createElement("p");summary.textContent=plan.ranges.length+" proposed cuts · "+(plan.removed_ticks/T).toFixed(3)+" s removed";results.append(summary);
      for(const range of plan.ranges){const line=document.createElement("div");line.textContent=(range.start/T).toFixed(3)+"–"+(range.end/T).toFixed(3)+" s";results.append(line);}
      apply.disabled=!plan.edits.length;status("Silence analysis complete; project unchanged");
    }finally{analyze.disabled=false;}
  });
  root.append(analyze,results,apply);
}
function drawCaptionFonts(){
  const p=model(),links=p.caption_links??{};
  const caps=[...p.captions,...Object.entries(links).filter(([id])=>!p.captions.some(c=>c.id===id)).map(([,l])=>l.source)];
  for(const cap of caps){
    const link=links[cap.id],visible=p.captions.some(c=>c.id===cap.id);
    if(link){const info=document.createElement("p");info.className="hint";info.textContent="Linked to "+link.clip_id+(visible?" · source ticks":" · outside current trim");$("inspect").append(info);}
    const label=document.createElement("label");label.className="field";label.textContent=cap.id+" font";
    const select=document.createElement("select");
    const current=cap.font_id||defaultFont;
    if(!fontMetadata.has(current)){const option=document.createElement("option");option.value="";option.textContent="Missing font";select.append(option);}
    for(const [id,info] of fontMetadata){const option=document.createElement("option");option.value=id;option.textContent=info.family+" "+info.style;select.append(option);}
    select.value=fontMetadata.has(current)?current:"";
    select.onchange=()=>{if(select.value)edit([{op:"set_caption_font",id:cap.id,font_id:select.value}]);};label.append(select);$("inspect").append(label);
    const change=(key,value)=>edit([{op:"set_caption_style",id:cap.id,style:{...cap.style,[key]:value}}]);
    const preset=document.createElement("select");preset.setAttribute("aria-label",cap.id+" caption preset");
    for(const [key,name] of [["classic","Classic"],["creator","Creator pop"],["impact","Impact punch"],["highlight_pill","Highlight pill"],["gaming_red","Gaming red"],["neon_cyan","Neon cyan"],["neon_magenta","Neon magenta"],["neon_red","Neon red"],["synthwave_purple","Synthwave purple"],["toxic_green","Toxic green"]])preset.append(new Option(name,key));
    $("inspect").append(preset,button("Apply caption preset",()=>{try{edit([{op:"apply_caption_preset",id:cap.id,preset:preset.value}]);}catch(e){status(String(e));}}),button("Apply preset to all captions",()=>{try{edit([{op:"apply_caption_preset",preset:preset.value}]);}catch(e){status(String(e));}}));
    const pulse=document.createElement("select");pulse.setAttribute("aria-label",cap.id+" pulse");
    for(const [key,name] of [["sine","Smooth pulse"],["punch","Fast punch"],["spring","Spring settle"]])pulse.append(new Option(name,key));
    pulse.value=cap.style.pop_mode;pulse.onchange=()=>change("pop_mode",pulse.value);$("inspect").append(pulse);
    for(const [key,name] of [["auto_fit","Auto fit"],["center_lines","Center each line"]]){const field=document.createElement("label");field.className="field";field.textContent=name;const input=document.createElement("input");input.type="checkbox";input.checked=cap.style[key];input.onchange=()=>change(key,input.checked);field.append(input);$("inspect").append(field);}
    const bg=document.createElement("input");bg.type="color";bg.setAttribute("aria-label",cap.id+" active background");bg.value="#"+cap.style.active_background.slice(0,3).map(n=>n.toString(16).padStart(2,"0")).join("");bg.onchange=()=>change("active_background",[1,3,5].map(i=>parseInt(bg.value.slice(i,i+2),16)).concat(cap.style.active_background[3]));
    const opacity=document.createElement("input");opacity.type="range";opacity.min=0;opacity.max=255;opacity.value=cap.style.active_background[3];opacity.setAttribute("aria-label",cap.id+" background opacity");opacity.onchange=()=>change("active_background",[...cap.style.active_background.slice(0,3),Number(opacity.value)]);
    const bgLabel=document.createElement("label");bgLabel.className="field";bgLabel.textContent="Active word background";bgLabel.append(bg,opacity);$("inspect").append(bgLabel);

    $("inspect").append(button("Apply this style to all captions",()=>{try{edit([{op:"set_all_caption_styles",style:cap.style}]);}catch(e){status(String(e));}}));
    const glowLabel=document.createElement("label");glowLabel.className="field";glowLabel.textContent="Glow color / opacity";
    const glow=document.createElement("input");glow.type="color";glow.setAttribute("aria-label",cap.id+" glow color");glow.value="#"+cap.style.glow.slice(0,3).map(n=>n.toString(16).padStart(2,"0")).join("");glow.onchange=()=>change("glow",[1,3,5].map(i=>parseInt(glow.value.slice(i,i+2),16)).concat(cap.style.glow[3]));
    const glowAlpha=document.createElement("input");glowAlpha.type="range";glowAlpha.min=0;glowAlpha.max=255;glowAlpha.value=cap.style.glow[3];glowAlpha.setAttribute("aria-label",cap.id+" glow opacity");glowAlpha.onchange=()=>change("glow",[...cap.style.glow.slice(0,3),Number(glowAlpha.value)]);
    glowLabel.append(glow,glowAlpha);$("inspect").append(glowLabel);
    const coreLabel=document.createElement("label");coreLabel.className="field";coreLabel.textContent="Tight halo color / opacity";
    const core=document.createElement("input");core.type="color";core.setAttribute("aria-label",cap.id+" tight halo color");core.value="#"+cap.style.core_glow.slice(0,3).map(n=>n.toString(16).padStart(2,"0")).join("");core.onchange=()=>change("core_glow",[1,3,5].map(i=>parseInt(core.value.slice(i,i+2),16)).concat(cap.style.core_glow[3]));
    const coreAlpha=document.createElement("input");coreAlpha.type="range";coreAlpha.min=0;coreAlpha.max=255;coreAlpha.value=cap.style.core_glow[3];coreAlpha.setAttribute("aria-label",cap.id+" tight halo opacity");coreAlpha.onchange=()=>change("core_glow",[...cap.style.core_glow.slice(0,3),Number(coreAlpha.value)]);
    coreLabel.append(core,coreAlpha);$("inspect").append(coreLabel);
    const colorGroup=section($("inspect"),"Keyword colors",false);
    const sourceWords=link?link.source.words:cap.words;
    for(const token of new Set(sourceWords.map(w=>w.text))){
      const row=document.createElement("label");row.className="field";row.textContent=token;
      const c=document.createElement("input");c.type="color";c.setAttribute("aria-label",cap.id+" color "+token);
      c.value="#"+(Object.hasOwn(cap.style.word_colors,token)?cap.style.word_colors[token]:cap.style.fill).map(n=>n.toString(16).padStart(2,"0")).join("");
      c.onchange=()=>change("word_colors",{...cap.style.word_colors,[token]:[1,3,5].map(i=>parseInt(c.value.slice(i,i+2),16))});
      row.append(c,button("Reset color",()=>{const next={...cap.style.word_colors};delete next[token];change("word_colors",next);}));colorGroup.append(row);
    }
    const words=document.createElement("textarea");words.rows=4;words.setAttribute("aria-label",cap.id+" word timings");words.value=JSON.stringify(link?link.source.words:cap.words,null,2);$("inspect").append(words,button("Apply "+cap.id+" words",()=>{try{edit([{op:link?"set_linked_caption_words":"set_caption_words",id:cap.id,words:JSON.parse(words.value)}]);}catch(e){status(String(e));}}),button("Remove "+cap.id,()=>{try{edit([{op:"remove_caption",id:cap.id}]);}catch(e){status(String(e));}}));
    for(const [key,name,min,max,step] of [["size_ratio","Font size",0.01,0.15,0.005],["tracking_em","Letter spacing",-0.1,0.5,0.01],["word_spacing_em","Word spacing",0,1,0.01],["word_pop","Word pop",0,0.5,0.025],["outline_em","Outline thickness",0,0.30,0.005],["shadow_x_em","Shadow X",-0.5,0.5,.01],["shadow_y_em","Shadow Y",-0.5,0.5,.01],["shadow_blur_em","Shadow softness",0,.5,.01],["glow_blur_em","Glow softness",0,.5,.01],["glow_strength","Glow strength (%)",0,400,10],["core_glow_blur_em","Tight halo softness",0,.25,.005],["core_glow_strength","Tight halo strength (%)",0,400,10],["active_glow_boost","Spoken-word glow boost (%)",0,200,5],["glow_flicker","Neon flicker amount",0,.5,.01],["spill_strength","Light spill (%)",0,200,5],["spill_blur_em","Light spill softness",0,.5,.01],["shadow_opacity","Shadow",0,255,1],["offset_x","Horizontal position",-1,1,.01],["offset_y","Vertical position",-1,1,.01],["pop_ticks","Pop duration (ticks)",1,240000,1000],["max_lines","Maximum lines (0 = unlimited)",0,8,1],["background_pad_em","Pill padding",0,.5,.01],["background_radius_em","Pill corner radius",0,.5,.01],["enter_ticks","Entrance duration (ticks)",0,240000,1000],["exit_ticks","Exit duration (ticks)",0,240000,1000],["transition_slide_em","Transition slide (em)",-1,1,.01]]){const field=document.createElement("label");field.className="field";field.textContent=name;const slider=document.createElement("input");slider.type="range";slider.min=min;slider.max=max;slider.step=step;slider.value=cap.style[key];slider.onchange=()=>change(key,Number(slider.value));field.append(slider);$("inspect").append(field);}
    for(const [key,name] of [["fill","Fill"],["highlight","Highlight"],["outline","Outline color"],["shadow","Shadow color"]]){const field=document.createElement("label");field.className="field";field.textContent=name;const color=document.createElement("input");color.type="color";color.value="#"+cap.style[key].map(n=>n.toString(16).padStart(2,"0")).join("");color.onchange=()=>change(key,[1,3,5].map(i=>parseInt(color.value.slice(i,i+2),16)));field.append(color);$("inspect").append(field);}
  }
}
function event(el,name){return new Promise((resolve,reject)=>{const done=()=>{cleanup();resolve();},fail=()=>{cleanup();reject(Error("Media load or seek failed"));};const cleanup=()=>{el.removeEventListener(name,done);el.removeEventListener("error",fail);clearTimeout(timer);};const timer=setTimeout(fail,15000);el.addEventListener(name,done,{once:true});el.addEventListener("error",fail,{once:true});});}
async function bind(key,file,kind,validate=()=>{}){
  const url=URL.createObjectURL(file);
  let animation=null;
  try{
    const detected=await imageType(file);
    if(detected?.animated||detected?.type==="image/jxl"){
      if(kind!=="video"&&kind!=="image")throw Error("Animated image cannot replace audio");
      animation=detected.type==="image/jxl"?await PortableImage.open(file):await AnimatedImage.open(file,detected.type);
      const element={duration:animation.durationTicks/T};
      const first=await animation.frame(0),poster=document.createElement("canvas");poster.width=first.src_width;poster.height=first.src_height;poster.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(first.rgba),poster.width,poster.height),0,0);
      const preview=document.createElement("canvas");preview.width=160;preview.height=90;const context=preview.getContext("2d");const scale=Math.min(160/poster.width,90/poster.height);context.fillStyle="#101113";context.fillRect(0,0,160,90);context.drawImage(poster,(160-poster.width*scale)/2,(90-poster.height*scale)/2,poster.width*scale,poster.height*scale);
      validate(element);
      const old=media.get(key);if(old){old.animation?.close();URL.revokeObjectURL(old.url);}
      media.set(key,{element,url,kind,file,animation,thumb:preview.toDataURL("image/jpeg",.8)});return element;
    }
    let element;
    if(kind==="image"){element=new Image();element.src=url;await element.decode();}
    else{element=document.createElement(kind==="audio"?"audio":"video");element.preload="auto";element.muted=true;element.playsInline=true;const ready=event(element,"loadedmetadata");element.src=url;await ready;if(!Number.isFinite(element.duration)||element.duration<=0)throw Error("Invalid media duration");}
    validate(element);
    if(media.has(key)){media.get(key).animation?.close();URL.revokeObjectURL(media.get(key).url);}const record={element,url,kind,file,thumb:thumbnail(element,kind)};media.set(key,record);
    if(kind==="video"&&!record.thumb)element.addEventListener("loadeddata",()=>{if(media.get(key)===record){record.thumb=thumbnail(element,kind);const img=document.querySelector("[data-asset-id=\""+CSS.escape(key)+"\"] .asset-preview");if(img&&record.thumb){const picture=document.createElement("img");picture.src=record.thumb;picture.alt="";img.replaceChildren(picture);}}},{once:true});return element;
  }catch(e){animation?.close();URL.revokeObjectURL(url);throw e;}
}
async function loadPeaks(key,decoded=null){
 const record=media.get(key);if(!record||record.peaks)return;
 try{const pcm=decoded??await audio.decode(record.file);if(media.get(key)!==record)return;record.peaks={values:audio_peaks(pcm,2048),frames:pcm.length/2};if(!exporting&&!modeChanging&&!document.querySelector(".clip.dragging"))renderTimeline();}
 catch(e){console.warn("Waveform unavailable",e);}
}
async function read(source,tick){
  if(source.animation)return source.animation.frame(source.kind==="image"?0:tick);
  const el=source.element;
  if(source.kind==="video"){const t=Math.max(0,Math.min(tick/T,el.duration-0.000001));if(Math.abs(el.currentTime-t)>0.000001||el.readyState<2){if(el.readyState<2&&Math.abs(el.currentTime-t)<=0.000001){await event(el,"loadeddata");}else{const done=event(el,"seeked");el.currentTime=t;await done;}}}
  const w=source.kind==="image"?el.naturalWidth:el.videoWidth,h=source.kind==="image"?el.naturalHeight:el.videoHeight;
  if(!w||!h)throw Error("No decoded image");scratch.width=w;scratch.height=h;sc.clearRect(0,0,w,h);sc.drawImage(el,0,0);
  return {src_width:w,src_height:h,rgba:new Uint8Array(sc.getImageData(0,0,w,h).data)};
}
async function framePixels(f,generation,signal){
  const p=model(),ticks=JSON.parse(engine.frame_ticks(f));
  return sampledPixels(ticks,generation,p,signal);
}
async function sampledPixels(ticks,generation,p,signal,captionEngine=engine,divisor=1){
  if(ticks.length===1)return framePixelsAt(ticks[0],generation,p,signal,captionEngine,divisor);
  const acc=p.transparent?BrowserAccumulator.with_alpha(p.width,p.height,ticks.length):new BrowserAccumulator(p.width,p.height,ticks.length);
  try{
    let previous=null,previousTick=null;
    for(const tick of ticks){
      signal?.throwIfAborted();if(generation!==projectGeneration)throw Error("Project changed during temporal rendering");
      if(previousTick!==tick){previous=await framePixelsAt(tick,generation,p,signal,captionEngine,divisor);previousTick=tick;}
      acc.add(previous.rgba);
    }
    return {rgba:acc.finish(),width:p.width,height:p.height};
  }finally{acc.free();}
}
async function framePixelsAt(tick,generation,p,signal,captionEngine=engine,divisor=1){
  signal?.throwIfAborted();if(generation!==projectGeneration)throw Error("Project changed during frame rendering");
  const plan=JSON.parse(engine.plan_at(tick)),layers=[];
  for(const clip of plan){
    const asset=p.assets[clip.asset];let pixels;
    if(asset.generator){
      const g=asset.generator,animated=g.title?(g.title.reveal.mode!=="none"&&clip.source_tick<g.title.reveal.delay_ticks+g.title.reveal.duration_ticks):["angle","radius","ring_width","gradient_shift"].some(k=>g[k]?.keys?.length||g[k]?.layers?.length);
      if(g.title&&!fonts.has(g.title.font_id))throw Error("Missing title font "+g.title.font_id);
      const signature=JSON.stringify([g,p.width,p.height]);const cached=generatedCache.get(clip.asset);
      if(!animated&&cached?.signature===signature)pixels=cached.pixels;
      else{const bytes=generatedBytes(clip.asset,asset,clip.source_tick,captionEngine);const dv=new DataView(bytes.buffer,bytes.byteOffset,8);pixels={src_width:dv.getUint32(0,true),src_height:dv.getUint32(4,true),rgba:bytes.subarray(8)};
        if(!animated){let size=pixels.rgba.byteLength;for(const entry of generatedCache.values())size+=entry.pixels.rgba.byteLength;if(size>64*1024*1024)generatedCache.clear();generatedCache.set(clip.asset,{signature,pixels});}
      }
    }else{if(!media.has(clip.asset))throw Error("Relink "+asset.path+" before preview");pixels=await read(media.get(clip.asset),clip.source_tick);}
    if(generation!==projectGeneration)throw Error("Project changed during frame rendering");
    signal?.throwIfAborted();
    const sw=pixels.src_width,sh=pixels.src_height;
    if(clip.filtered&&divisor>1){
      const bytes=captionEngine.draft_source(clip.clip,tick,sw,sh,pixels.rgba,divisor);
      const view=new DataView(bytes.buffer,bytes.byteOffset,8);
      pixels={src_width:view.getUint32(0,true),src_height:view.getUint32(4,true),rgba:bytes.subarray(8)};
    }else if(clip.filtered)pixels={...pixels,rgba:captionEngine.process_source(clip.clip,tick,pixels.src_width,pixels.src_height,pixels.rgba)};
    if(clip.pinned){
      const rgba=captionEngine.project_surface(clip.clip,tick,pixels.src_width,pixels.src_height,pixels.rgba);
      pixels={src_width:p.width,src_height:p.height,rgba};
    }
    const generator=clip.pinned?null:asset.generator;
    const geometry=JSON.parse(engine.geometry_at_size(tick,clip.clip,generator?.width??(clip.pinned?p.width:sw),generator?.height??(clip.pinned?p.height:sh),p.width,p.height));
    if(geometry)layers.push({...pixels,...geometry});
  }
  for(let i=0;i<p.captions.length;i++){
    const c=p.captions[i];if(tick<c.words[0].start||tick>=c.words.at(-1).end)continue;
    const font=fonts.get(c.font_id||defaultFont);
    if(!font)throw Error("Import caption font "+(c.font_id||"(default)"));
    const bytes=captionEngine.caption_at(i,tick,font);if(!bytes.length)continue;
    const dv=new DataView(bytes.buffer,bytes.byteOffset,8),w=dv.getUint32(0,true),h=dv.getUint32(4,true);
    const captionLayer={src_width:w,src_height:h,rgba:bytes.subarray(8),x:Math.max(0,Math.min(p.width-w,Math.floor((p.width-w)/2)+roundSigned(c.style.offset_x*p.width))),y:Math.max(0,Math.min(p.height-h,p.height-h-Math.floor(p.height/12)+roundSigned(c.style.offset_y*p.height))),width:w,height:h,opacity:255};
    if(c.style.spill_strength>0&&c.style.glow[3]>0){const spill=captionEngine.caption_spill_at(i,tick,font);if(spill.length){if(spill.length!==bytes.length)throw Error("Caption emission size mismatch");layers.push({...captionLayer,rgba:spill.subarray(8),blend_code:8});}}
    layers.push(captionLayer);
  }
  const rgba=await comp.compose(p.width,p.height,layers,!!p.transparent);
  if(generation!==projectGeneration)throw Error("Project changed during frame rendering");
  return {rgba,width:p.width,height:p.height};
}
async function render(f,generation){
  const {rgba,width,height}=await framePixels(f,generation);
  if(generation!==projectGeneration)return;
  canvas.width=width;canvas.height=height;ctx.putImageData(new ImageData(new Uint8ClampedArray(rgba),width,height),0,0);displayedFrame=f;scopesPanel?.draw(rgba,width,height,!playing);updateBackend();status("Frame "+f+" · "+comp.backend);
}
function request(){pending=true;if(busy||modeChanging||exporting)return;busy=true;(async()=>{try{while(pending&&!modeChanging&&!exporting){pending=false;try{await render(frame,projectGeneration);}catch(e){status(String(e));stopPlayback();}}}finally{busy=false;if(pending&&!modeChanging&&!exporting)request();}})();}
function setFrame(f){const next=Math.max(0,Math.min(maxFrame(),f));if(next===frame&&playing)return;frame=next;$("scrub").value=frame;const p=model();updateTransport(p);request();}
function setTimelineRange(range){try{edit([{op:"set_timeline_range",range}]);$("out-range").value=range?"marked":"entire";outputControls();}catch(e){status(String(e));syncTimelineRange(model());}}
let priorTimelineRange=null;
function syncTimelineRange(p){const r=p.timeline_range;const key=r?`${r.start}:${r.end}`:null;if(key!==priorTimelineRange){$("out-range").querySelector('option[value="marked"]').disabled=!r;$("out-range").value=r?"marked":"entire";priorTimelineRange=key;}for(const [id,t] of [["timeline-in-time",r?.start],["timeline-out-time",r?.end]])if(document.activeElement!==$(id))$(id).value=t===undefined?"":formatTimecode(t,p);$("timeline-range-summary").textContent=r?((r.end-r.start)/T).toFixed(3)+" s marked":"Entire timeline";$("timeline-clear-range").disabled=!r;const opt=$("out-range").querySelector('option[value="marked"]');opt.disabled=!r;if(!r&&$("out-range").value==="marked")$("out-range").value="entire";}
function markTimeline(which){try{const p=model(),t=which==="in"?frameTick(frame,p):Math.min(p.duration,frameTick(frame+1,p));setTimelineRange(markRange(p,which,t));}catch(e){status(String(e));}}
function outputPlan(p=model()){
  return deliveryPlan(p,{size:$("out-size").value,width:Number($("out-width").value),height:Number($("out-height").value),rate:$("out-fps").value,range:$("out-range").value,from:Number($("out-in").value),to:Number($("out-out").value)});
}
const profileFields={colorRange:"out-color-range",fit:"out-fit",size:"out-size",width:"out-width",height:"out-height",rate:"out-fps",backend:"out-backend",format:"out-format",codec:"out-codec",bitrate:"out-bitrate",rateMode:"out-rate",latency:"out-latency",accel:"out-accel",keyframe:"out-keyframe",crf:"out-crf",preset:"out-preset",audioBitrate:"out-audio-bitrate",audio:"out-audio"};
let customDeliveryProfiles=[];
function readDeliveryProfile(){
  const fields={};
  for(const [key,id] of Object.entries(profileFields)){const el=$(id);fields[key]=el.type==="checkbox"?el.checked:el.type==="number"?Number(el.value):el.value;}
  // Only explicit custom geometry belongs to a profile.
  if(fields.size!=="custom"){fields.width=defaults.width;fields.height=defaults.height;}
  return validateProfile(fields);
}
function applyDeliveryProfile(profile){
  const fields=validateProfile(profile.settings);
  for(const [key,id] of Object.entries(profileFields)){const el=$(id);if(el.type==="checkbox")el.checked=fields[key];else el.value=String(fields[key]);}
  outputControls();
}
function refreshDeliveryProfiles(selected="match"){
  const el=$("out-profile");el.replaceChildren();
  for(const profile of [...builtins,...customDeliveryProfiles]){const opt=document.createElement("option");opt.value=profile.id;opt.textContent=profile.name;el.append(opt);}
  if([...el.options].some(o=>o.value===selected))el.value=selected;
  $("out-profile-delete").disabled=!customDeliveryProfiles.some(p=>p.id===el.value);
}
let audibleCache={generation:-1,tracks:new Set()};
function deliveryAudibleTracks(){
  if(audibleCache.generation!==projectGeneration)audibleCache={generation:projectGeneration,tracks:new Set(JSON.parse(engine.audible_tracks()))};
  return audibleCache.tracks;
}
function refreshOutputPlan(){
  const custom=$("out-size").value==="custom",range=$("out-range").value==="custom";
  for(const k of ["out-width","out-height"])$(k).disabled=!custom;
  for(const k of ["out-in","out-out","out-mark-in","out-mark-out"])$(k).disabled=!range;
  try{const q=outputPlan();if(!custom){$("out-width").value=q.width;$("out-height").value=q.height;}const size=q.width*q.height*4*q.frames;
    $("out-plan-summary").textContent="Output: "+q.width+" × "+q.height+" · "+Number((q.fpsNum/q.fpsDen).toFixed(3))+" fps · "+q.frames+" frames · "+(q.frames*q.fpsDen/q.fpsNum).toFixed(3)+" s"+($("out-backend").value==="ffmpeg"?" · "+(size/1048576).toFixed(1)+" MiB raw staging":"");
    const p=model(),settings=outputSettings(),estimate=deliveryEstimate(q,settings,hasDeliveryAudio(p,q,settings,deliveryAudibleTracks()));
    const details=["Project: "+p.width+" × "+p.height];
    if(q.width!==p.width||q.height!==p.height){const fit=fitGeometry(p.width,p.height,q.width,q.height,settings.fitMode);details.push("Scaled picture: "+fit.width+" × "+fit.height);if(fit.width!==q.width||fit.height!==q.height)details.push(settings.fitMode==="fill"?"Center crop":"Black bars");}
    details.push(estimate.estimatedBytes===null?"File size depends on content and quality":"Estimated file size: "+(estimate.estimatedBytes/1048576).toFixed(2)+" MiB (target bitrate, not guaranteed)");
    if(estimate.audioBitrate)details.push("Audio included");
    if(settings.backend==="ffmpeg"&&estimate.rawBytes>256*1024*1024)details.push("Exceeds FFmpeg raw staging limit");
    $("out-estimate").textContent=details.join(" · ");
  }catch(e){$("out-plan-summary").textContent=String(e);$("out-estimate").textContent="";}
}
// Render at the fitted composition resolution; crop or pad only after
// composition. Never resize the completed project-resolution preview.
function createDeliveryRenderer(p,q,fitMode){
  const fit=renderFitGeometry(p.width,p.height,q.width,q.height,fitMode);
  if(fit.width*fit.height>16777216)throw Error("Fitted composition exceeds 16 Mi pixels; choose Fit or a smaller delivery resolution");
  if(p.transparent&&p.motion_blur?.samples>1&&fit.width*fit.height>8388608)throw Error("Transparent motion blur exceeds 8 Mi pixels");
  const canvasProject={...p,width:fit.width,height:fit.height};
  const owns=fit.width!==p.width||fit.height!==p.height;
  const captions=owns?engine.delivery_variant(fit.width,fit.height):engine;
  return {project:canvasProject,fit,captions,free(){if(captions!==engine)captions.free();}};
}
async function deliveryPixels(f,generation,p,q,signal,renderer){
  const ticks=JSON.parse(engine.delivery_ticks(f,q.fpsNum,q.fpsDen,q.start,q.end));
  const result=await sampledPixels(ticks,generation,renderer.project,signal,renderer.captions);
  if(renderer.fit.width===q.width&&renderer.fit.height===q.height)return result.rgba;
  signal?.throwIfAborted();
  return comp.compose(q.width,q.height,[{src_width:result.width,src_height:result.height,rgba:result.rgba,...renderer.fit,opacity:255,raster:{sampling_code:0}}],!!p.transparent);
}
function outputControls(){
  const ff=$("out-backend").value==="ffmpeg",portable=$("out-backend").value==="portable";
  for(const option of $("out-format").options)option.disabled=portable?option.value!=="webp":ff?["webm","webm-alpha","webp"].includes(option.value):!["mp4","webm"].includes(option.value);
  if($("out-format").selectedOptions[0]?.disabled)$("out-format").value=portable?"webp":"mp4";
  const gif=["gif","webp"].includes($("out-format").value),alphaMov=$("out-format").value==="mov4444";
  $("out-color-range").disabled=!ff||gif;if(!ff||gif)$("out-color-range").value="auto";
  $("out-audio").disabled=gif;if(gif)$("out-audio").checked=false;
  const mp4=$("out-format").value==="mp4";const allowed=mp4?["auto","h264","hevc","av1"]:["auto","vp8","vp9","av1"];
  for(const option of $("out-codec").options)option.disabled=!allowed.includes(option.value);
  if(!allowed.includes($("out-codec").value))$("out-codec").value=mp4?"h264":"auto";
  $("out-probe").disabled=ff||portable;$("out-capabilities").textContent="";
  const mov=ff&&["mov","mov4444"].includes($("out-format").value);
  for(const key of ["out-codec","out-rate","out-latency","out-accel","out-keyframe"])$(key).disabled=ff||portable;
  for(const key of ["out-crf","out-preset"])$(key).disabled=!ff||mov||gif;
  $("out-bitrate").disabled=mov||gif;
  $("out-audio-bitrate").disabled=mov||!$("out-audio").checked;
  $("out-audio-codec").textContent=!$("out-audio").checked?"No audio track":alphaMov?"PCM Float32 · 48 kHz · stereo":mov?"PCM signed 16-bit · 48 kHz · stereo":mp4?"AAC-LC · 48 kHz · stereo":"Opus · 48 kHz · stereo";
  refreshOutputPlan();
  $("out-hint").textContent=portable?"Local lossless RGBA WebP animation, no audio; up to 10000 frames and 128 MiB encoded output.":ff?"Local single-thread FFmpeg; no workers. Encoding blocks the page and cannot be cancelled during the synchronous encode. Short jobs only (256 MiB raw staging).":"Local WebCodecs; hardware when available. MP4 audio requires device AAC support. Output framing fits or center-crops the project without stretching.";
}
function outputSettings(){
  const backend=$("out-backend").value,format=$("out-format").value;
  const bitrate=Number($("out-bitrate").value),audioBitrate=Math.round(Number($("out-audio-bitrate").value)*1000);
  const name=$("out-name").value.trim().replace(/[\\/:*?"<>|\x00-\x1f]/g,"_").replace(/\.(mp4|mov|webm|gif|webp)$/i,"")||"output";
  return {backend,format,name,colorRange:$("out-color-range").value,fitMode:$("out-fit").value,includeAudio:!["gif","webp"].includes(format)&&$("out-audio").checked,bitrate:bitrate===0?null:Math.round(bitrate*1000000),audioBitrate,codecChoice:$("out-codec").value,bitrateMode:$("out-rate").value,latencyMode:$("out-latency").value,mode:$("out-accel").value,keyframeSeconds:Number($("out-keyframe").value),quality:Number($("out-crf").value),preset:$("out-preset").value};
}
let lastVideoExport=null;
function showExportResult(){
  if(!lastVideoExport)return;
  const dialog=$("export-result");if(!dialog.open)dialog.showModal();
}
function publishVideoExport(result,name,hasAudio,q){
  const video=$("export-result-video"),image=$("export-result-image"),gif=["gif","webp"].includes(result.extension),previous=lastVideoExport;
  image.removeAttribute("src");image.hidden=!gif;video.hidden=gif;
  video.pause();video.removeAttribute("src");video.load();
  const url=URL.createObjectURL(result.blob);
  lastVideoExport={url,name,width:q.width,height:q.height};
  $("export-result-info").textContent=name+" · "+q.width+" × "+q.height+" · "+Number((q.fpsNum/q.fpsDen).toFixed(3))+" fps · "+(result.blob.size/1048576).toFixed(2)+" MiB · "+result.codec+(hasAudio?" · audio":" · silent");
  $("export-result-status").textContent=gif?"Loading animation…":"Loading video preview…";
  $("export-result-download").textContent=gif?"Download "+result.extension.toUpperCase():"Download video";$("export-result-open").textContent=gif?"Open "+result.extension.toUpperCase():"Open video";
  const save=$("export-result-download");save.href=url;save.download=name;
  $("export-result-open").href=url;
  if(gif)image.src=url;else{video.src=url;video.load();}
  $("last-export").hidden=false;
  if(previous)URL.revokeObjectURL(previous.url);
  showExportResult();
}
async function runTracking(task){
  if(exporting||modeChanging||importing)throw Error("Finish the current operation first.");
  sourceViewer?.pause();stopPlayback();
  const controller=new AbortController(),generation=projectGeneration;
  exporting=controller;
  const cancel=$("cancel"),old=cancel.textContent;
  cancel.hidden=false;cancel.textContent="Cancel tracking";
  $("workspace").inert=true;$("toolbar").inert=true;$("export").disabled=true;$("wav").disabled=true;
  try{
    while(busy)await new Promise(r=>setTimeout(r,10));
    await task(async f=>{
      controller.signal.throwIfAborted();
      const {rgba}=await framePixels(f,generation,controller.signal);
      controller.signal.throwIfAborted();
      return rgba;
    },status,controller.signal);
    controller.signal.throwIfAborted();
  }finally{
    exporting=null;cancel.hidden=true;cancel.textContent=old;
    $("workspace").inert=false;$("toolbar").inert=false;$("export").disabled=false;$("wav").disabled=false;
    request();
  }
}
async function startExport(){
  if(exporting||modeChanging||importing)return;
  sourceViewer?.pause();stopPlayback();
  const controller=new AbortController();exporting=controller;let renderer=null;
  $("cancel").hidden=false;
  // Lock edits and media relinking while exporting. No preview seeks compete with export.
  $("workspace").inert=true;$("toolbar").inert=true;$("export").disabled=true;$("wav").disabled=true;
  try{
    while(busy)await new Promise(r=>setTimeout(r,10));
    const p=model(),generation=projectGeneration,settings=outputSettings(),q=outputPlan(p);
    if(p.transparent&&!(settings.backend==="portable"&&settings.format==="webp")&&(settings.backend!=="ffmpeg"||!["mov4444","gif"].includes(settings.format)))throw Error("Select ProRes 4444, GIF or lossless WebP to preserve transparent pixels. Use native editor for formats not supported in the browser.");
    renderer=createDeliveryRenderer(p,q,settings.fitMode);
    const hasAudio=hasDeliveryAudio(p,q,settings,deliveryAudibleTracks());
    const pcm=hasAudio?await audio.mix(engine,p,media,(n,total)=>status("Mixing audio "+Math.round(n*100/total)+"%"),controller.signal,q,settings.format==="mov4444"):null;
    const encode=settings.backend==="portable"?exportWebp:settings.backend==="ffmpeg"?exportFFmpeg:exportVideo;
    const result=await encode({...settings,transparent:!!p.transparent,pcm,width:q.width,height:q.height,fpsNum:q.fpsNum,fpsDen:q.fpsDen,frames:q.frames,signal:controller.signal,
      render:async f=>deliveryPixels(f,generation,p,q,controller.signal,renderer),
      progress:({frame,frames,codec,preference,phase})=>status(phase?phase+(frame?" "+frame+"/"+frames:""):"Exporting "+frame+"/"+frames+" · "+codec+" · "+preference)});
    publishVideoExport(result,settings.name+"."+result.extension,hasAudio,q);status(result.extension.toUpperCase()+" export complete · "+result.frames+" frames"+(hasAudio?" · audio":" · silent"));
  }catch(e){status(controller.signal.aborted?"Export cancelled":String(e));}
  finally{renderer?.free();exporting=null;$("cancel").hidden=true;$("workspace").inert=false;$("toolbar").inert=false;$("export").disabled=false;$("wav").disabled=false;pending=false;}
}
function download(blob,name){const url=URL.createObjectURL(blob),a=document.createElement("a");a.href=url;a.download=name;a.click();setTimeout(()=>URL.revokeObjectURL(url),1000);}
async function boot(){
  $("last-export").onclick=showExportResult;
  $("export-result-close").onclick=()=>$("export-result").close();
  $("export-result").addEventListener("close",()=>$("export-result-video").pause());
  $("export-result-video").addEventListener("loadedmetadata",()=>{const v=$("export-result-video"),expected=lastVideoExport;
    if(expected&&(v.videoWidth!==expected.width||v.videoHeight!==expected.height)){
      $("export-result-status").textContent="Resolution mismatch: requested "+expected.width+" × "+expected.height+", player reports "+v.videoWidth+" × "+v.videoHeight+".";
    }else $("export-result-status").textContent="Verified playback resolution: "+v.videoWidth+" × "+v.videoHeight+". Download saves the encoded file.";});
  $("export-result-video").addEventListener("error",()=>{const v=$("export-result-video");if(v.getAttribute("src"))$("export-result-status").textContent="This browser could not preview the encoded video (media error "+(v.error?.code??"unknown")+"). You can still download the original file.";});

  $("export-result-image").addEventListener("load",()=>{const img=$("export-result-image");$("export-result-status").textContent= "Animation preview: "+img.naturalWidth+" × "+img.naturalHeight;});
  $("export-result-image").addEventListener("error",()=>{$("export-result-status").textContent="Animation preview unavailable; original file is available for download.";});
  await init();document.documentElement.style.cssText+=workspace_colors();engine=BrowserProject.standard(1280,720,10);await restoreLocal();
  let catalog=JSON.parse(preset_catalog());
  if(library)try{const custom=await library.get("presetCatalog");if(custom)catalog=JSON.parse(merge_presets(JSON.stringify(catalog),JSON.stringify(custom)));}catch(e){console.warn("Preset library restore failed",e);}
  animationPanel=new AnimationPanel({catalog,engine:()=>engine,edit,status,download,saveCatalog:next=>{if(library)library.set("presetCatalog",next).catch(e=>status(String(e)));refresh();}});
  sourceViewer=new SourceViewer({getAsset:key=>model().assets[key],getMedia:key=>media.get(key),getEngine:()=>engine,renderGenerated:generatedBytes,insert:insertAsset,status});
  comp=new BrowserCompositor(composite_cpu_with_alpha,compositor_shader());await comp.init();updateBackend();refresh();request();
  const options=JSON.parse(generator_options());
  mountGenerator($("generator"),options,(g,name)=>{const key=id("generated");edit([{op:"add_asset",id:key,asset:{path:name,kind:"image",duration:5*T,has_audio:false,generator:g}}]);},status);
  const titleSection=section($("generator"),"Text / title generator",true);
  titleCreator=mountTitle(titleSection,{generator:{...options.default,width:1280,height:360,title:options.title_default},...titleContext(),save:g=>{const key=id("title");edit([{op:"add_asset",id:key,asset:{path:"Title: "+g.title.text.replaceAll("\n"," ").slice(0,72),kind:"image",duration:5*T,has_audio:false,generator:g}}]);}});
  const applyShutter=()=>{try{edit([{op:"set_motion_blur",settings:{samples:Number($("shutter-samples").value),shutter_angle:Number($("shutter-angle").value)}}]);}catch(e){status(String(e));refresh();}};
  $("apply-canvas").onclick=()=>{try{edit([{op:"set_canvas",width:Number($("canvas-width").value),height:Number($("canvas-height").value),fps:{num:Number($("fps-num").value),den:Number($("fps-den").value)}},{op:"set_duration",duration:Math.round(Number($("duration-seconds").value)*T)},{op:"set_transparent",transparent:$("canvas-transparent").checked}]);}catch(e){status(String(e));refresh();}};
  $("shutter-samples").onchange=applyShutter;$("shutter-angle").onchange=applyShutter;
  $("mode").onchange=async()=>{modeChanging=true;stopPlayback();while(busy)await new Promise(r=>setTimeout(r,10));try{await comp.init($("mode").value);}catch(e){status(String(e));}finally{modeChanging=false;updateBackend();request();}};
  if(library)try{customDeliveryProfiles=sanitizeProfiles(await library.get("deliveryProfiles"));}catch(e){console.warn("Delivery profiles unavailable",e);}
  refreshDeliveryProfiles();
  $("out-profile").onchange=()=>{$("out-profile-delete").disabled=!customDeliveryProfiles.some(p=>p.id===$("out-profile").value);};
  $("out-profile-apply").onclick=()=>{try{const profile=[...builtins,...customDeliveryProfiles].find(p=>p.id===$("out-profile").value);if(!profile)return;applyDeliveryProfile(profile);$("out-profile-status").textContent="Applied "+profile.name+". Filename and range unchanged.";}catch(e){$("out-profile-status").textContent=String(e);}};
  $("out-profile-save").onclick=async()=>{
    const control=$("out-profile-save");control.disabled=true;
    try{
      const name=$("out-profile-name").value.trim();
      if(!name||name.length>80)throw Error("Enter a preset name");
      if(customDeliveryProfiles.length>=64)throw Error("At most 64 saved delivery presets");
      if(customDeliveryProfiles.some(p=>p.name===name))throw Error("A saved preset already has that name");
      const profile={id:"custom-"+crypto.randomUUID(),name,settings:readDeliveryProfile()};
      const next=[...customDeliveryProfiles,profile];
      if(library)await library.set("deliveryProfiles",next);
      customDeliveryProfiles=next;refreshDeliveryProfiles(profile.id);$("out-profile-name").value="";
      $("out-profile-status").textContent=library?"Saved locally: "+name:"Saved for this session: "+name;
    }catch(e){$("out-profile-status").textContent=String(e);}finally{control.disabled=false;}
  };
  $("out-profile-delete").onclick=async()=>{
    const control=$("out-profile-delete"),id=$("out-profile").value;control.disabled=true;
    try{const next=customDeliveryProfiles.filter(p=>p.id!==id);if(next.length===customDeliveryProfiles.length)return;if(library)await library.set("deliveryProfiles",next);customDeliveryProfiles=next;refreshDeliveryProfiles();$("out-profile-status").textContent="Saved preset deleted.";}
    catch(e){$("out-profile-status").textContent=String(e);control.disabled=false;}
  };
  for(const key of ["out-backend","out-format","out-color-range","out-audio","out-size","out-width","out-height","out-fit","out-fps","out-range","out-in","out-out","out-bitrate","out-audio-bitrate","out-codec","out-rate","out-latency","out-accel","out-keyframe","out-crf","out-preset"])$(key).onchange=outputControls;
  for(const [key,target] of [["out-mark-in","out-in"],["out-mark-out","out-out"]])$(key).onclick=()=>{$(target).value=(Math.floor(frame*T*model().fps.den/model().fps.num)/T).toFixed(6);outputControls();};outputControls();
  $("out-probe").onclick=async()=>{const p=model(),settings=outputSettings();$("out-probe").disabled=true;try{const q=outputPlan(p);const result=await probeOutput({...settings,width:q.width,height:q.height,fpsNum:q.fpsNum,fpsDen:q.fpsDen});$("out-capabilities").textContent=Object.entries(result.video).map(([key,ok])=>key.toUpperCase()+": "+(ok?"supported":"unavailable")).join(" · ")+" · Audio: "+(result.audio?"supported":"unavailable");}catch(e){status(String(e));}finally{$("out-probe").disabled=$("out-backend").value==="ffmpeg";}};
  mountWorkspace();scopesPanel=new ScopesPanel();scopesPanel.refresh=()=>{if(!busy&&displayedFrame===frame){scopesPanel.draw(ctx.getImageData(0,0,canvas.width,canvas.height).data,canvas.width,canvas.height,true);}else request();};
  function changeWorkspace(mode){workspaceMode=mode;document.body.dataset.workspace=mode;for(const m of ["edit","color","deliver"])$("page-"+m).setAttribute("aria-pressed",String(m===mode));$("scopes-panel").hidden=mode!=="color";document.querySelector(".media-panel").hidden=mode==="color";if(mode==="color"){document.querySelector("[data-tab=inspect]").click();const detail=[...$("inspect").querySelectorAll("details")].find(d=>d.querySelector("summary")?.textContent==="Color correction");if(detail){for(const d of $("inspect").querySelectorAll("details"))d.open=d===detail;}scopesPanel.refresh();}else if(mode==="deliver"){document.querySelector("[data-tab=deliver-settings]").click();}else document.querySelector("[data-tab=inspect]").click();}
  for(const mode of ["edit","color","deliver"])$("page-"+mode).onclick=()=>changeWorkspace(mode);$("deliver-video").onclick=()=>{$("export").click();};$("deliver-audio").onclick=()=>startAudioExport(false);
  $("asset-search").oninput=()=>{for(const d of $("assets").children)d.hidden=!d.dataset.search.includes($("asset-search").value.toLowerCase());};
  $("first-frame").onclick=()=>seekFrame(0);$("last-frame").onclick=()=>seekFrame(maxFrame());$("prev-frame").onclick=()=>seekFrame(frame-1);$("next-frame").onclick=()=>seekFrame(frame+1);
  $("timeline-zoom").oninput=()=>renderTimeline();$("fit-timeline").onclick=()=>{$("timeline-zoom").value=1;renderTimeline();};
  $("fit-duration").onclick=()=>{try{edit([{op:"fit_duration_to_content"}]);}catch(e){status(String(e));}};
  $("timeline-mark-in").onclick=()=>markTimeline("in");$("timeline-mark-out").onclick=()=>markTimeline("out");$("timeline-clear-range").onclick=()=>setTimelineRange(null);
  for(const [id,which] of [["timeline-in-time","in"],["timeline-out-time","out"]])$(id).onchange=()=>{try{const p=model();setTimelineRange(markRange(p,which,parseTimecode($(id).value,p)));}catch(e){status(String(e));$(id).value=model().timeline_range?formatTimecode(model().timeline_range[which==="in"?"start":"end"],model()):"";}};
  if(model().timeline_range)$("out-range").value="marked";
  $("split-tool").onclick=()=>{try{splitSelected();}catch(e){status(String(e));}};$("delete-tool").onclick=()=>{try{deleteSelected();}catch(e){status(String(e));}};
  $("scrub").oninput=()=>{stopPlayback();setFrame(Number($("scrub").value));updateTransport();};
  new ResizeObserver(()=>{if(!exporting&&!modeChanging)renderTimeline();}).observe($("timeline"));
  $("play").onclick=async()=>{
    if(playing||preparing){stopPlayback();return;}sourceViewer?.pause();
    if(frame>=maxFrame())setFrame(0);
    const controller=new AbortController();preparing=controller;$("play").textContent="Cancel";
    try{
      await audio.resume();
      const p=model(),generation=projectGeneration;
      if(audioVersion!==generation||!audioMix){
        const mixed=await audio.mix(engine,p,media,(n,total)=>status("Preparing audio "+Math.round(100*n/total)+"%"),controller.signal);
        controller.signal.throwIfAborted();if(generation!==projectGeneration)throw Error("Project changed");audioMix=mixed;audioVersion=generation;
      }
      controller.signal.throwIfAborted();if(generation!==projectGeneration)throw Error("Project changed");
      preparing=null;playing=true;$("play").textContent="Pause";
      const token=++epoch,clock=audio.play(audioMix,frame*p.fps.den/p.fps.num,()=>{if(token===epoch){setFrame(maxFrame());stopPlayback();}});
      function step(){if(!playing||token!==epoch)return;setFrame(Math.floor(clock()*p.fps.num/p.fps.den));if(frame>=maxFrame()){ /* audio clock continues until source ends */ }requestAnimationFrame(step);}
      requestAnimationFrame(step);
    }catch(e){if(!controller.signal.aborted)status(String(e));if(preparing===controller)stopPlayback();}
  };
  function updateAudioFormat(){
    const format=$("audio-format").value,lossless=format==="wav"||format==="flac";
    $("audio-bitrate").disabled=lossless;
    $("audio-format-hint").textContent="48 kHz · stereo · "+(format==="wav"?"32-bit float PCM, uncompressed, retains over-range samples":format==="flac"?"24-bit integer PCM, losslessly compressed after quantization":"Compressed audio")+(format==="wav"?". Direct WAV export.":". Local FFmpeg; the page may pause during encoding.")+" Uses the selected in/out range.";
  }
  $("audio-format").onchange=updateAudioFormat;updateAudioFormat();
  async function startAudioExport(quickWav){
    if(exporting||modeChanging||importing)return;
    stopPlayback();
    const controller=new AbortController();exporting=controller;$("cancel").hidden=false;$("workspace").inert=true;$("toolbar").inert=true;$("wav").disabled=true;$("export").disabled=true;
    try{
      while(busy)await new Promise(r=>setTimeout(r,10));
      const p=model(),format=quickWav?"wav":$("audio-format").value;
      const name=quickWav?"mix":($("audio-name").value.trim().replace(/[\\/:*?"<>|\x00-\x1f]/g,"_").replace(/\.(wav|m4a|flac|mp3|opus|ogg)$/i,"")||"mix");
      let range=null;
      if(!quickWav&&$("out-range").value==="marked"){const r=p.timeline_range;if(!r)throw Error("No marked timeline range");range={audioStart:Math.ceil(r.start/5),audioEnd:Math.ceil(r.end/5)};}
      else if(!quickWav&&$("out-range").value==="custom"){
        const start=Math.round(Number($("out-in").value)*T),end=Math.round(Number($("out-out").value)*T);
        if(!Number.isSafeInteger(start)||!Number.isSafeInteger(end)||start<0||end<=start||end>p.duration)throw Error("Invalid audio export range");
        range={audioStart:Math.ceil(start/5),audioEnd:Math.ceil(end/5)};
      }
      const pcm=await audio.mix(engine,p,media,(n,total)=>status("Mixing "+Math.round(n*100/total)+"%"),controller.signal,range,format==="wav");
      controller.signal.throwIfAborted();
      const result=format==="wav"?{blob:wav(pcm),extension:"wav"}:await exportAudioFFmpeg({pcm,format,bitrate:Math.round(Number($("audio-bitrate").value)*1000),signal:controller.signal,progress:({phase})=>status(phase)});
      download(result.blob,name+"."+result.extension);status("Audio export complete · "+result.extension.toUpperCase());
    }catch(e){status(controller.signal.aborted?"Export cancelled":String(e));}
    finally{exporting=null;$("cancel").hidden=true;$("workspace").inert=false;$("toolbar").inert=false;$("wav").disabled=false;$("export").disabled=false;pending=false;}
  }
  $("wav").onclick=()=>startAudioExport(true);
  async function importMedia(files){if(importing||exporting)return;importing=true;try{for(const file of files){try{
    const detected=await imageType(file),kind=detected?.animated?"video":detected||file.type.startsWith("image/")?"image":file.type.startsWith("audio/")?"audio":"video",key=id("asset"),el=await bind(key,file,kind);
    const duration=kind==="image"?5*T:media.get(key)?.animation?.durationTicks??Math.round(el.duration*T);let has_audio=kind==="audio",decoded=null;
    if(kind==="video"&&!media.get(key)?.animation){try{decoded=await audio.decode(file);has_audio=true;}catch(e){console.warn("Browser could not probe video audio; use native media import for unsupported formats",e);}}
    edit([{op:"add_asset",id:key,asset:{path:file.name,kind,duration,has_audio}}]);if(has_audio)loadPeaks(key,decoded);}
    catch(e){status(String(e));}
  }}finally{importing=false;$("import").value="";}}
  $("import").onchange=()=>importMedia([...$("import").files]);
  const zone=$("media-drop");zone.ondragover=e=>{if(e.dataTransfer.types.includes("Files")){e.preventDefault();zone.classList.add("active");}};zone.ondragleave=()=>zone.classList.remove("active");zone.ondrop=e=>{e.preventDefault();zone.classList.remove("active");importMedia([...e.dataTransfer.files]);};
  $("font").onchange=async()=>{try{for(const file of $("font").files){if(!/\.(ttf|otf)$/i.test(file.name))continue;await importFont(new Uint8Array(await file.arrayBuffer()));}$("font").value="";}catch(e){status(String(e));}};
  $("undo").onclick=()=>restoreHistory(undoStack,redoStack);$("redo").onclick=()=>restoreHistory(redoStack,undoStack);
  document.addEventListener("keydown",e=>{if((e.ctrlKey||e.metaKey)&&!["INPUT","TEXTAREA","SELECT"].includes(document.activeElement?.tagName)&&!exporting&&!modeChanging&&(e.key.toLowerCase()==="z"||e.key.toLowerCase()==="y")){e.preventDefault();if(e.shiftKey||e.key.toLowerCase()==="y")restoreHistory(redoStack,undoStack);else restoreHistory(undoStack,redoStack);}});
  document.addEventListener("keydown",e=>{
    if(exporting||modeChanging||e.target?.closest("input,textarea,select,[contenteditable=true]"))return;
    if(e.altKey&&e.key.toLowerCase()==="x"){e.preventDefault();setTimelineRange(null);return;}if(e.altKey)return;
    if((e.ctrlKey||e.metaKey)&&e.key.toLowerCase()==="s"){e.preventDefault();$("save").click();return;}
    if(e.ctrlKey||e.metaKey)return;
    if(e.code==="Space"&&!e.target?.closest("button")){e.preventDefault();$("play").click();}
    else if(e.key==="ArrowLeft"){e.preventDefault();seekFrame(frame-1);}
    else if(e.key==="ArrowRight"){e.preventDefault();seekFrame(frame+1);}
    else if(e.key==="Home"){e.preventDefault();seekFrame(0);}
    else if(e.key==="End"){e.preventDefault();seekFrame(maxFrame());}
    else if(e.key.toLowerCase()==="i"){e.preventDefault();markTimeline("in");}
    else if(e.key.toLowerCase()==="o"){e.preventDefault();markTimeline("out");}
    else if(e.key.toLowerCase()==="b"){e.preventDefault();try{splitSelected();}catch(err){status(String(err));}}
    else if(e.key==="Delete"){e.preventDefault();try{deleteSelected();}catch(err){status(String(err));}}
  });
  $("save").onclick=()=>download(new Blob([engine.json()],{type:"application/json"}),"project.json");
  $("open").onchange=async()=>{try{const file=$("open").files[0];if(!file)return;const replacement=new BrowserProject(await file.text());stopPlayback();projectGeneration++;for(const src of media.values()){src.animation?.close();URL.revokeObjectURL(src.url);}media.clear();sourceViewer?.clear();generatedCache.clear();clearHistory();engine.free();engine=replacement;document.querySelector(".project-name").textContent=file.name.replace(/\.json$/i,"");frame=0;selected=null;refresh();request();saveDraft();}catch(e){status(String(e));}};
  $("png").onclick=()=>{if(displayedFrame!==frame||busy){status("Wait for the requested preview frame");return;}canvas.toBlob(b=>{if(b)download(b,"frame-"+displayedFrame+".png");},"image/png");};
  $("export").onclick=startExport;
  $("cancel").onclick=()=>exporting?.abort();
  $("apply").onclick=()=>{try{edit(JSON.parse($("edits").value));status("Transaction applied");}catch(e){status(String(e));}};
  $("caption-import").onclick=async()=>{try{
    const file=$("caption-transcript").files[0];if(!file)throw Error("Choose a timed transcript JSON file");
    if(file.size>16*1024*1024)throw Error("Transcript exceeds 16 MiB");
    const generation=projectGeneration,source=await file.text();if(generation!==projectGeneration)throw Error("Project changed during import; try again");
    const font=fonts.get(defaultFont);if(!font)throw Error("Select an available default font in the Fonts tab");
    const opts={prefix:id("speech"),max_words:Number($("caption-count").value),font_id:defaultFont,style:{size_ratio:Number($("caption-size").value)/100,word_pop:Number($("caption-pop").value)/100,shadow_opacity:160,highlight:[1,3,5].map(i=>parseInt($("caption-highlight").value.slice(i,i+2),16))}};
    const ops=JSON.parse(engine.caption_edits(source,JSON.stringify(opts),font,$("caption-source").value,$("caption-experimental").checked));edit(ops);status("Created "+ops.length+" editable caption groups");
  }catch(e){status(String(e));}};
  window.editorTest={getProject:()=>JSON.parse(engine.json()),apply:edit,compositor:comp,compositeCPU:composite_cpu,importFont,flushDraft:()=>saveChain,fontIds:()=>[...fonts.keys()],defaultFont:()=>defaultFont,mixAudio:range=>audio.mix(engine,model(),media,()=>{},undefined,range),readMedia:(key,tick)=>read(media.get(key),tick),deliveryPlan:()=>outputPlan(),deliveryFrame:async(q,mode="fit",f=0)=>{while(busy)await new Promise(r=>setTimeout(r,10));const p=model(),renderer=createDeliveryRenderer(p,q,mode);try{return await deliveryPixels(f,projectGeneration,p,q,undefined,renderer);}finally{renderer.free();}},presets:()=>animationPanel.catalog};
  document.body.dataset.ready="true";
}
// DOM tools are kept on their own route while specialist workflows migrate.
if (canvas) boot().catch(e=>status("Engine initialization failed: "+e));
else startShared().catch(e=>{
  const banner=$("loading");
  banner.textContent="Could not start the editor. "+String(e)+" ";
  const link=document.createElement("a");link.href="tools.html";link.textContent="Open browser tools";
  banner.append(link);
});

async function startShared(){
  await init();
  engine=BrowserProject.standard(1920,1080,10);
  await restoreLocal();
  comp=new BrowserCompositor(composite_cpu_with_alpha,compositor_shader());
  await comp.init();
  const {installHost}=await import("./platform.js");
  // Keep the render variant separate from the editable project and export.
  // The workspace serializes requests. Reuse glyphs across matching frames.
  let draft=null;
  function dropDraft(){
    draft?.renderer.free();
    draft=null;
  }
  installHost({
    library,media,fonts,fontMetadata,audio,bind,read,imageType,model,download,
    draft:()=>engine.json(),
    sync(json){
      const next=new BrowserProject(json);
      engine.free();engine=next;projectGeneration++;
      if(library){
        saveChain=saveChain.catch(()=>{}).then(()=>library.set("draft",json));
        saveChain.catch(e=>status("Draft not saved: "+e));
      }
    },
    reset(){generatedCache.clear();},
    async frame(f,mode,range,size){
      if(comp.mode!==mode)await comp.init(mode);
      const p=model();
      if(!range){
        const [[width,height],divisor]=size??[[p.width,p.height],1];
        if(width===p.width&&height===p.height){
          dropDraft();
          return framePixels(f,projectGeneration);
        }
        if(draft?.engine!==engine||draft.width!==width||draft.height!==height){
          dropDraft();
          const variant=engine.delivery_variant(width,height);
          draft={engine,width,height,renderer:variant};
        }
        const ticks=JSON.parse(engine.frame_ticks(f));
        return sampledPixels(ticks,projectGeneration,{...p,width,height},undefined,draft.renderer,divisor);
      }
      dropDraft();
      const ticks=JSON.parse(engine.delivery_ticks(f,p.fps.num,p.fps.den,range.start,range.end));
      return sampledPixels(ticks,projectGeneration,p);
    },
    mix:range=>audio.mix(engine,model(),media,()=>{},undefined,range),
    save:()=>saveChain
  });
  const ready = new Promise((resolve,reject)=>{
    const timer=setTimeout(()=>reject(Error("Graphics initialization timed out")),45000);
    window.editorReady=()=>{
      const surface=document.querySelector("body > canvas");
      if(!surface)return;
      surface.id="editor";
      surface.setAttribute("aria-label","Video Editor");
      clearTimeout(timer);
      resolve();
    };
  });
  await start_workspace();
  await ready;
  $("loading").remove();
  document.body.dataset.ready="true";
}
