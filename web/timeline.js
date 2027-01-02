// Resolve-inspired timeline. Geometry and snapping remain shared with Rust.
const T=240000;
function node(tag,cls,text){const e=document.createElement(tag);if(cls)e.className=cls;if(text!==undefined)e.textContent=text;return e;}
function stamp(tick){let s=Math.max(0,Math.floor(tick/T));return Math.floor(s/60)+":"+String(s%60).padStart(2,"0");}
export function updateTimelinePlayhead(parent,tick,duration){
 const line=parent.querySelector(".timeline-playhead");const body=parent.querySelector(".ruler-body");
 if(line&&body){const label=body.offsetLeft;line.style.left=(label+body.offsetWidth*Math.max(0,Math.min(1,tick/duration)))+"px";}
}
export function mountTimeline(parent,p,selected,{preview,commit,select,stop,playhead,snap,seek,zoom=1,drop,trackEdit,peaks,thumbnail,rangeEdit}){
 const scrollLeft=parent.scrollLeft,scrollTop=parent.scrollTop;parent.replaceChildren();
 const inner=node("div","timeline-inner");const labelWidth=134;const contentWidth=Math.max(180,parent.clientWidth-labelWidth);
 inner.style.width=(labelWidth+Math.round(contentWidth*zoom))+"px";parent.append(inner);
 const ruler=node("div","timeline-ruler"),rl=node("div","ruler-label","Time"),rb=node("div","ruler-body");
 ruler.append(rl,rb);inner.append(ruler);
 const visibleSeconds=p.duration/T/zoom;const ideal=visibleSeconds/Math.max(2,contentWidth/100);const steps=[.1,.25,.5,1,2,5,10,15,30,60,120,300,600,1800,3600,7200];
 const step=steps.find(v=>v>=ideal)??Math.ceil(ideal/3600)*3600;
 const majorTicks=Math.max(1,Math.round(step*T));const minor=Math.max(1,Math.round(majorTicks/5));
 for(let t=0,i=0;t<=p.duration&&i<5000;t+=minor,i++){const m=node("div","ruler-mark"+(i%5===0?" major":""));m.style.left=(100*t/p.duration)+"%";if(i%5===0)m.append(node("span","",stamp(t)+(step<1?"."+String(Math.floor((t%T)*10/T)):"")));rb.append(m);}
 let scrubbing=null;const seekAt=e=>{const b=rb.getBoundingClientRect();seek(Math.round(Math.max(0,Math.min(1,(e.clientX-b.left)/b.width))*p.duration));};
 rb.onpointerdown=e=>{if(e.button!==0)return;stop();scrubbing=e.pointerId;rb.setPointerCapture(e.pointerId);seekAt(e);};
 rb.onpointermove=e=>{if(e.pointerId===scrubbing)seekAt(e);};
 rb.onpointerup=rb.onpointercancel=e=>{if(e.pointerId===scrubbing)scrubbing=null;};
 if(p.timeline_range&&rangeEdit){
   const range={...p.timeline_range},band=node("div","timeline-range-band");rb.append(band);
   const handles={},lines={};
   const paint=()=>{band.style.left=100*range.start/p.duration+"%";band.style.width=100*(range.end-range.start)/p.duration+"%";
     for(const [which,key] of [["in","start"],["out","end"]]){handles[which].style.left=100*range[key]/p.duration+"%";lines[which].style.left=(labelWidth+(inner.clientWidth-labelWidth)*range[key]/p.duration)+"px";}};
   for(const [which,key] of [["in","start"],["out","end"]]){
     const h=node("button","timeline-range-handle "+which);h.type="button";h.setAttribute("aria-label","Drag timeline "+which+" point");h.title="Drag timeline "+which+" point";rb.append(h);handles[which]=h;
     const line=node("div","timeline-range-line");inner.append(line);lines[which]=line;
     let drag=null;
     h.onpointerdown=e=>{if(e.button!==0)return;e.preventDefault();e.stopPropagation();stop();drag=e.pointerId;h.setPointerCapture(e.pointerId);};
     h.onpointermove=e=>{if(e.pointerId!==drag)return;e.stopPropagation();const b=rb.getBoundingClientRect();if(!b.width)return;const tick=Math.round(Math.max(0,Math.min(1,(e.clientX-b.left)/b.width))*p.duration);const f=Math.round(tick*p.fps.num/(T*p.fps.den)),v=Math.min(p.duration,Math.floor(f*T*p.fps.den/p.fps.num));if(which==="in"?v<range.end:v>range.start){range[key]=v;paint();}};
     h.onpointerup=e=>{if(e.pointerId!==drag)return;e.stopPropagation();drag=null;rangeEdit(range);};
     h.onpointercancel=e=>{if(e.pointerId!==drag)return;drag=null;Object.assign(range,p.timeline_range);paint();};
     h.onkeydown=e=>{if(e.key!=="ArrowLeft"&&e.key!=="ArrowRight")return;e.preventDefault();e.stopPropagation();const f=Math.round(range[key]*p.fps.num/(T*p.fps.den))+(e.key==="ArrowLeft"?-1:1),v=Math.max(0,Math.min(p.duration,Math.floor(f*T*p.fps.den/p.fps.num)));if(which==="in"?v<range.end:v>range.start){range[key]=v;rangeEdit(range);}};
   }
   paint();
 }
 const tracks=[...new Set([...p.clips.map(c=>c.track),...Object.keys(p.tracks??{}).map(Number)])].sort((a,b)=>b-a),rows=new Map();
 const defaults={name:"",visible:true,muted:false,solo:false,locked:false};
 for(const track of tracks){
   const row=node("div","track"),body=node("div","track-body");row.dataset.track=track;
   const settings={...defaults,...p.tracks?.[track]},clips=p.clips.filter(c=>c.track===track),audioOnly=clips.length>0&&clips.every(c=>p.assets[c.asset].kind==="audio");
   const label=node("div","track-label"),name=node("input","track-name");name.value=settings.name||((audioOnly?"A":"V")+" "+track);name.setAttribute("aria-label","Track "+track+" name");name.title="Rename track";name.onchange=()=>trackEdit?.(track,{...settings,name:name.value.trim()});label.append(name);
   const controls=node("div","track-controls");
   for(const [key,short,title,active] of [["visible","V","Video visible",settings.visible],["muted","M","Mute audio",settings.muted],["solo","S","Solo audio",settings.solo],["locked","L","Lock track",settings.locked]]){
      const b=node("button","track-toggle",short);b.type="button";b.title=title+" · track "+track;b.setAttribute("aria-label",title+" track "+track);b.setAttribute("aria-pressed",String(active));b.onclick=()=>trackEdit?.(track,{...settings,[key]:!settings[key]});controls.append(b);
   }
   label.append(controls);row.classList.toggle("track-locked",settings.locked);row.classList.toggle("track-hidden",!settings.visible);row.classList.toggle("track-muted",settings.muted);row.append(label,body);inner.append(row);rows.set(track,body);if(!settings.locked)bindDrop(body,track);
 }
 function bindDrop(body,track){if(!drop)return;body.ondragover=e=>{if(e.dataTransfer.types.includes("application/x-video-editor-asset")){e.preventDefault();e.dataTransfer.dropEffect="copy";body.classList.add("drop-target");}};body.ondragleave=()=>body.classList.remove("drop-target");body.ondrop=e=>{e.preventDefault();body.classList.remove("drop-target");const key=e.dataTransfer.getData("application/x-video-editor-asset");if(!key)return;const box=body.getBoundingClientRect();drop(key,Math.round(Math.max(0,Math.min(1,(e.clientX-box.left)/box.width))*p.duration),track);};}
 if(!tracks.length){const empty=node("div","timeline-empty","Drop media here or insert it from the media pool.");inner.append(empty);bindDrop(empty,0);}
 for(const c of p.clips){
   const row=rows.get(c.track),asset=p.assets[c.asset],el=node("button","clip"+(selected===c.id?" selected":""),asset.path);el.type="button";el.dataset.clipId=c.id;el.dataset.kind=asset.kind;el.dataset.generated=String(!!asset.generator);el.title=asset.path+" · Drag to move; drag either edge to trim. Shift disables snapping.";el.setAttribute("aria-label",asset.path+" clip");
   const envelope=c.streams==="video"?null:peaks?.(c.asset);if(envelope)el.append(waveform(envelope,c));else if(c.streams!=="audio"&&asset.kind!=="audio"){const thumb=thumbnail?.(c.asset);if(thumb){const im=node("img","clip-thumb");im.src=thumb;im.alt="";el.prepend(im);}}
   const set=(start,duration)=>{el.style.left=100*start/p.duration+"%";el.style.width=100*duration/p.duration+"%";};set(c.start,c.duration);
   for(const [kind,cls] of [["trim_start","left"],["trim_end","right"]]){const h=node("span","trim-handle "+cls);h.dataset.kind=kind;h.setAttribute("aria-hidden","true");el.append(h);}
   let drag=null;
   el.onpointerdown=e=>{if(e.button!==0)return;e.stopPropagation();stop();if(p.tracks?.[c.track]?.locked){select(c.id);return;}drag={id:e.pointerId,x:e.clientX,y:e.clientY,kind:e.target.closest(".trim-handle")?.dataset.kind??"move",last:null,moved:false,scroll:parent.scrollLeft};el.setPointerCapture(e.pointerId);};
   el.onpointermove=e=>{
      if(!drag||drag.id!==e.pointerId)return;
      const dx=e.clientX-drag.x+parent.scrollLeft-drag.scroll,dy=e.clientY-drag.y;if(!drag.moved&&Math.hypot(dx,dy)<3)return;drag.moved=true;
      const width=row.getBoundingClientRect().width;if(width<=0)return;
      const base=drag.kind==="trim_end"?c.start+c.duration:c.start,desired=Math.round(base+dx*p.duration/width);
      let target=c.track;if(drag.kind==="move"){let distance=Infinity;for(const [t,r] of rows){if(p.tracks?.[t]?.locked)continue;const b=r.getBoundingClientRect(),d=Math.abs(e.clientY-(b.top+b.height/2));if(d<distance){distance=d;target=t;}}}
      try{drag.last=preview(c.id,drag.kind,desired,target,Math.round(8*p.duration/width),playhead(),snap()&&!e.shiftKey);set(drag.last.start,drag.last.duration);el.style.transform=drag.kind==="move"?"translateY("+((rows.get(drag.last.track).getBoundingClientRect().top-row.getBoundingClientRect().top))+"px)":"";el.classList.add("dragging");}
      catch(e){drag.last=null;console.warn("Timeline drag",e);}
   };
   const end=e=>{if(!drag||drag.id!==e.pointerId)return;const d=drag;drag=null;el.classList.remove("dragging");el.style.transform="";set(c.start,c.duration);if(d.moved&&d.last&&e.type==="pointerup"){commit(d.last.edit,c.id);}else if(e.type==="pointerup"){select(c.id);}};
   el.onpointerup=end;el.onpointercancel=end;el.onclick=e=>{if(e.detail===0)select(c.id);};row.append(el);
 }
 inner.append(node("div","timeline-playhead"));parent.scrollLeft=scrollLeft;parent.scrollTop=scrollTop;updateTimelinePlayhead(parent,playhead(),p.duration);
}

function waveform(envelope,clip){
 const c=node("canvas","clip-waveform");c.width=512;c.height=25;c.setAttribute("aria-hidden","true");const ctx=c.getContext("2d");
 const bins=envelope.values.length/2,frames=envelope.frames;if(!bins||!frames)return c;
 const from=clip.source_in/5,to=(clip.source_in+clip.duration)/5;
 ctx.fillStyle="#b1d8be";ctx.globalAlpha=.8;
 for(let x=0;x<c.width;x++){
  let a=Math.floor((from+(to-from)*x/c.width)*bins/frames),b=Math.ceil((from+(to-from)*(x+1)/c.width)*bins/frames);
  if(a>=bins||b<=0)continue;a=Math.max(0,a);b=Math.min(bins,Math.max(a+1,b));
  let lo=0,hi=0;for(let i=a;i<b;i++){lo=Math.min(lo,envelope.values[2*i]);hi=Math.max(hi,envelope.values[2*i+1]);}
  const y=(1-hi)*c.height/2,height=Math.max(1,(hi-lo)*c.height/2);ctx.fillRect(x,y,1,height);
 }
 return c;
}
