// Pointer interactions delegate snapping and edit semantics to Rust.
export function mountTimeline(parent,p,selected,{preview,commit,select,stop,playhead,snap}){
 parent.replaceChildren();
 const tracks=[...new Set(p.clips.map(c=>c.track))].sort((a,b)=>a-b);
 const rows=new Map();
 for(const track of tracks){const row=document.createElement("div");row.className="track";row.dataset.track=track;parent.append(row);rows.set(track,row);}
 for(const c of p.clips){
   const row=rows.get(c.track),el=document.createElement("button");el.type="button";el.className="clip"+(selected===c.id?" selected":"");el.textContent=c.id;el.title="Drag to move; drag either edge to trim. Shift disables snapping.";
   const set=(start,duration)=>{el.style.left=100*start/p.duration+"%";el.style.width=100*duration/p.duration+"%";};set(c.start,c.duration);
   for(const [kind,cls] of [["trim_start","left"],["trim_end","right"]]){const h=document.createElement("span");h.className="trim-handle "+cls;h.dataset.kind=kind;h.setAttribute("aria-hidden","true");el.append(h);}
   let drag=null;
   el.onpointerdown=e=>{if(e.button!==0)return;e.stopPropagation();stop();drag={id:e.pointerId,x:e.clientX,y:e.clientY,kind:e.target.dataset.kind||"move",last:null,moved:false};el.setPointerCapture(e.pointerId);};
   el.onpointermove=e=>{
      if(!drag||drag.id!==e.pointerId)return;
      const dx=e.clientX-drag.x,dy=e.clientY-drag.y;if(!drag.moved&&Math.hypot(dx,dy)<4)return;drag.moved=true;
      const width=row.getBoundingClientRect().width;if(width<=0)return;
      const base=drag.kind==="trim_end"?c.start+c.duration:c.start;
      const desired=Math.round(base+dx*p.duration/width);
      let target=c.track;if(drag.kind==="move"){let distance=Infinity;for(const [t,r] of rows){const b=r.getBoundingClientRect(),d=Math.abs(e.clientY-(b.top+b.height/2));if(d<distance){distance=d;target=t;}}}
      try{drag.last=preview(c.id,drag.kind,desired,target,Math.round(8*p.duration/width),playhead(),snap()&&!e.shiftKey);set(drag.last.start,drag.last.duration);el.style.transform=drag.kind==="move"?"translateY("+((rows.get(drag.last.track).getBoundingClientRect().top-row.getBoundingClientRect().top))+"px)":"";el.classList.add("dragging");}
      catch{drag.last=null;}
   };
   const end=e=>{if(!drag||drag.id!==e.pointerId)return;const d=drag;drag=null;el.classList.remove("dragging");el.style.transform="";set(c.start,c.duration);if(d.moved&&d.last&&e.type==="pointerup"){commit(d.last.edit,c.id);}else if(e.type==="pointerup"){select(c.id);}};
   el.onpointerup=end;el.onpointercancel=end;el.onclick=e=>{if(e.detail===0)select(c.id);};row.append(el);
 }
}
