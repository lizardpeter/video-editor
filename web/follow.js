// Work on the rendered composition so tracking includes all source transforms.
import {frameTick} from "./timeline-range.js";

export function mountFollow(root,{p,clip,engine,current,run,edit,seek,valid}) {
  const id=clip.id;
  const node=(parent,tag,text="")=>{
    const el=document.createElement(tag);
    el.textContent=text;
    parent.append(el);
    return el;
  };
  const row=()=>{const el=node(root,"div");el.className="surface-actions shot-tools";return el};
  const button=(parent,text,fn)=>{
    const el=node(parent,"button",text);
    el.type="button";
    el.onclick=async()=>{try{await fn()}catch(e){note.textContent=String(e)}};
    return el;
  };
  let first,rect,origin,plan=null,path=null,base=null;
  let shown,initial,initialImage,correction=false;
  const guides=new Map();
  const [w,h]=engine.tracking_size();
  const surface=node(root,"canvas");
  surface.width=w;surface.height=h;
  surface.className="track-box";
  surface.setAttribute("aria-label","Drag over the detail to track");
  const ctx=surface.getContext("2d");
  const buf=document.createElement("canvas");
  buf.width=w;buf.height=h;
  const small=buf.getContext("2d",{willReadFrequently:true});
  const large=document.createElement("canvas");

  let full;
  function pixels(rgba){
    if(!full){
      large.width=p.width;large.height=p.height;
      full=large.getContext("2d");
    }
    full.putImageData(new ImageData(new Uint8ClampedArray(rgba),p.width,p.height),0,0);
    small.clearRect(0,0,w,h);
    small.drawImage(large,0,0,w,h);
    const data=small.getImageData(0,0,w,h).data;
    const rgb=new Uint8Array(w*h*3);
    for(let j=0,i=0;j<data.length;j+=4){
      rgb[i++]=data[j];rgb[i++]=data[j+1];rgb[i++]=data[j+2];
    }
    return rgb;
  }
  function draw(){
    if(!base)return;
    ctx.putImageData(base,0,0);
    ctx.lineWidth=1.5;
    ctx.shadowColor="#000";ctx.shadowBlur=2;
    if(path){
      const missing=new Set(path.interpolated);
      for(let i=1;i<path.points.length;i++){
        const prev=path.points[i-1],pt=path.points[i];
        ctx.strokeStyle=missing.has(first+i)||missing.has(first+i-1)?"#ffc05f":"#56f6c9";
        ctx.beginPath();
        ctx.moveTo(prev.x*w,prev.y*h);ctx.lineTo(pt.x*w,pt.y*h);
        ctx.stroke();
      }
      const index=shown-first,pt=path.points[index];
      if(pt){
        const [a,b]=path.sizes[index];
        ctx.strokeStyle=missing.has(shown)?"#ffc05f":"#56f6c9";
        ctx.strokeRect((pt.x-a/2)*w,(pt.y-b/2)*h,a*w,b*h);
      }
    }
    if(rect&&(!path||correction)){
      const [l,t,a,b]=rect;
      ctx.strokeStyle="#fff";
      ctx.strokeRect(l*w,t*h,a*w,b*h);
    }
  }
  const note=node(root,"p","Pause on the subject, load the frame, then drag over a distinctive detail.");
  note.className="hint";
  note.setAttribute("role","status");
  const controls=row();
  const label=node(controls,"label","Frames");
  const frames=node(label,"input");frames.type="number";frames.min=2;frames.max=600;frames.value=30;
  const retry=node(node(controls,"label","Retry frames"),"input");
  retry.type="number";retry.min=0;retry.max=12;retry.value=0;retry.required=true;
  retry.title="Missing frames to bridge only after a new match. Zero stops on loss.";
  const destination=node(node(controls,"label","Result"),"select");
  destination.add(new Option("Feathered spotlight","spotlight"));
  destination.add(new Option("Opaque rectangle","cover"));
  for(const c of p.clips){
    if(c.track>clip.track && !c.surface && p.assets[c.asset].kind!=="audio" && !p.tracks?.[c.track]?.locked && p.tracks?.[c.track]?.visible!==false)
      destination.add(new Option("Attach to "+c.id,"attach:"+c.id));
  }
  const buttons=row();
  button(buttons,"Load frame",async()=>{
    if(!valid())throw Error("Select the shot again.");
    const f=current();
    if(frameTick(f,p)<clip.start||frameTick(f+1,p)>=clip.start+clip.duration)
      throw Error("Choose a frame inside this shot with at least two frames left.");
    guides.clear();initial=null;initialImage=null;correction=false;base=null;origin=null;rect=null;reset();ctx.clearRect(0,0,w,h);
    await run(async read=>{
      pixels(await read(f));
      shown=first=f;
      initialImage=base=small.getImageData(0,0,w,h);
      const last=Math.ceil((clip.start+clip.duration)*p.fps.num/(240000*p.fps.den))-1;
      frames.max=Math.min(600,last-first+1);
      frames.value=Math.min(30,Number(frames.max));
      at.value=f+1;reset();
      note.textContent="Frame "+f+" · Drag a box over a detail to follow.";
    });
  });
  const guideRow=row();
  const at=node(node(guideRow,"label","Inspect frame"),"input");
  at.type="number";at.required=true;
  const inspect=button(guideRow,"Inspect",async()=>{
    if(!valid()||!at.reportValidity())return;
    const f=Number(at.value);
    await run(async read=>{
      pixels(await read(f));
      shown=f;correction=true;origin=null;
      base=small.getImageData(0,0,w,h);
      rect=guides.get(f)??null;
      apply.disabled=true;track.disabled=true;
      draw();
      note.textContent="Frame "+f+(path?.interpolated.includes(f)?" · Estimated position.":" ·")+" Drag a new box to correct this frame, or return to start.";
    });
  });
  const back=button(guideRow,"Return to start",()=>{
    restore();
    apply.disabled=!plan;track.disabled=!initial;
    note.textContent=plan?"Review the path before applying.":"Track forward from frame "+first+".";
  });
  const guideList=row();
  function restore(){
    shown=first;base=initialImage;rect=initial;correction=false;origin=null;draw();
  }
  function list(){
    guideList.replaceChildren();
    for(const f of [...guides.keys()].sort((a,b)=>a-b)){
      button(guideList,"Remove "+f,()=>{
        guides.delete(f);restore();reset();
        note.textContent="Removed correction at frame "+f+". Track again.";
      });
    }
  }
  const track=button(buttons,"Track forward",async()=>{
    if(!valid()||!initial||!frames.reportValidity()||!frames.value||!retry.reportValidity())throw Error("Choose a box and frame count.");
    if([...guides.keys()].some(f=>f>=first+Number(frames.value)))
      throw Error("Remove corrections outside the selected frames or extend the pass.");
    reset();
    await run(async(read,progress)=>{
      const n=Number(frames.value);
      const tracker=engine.begin_guided(first,JSON.stringify(initial),pixels(await read(first)),Number(retry.value));
      try{
        const pending=[...guides.keys()].sort((a,b)=>a-b);
        let active=true;
        for(let i=1;i<n;i++){
          progress("Tracking "+(i+1)+" / "+n);
          const f=first+i;
          if(pending[0]===f){
            pending.shift();
            const rgb=pixels(await read(f));
            engine.correct_tracking(tracker,JSON.stringify({frame:f,rect:guides.get(f)}),rgb);
            active=true;
          }else if(active){
            active=tracker.step(pixels(await read(f)));
            if(!active&&!pending.length)break;
          }
          if(i%4===0)await new Promise(r=>setTimeout(r,0));
        }
        path=JSON.parse(tracker.path());
        draw();
        const count=path.points.length;
        at.value=path.interpolated[0]??Math.min(first+n-1,first+count);
        if(count<2)throw Error("Lost the detail immediately. Try a higher contrast area.");
        let top=clip.track;
        for(const c of p.clips)top=Math.max(top,c.track);
        while(p.tracks?.[top+1]?.locked||p.tracks?.[top+1]?.visible===false)top++;
        const mode=destination.value;
        const out=mode.startsWith("attach:")?{mode:"attach",target:mode.slice(7)}:
          mode==="cover"?{mode,track:top+1}:
          {mode,track:top+1,opacity:0.6,feather:Math.min(.025,Math.min(rect[2],rect[3])/5)};
        const name="follow-"+crypto.randomUUID();
        plan=JSON.parse(engine.tracking_edits(tracker,id,name,JSON.stringify(out)));
        const estimated=path.interpolated.length;
        note.textContent=(count-estimated)+" of "+n+" frames tracked. "+
          (estimated?estimated+" estimated in amber. ":"")+(path.stop?
          path.stop+" at frame "+(first+count)+". Check the partial path before applying.":"Inspect a frame to check or correct its box.");
      }finally{tracker.free()}
    });
    apply.disabled=!plan;review.disabled=!path;
  });
  const review=button(buttons,"View last match",async()=>{
    const f=first+path.points.length-1;
    restore();
    await run(async read=>{
      pixels(await read(f));
      base=small.getImageData(0,0,w,h);shown=f;draw();
      track.disabled=true;apply.disabled=!plan;
    });
    seek(f);
    note.textContent="Last match at "+f+". Return to start to change the initial box.";
  });
  const apply=button(buttons,"Apply track",()=>{
    if(!valid()||!plan)throw Error("Project changed. Track again.");
    edit(plan);
  });
  function reset(){
    plan=null;path=null;apply.disabled=true;review.disabled=true;track.disabled=!initial||correction;
    at.min=first+1;at.max=first+Number(frames.value)-1;
    at.disabled=inspect.disabled=back.disabled=!initial;
    list();draw();
  }
  frames.oninput=destination.onchange=retry.oninput=()=>{
    restore();reset();
    if(initial)note.textContent="Track again with the new settings.";
  };
  reset();
  function point(e){
    const b=surface.getBoundingClientRect();
    const clamp=v=>Math.min(1,Math.max(0,v));
    return [clamp((e.clientX-b.left)/b.width),clamp((e.clientY-b.top)/b.height)];
  }
  surface.onpointerdown=e=>{
    if(!base||e.button!==0||(!correction&&shown!==first))return;
    surface.setPointerCapture(e.pointerId);
    origin=point(e);rect=null;apply.disabled=true;track.disabled=true;
  };
  surface.onpointermove=e=>{
    if(!origin)return;
    const [x,y]=point(e),[l,t]=origin;
    rect=[Math.min(x,l),Math.min(y,t),Math.abs(x-l),Math.abs(y-t)];
    draw();
  };
  surface.onpointerup=e=>{
    if(!origin)return;
    surface.onpointermove(e);origin=null;
    const ok=rect[2]*w>=7&&rect[3]*h>=7&&rect[2]<=.5&&rect[3]<=.5;
    if(!ok){
      if(correction)rect=guides.get(shown)??null;
      else restore();
      track.disabled=!initial||correction;apply.disabled=!plan||correction;draw();
      note.textContent="Choose a detail at least 7 pixels across, up to half the frame.";
      return;
    }
    if(correction){
      const f=shown;guides.set(f,rect);
      restore();reset();
      note.textContent="Saved correction at frame "+f+". Track forward to update the path.";
      return;
    }
    initial=rect;
    reset();
    note.textContent="Track forward from frame "+first+". Review before applying.";
  };
  surface.onpointercancel=()=>{restore();reset()};
}
