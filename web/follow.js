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
    if(!rect)return;
    const [l,t,a,b]=rect;
    ctx.strokeStyle="#fff";ctx.lineWidth=1.5;
    ctx.shadowColor="#000";ctx.shadowBlur=2;
    ctx.strokeRect(l*w,t*h,a*w,b*h);
    if(path){
      ctx.strokeStyle="#56f6c9";
      ctx.beginPath();
      for(const pt of path.points)ctx.lineTo(pt.x*w,pt.y*h);
      ctx.stroke();
      const last=path.points.at(-1);
      ctx.strokeRect((last.x-a/2)*w,(last.y-b/2)*h,a*w,b*h);
    }
  }
  const note=node(root,"p","Pause on the subject, load the frame, then drag over a distinctive detail.");
  note.className="hint";
  note.setAttribute("role","status");
  const controls=row();
  const label=node(controls,"label","Frames");
  const frames=node(label,"input");frames.type="number";frames.min=2;frames.max=600;frames.value=30;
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
    reset();base=null;origin=null;rect=null;ctx.clearRect(0,0,w,h);
    await run(async read=>{
      pixels(await read(f));
      first=f;
      base=small.getImageData(0,0,w,h);draw();
      const last=Math.ceil((clip.start+clip.duration)*p.fps.num/(240000*p.fps.den))-1;
      frames.max=Math.min(600,last-first+1);
      frames.value=Math.min(30,Number(frames.max));
      note.textContent="Frame "+f+" · Drag a box over a detail to follow.";
    });
  });
  const track=button(buttons,"Track forward",async()=>{
    if(!valid()||!rect||!frames.reportValidity()||!frames.value)throw Error("Choose a box and frame count.");
    reset();
    await run(async(read,progress)=>{
      const n=Number(frames.value);
      const tracker=engine.begin_tracking(first,JSON.stringify(rect),pixels(await read(first)));
      try{
        for(let i=1;i<n;i++){
          progress("Tracking "+(i+1)+" / "+n);
          if(!tracker.step(pixels(await read(first+i))))break;
          if(i%4===0)await new Promise(r=>setTimeout(r,0));
        }
        path=JSON.parse(tracker.path());
        draw();
        const count=path.points.length;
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
        note.textContent=count+" of "+n+" frames tracked. "+(path.stop?
          path.stop+" at frame "+(first+count)+". Check the partial path before applying.":"Mint shows the path and last box.");
      }finally{tracker.free()}
    });
    apply.disabled=!plan;review.disabled=!path;
  });
  const review=button(buttons,"View last match",()=>seek(first+path.points.length-1));
  const apply=button(buttons,"Apply track",()=>{
    if(!valid()||!plan)throw Error("Project changed. Track again.");
    edit(plan);
  });
  function reset(){
    plan=null;path=null;apply.disabled=true;review.disabled=true;track.disabled=!rect;draw();
  }
  frames.oninput=destination.onchange=()=>{reset();if(rect)note.textContent="Track again with the new settings."};
  reset();
  function point(e){
    const b=surface.getBoundingClientRect();
    const clamp=v=>Math.min(1,Math.max(0,v));
    return [clamp((e.clientX-b.left)/b.width),clamp((e.clientY-b.top)/b.height)];
  }
  surface.onpointerdown=e=>{
    if(!base||e.button!==0)return;
    surface.setPointerCapture(e.pointerId);
    origin=point(e);rect=null;reset();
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
    if(!ok)rect=null;
    reset();
    note.textContent=ok?"Track forward from frame "+first+". Review before applying.":"Choose a larger detail up to half the frame in each direction.";
  };
  surface.onpointercancel=()=>{origin=null;rect=null;reset()};
}
