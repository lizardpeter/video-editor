import {pack_mask,unpack_mask} from "./pkg/video_editor.js";
import {frameTick} from "./timeline-range.js";
import {selectObject,paint,followPoint,moveStrokes,consistent,replaceFrame} from "./rotoscope.js";

const waitPaint=()=>new Promise(resolve=>setTimeout(resolve,0));
function node(parent,tag,text="",cls=""){
  const el=document.createElement(tag);
  el.className=cls;el.textContent=text;parent.append(el);return el;
}
function button(parent,text,action,cls){
  const b=node(parent,"button",text,cls);b.type="button";b.onclick=action;return b;
}

export function mountRoto(root,api){
  const {clip,edit}=api;
  node(root,"p",clip.roto?clip.roto.frames.length+" masks saved · "+(clip.roto.invert?"Background":"Foreground"):
    "Click a subject, refine its outline and place it in front of a title.","hint");
  button(root,clip.roto?"Edit masks":"Open rotoscope",()=>openPanel(api),"primary");
  if(clip.roto)button(root,"Remove masks",()=>edit([{op:"set_roto",id:clip.id,roto:null}]));
}

function openPanel({p,clip,current,valid,run,edit,readSource,sourceTick,newId}){
  const dialog=node(document.body,"dialog","","roto");
  dialog.setAttribute("aria-label","Rotoscope");
  dialog.onclose=()=>dialog.remove();
  dialog.onkeydown=e=>{
    e.stopPropagation();
    if((e.metaKey||e.ctrlKey)&&e.key.toLowerCase()==="z"){e.preventDefault();undo.click()}
  };
  const header=node(dialog,"div","","roto-bar");
  node(header,"strong","Rotoscope");
  const count=node(header,"span","","muted");
  let busy=false,stop=false;
  const close=button(header,"Discard",()=>{if(busy)stop=true;else dialog.close()});
  dialog.oncancel=e=>{if(busy){stop=true;e.preventDefault()}};
  const tools=node(dialog,"div","","roto-bar");
  const modes=[];
  let mode="Select",brush=null;
  const choose=name=>{
    mode=name;
    for(const b of modes)b.setAttribute("aria-pressed",String(b.textContent===mode));
    radius.disabled=mode==="Select";
  };
  for(const name of ["Select","Paint in","Paint out"])
    modes.push(button(tools,name,()=>choose(name)));
  const size=node(tools,"label","Radius ");
  const radius=node(size,"input");radius.type="range";radius.min=1;radius.max=48;radius.value=8;
  const undo=button(tools,"Undo stroke",()=>{
    if(busy||brush||!history.length)return;
    const old=history.pop();frames=old.frames;strokes=old.strokes;point=old.point;alpha=old.alpha;
    draw();note.textContent="Last change undone.";
  });
  const view=node(tools,"select");view.setAttribute("aria-label","Mask view");
  for(const v of ["Overlay","Matte","Cutout","Source"])view.add(new Option(v,v));
  const stage=node(dialog,"div","","roto-stage");
  const canvas=node(stage,"canvas");
  canvas.setAttribute("aria-label","Click to select or drag to paint");
  const ctx=canvas.getContext("2d");
  const raw=document.createElement("canvas"),small=raw.getContext("2d",{willReadFrequently:true});
  const full=document.createElement("canvas"),fc=full.getContext("2d");
  const note=node(dialog,"p","Loading source…","hint");note.setAttribute("role","status");
  const controls=node(dialog,"div","","roto-bar");
  const prev=button(controls,"‹",()=>navigate(shown-1));
  prev.setAttribute("aria-label","Previous mask frame");
  const at=node(node(controls,"label","Frame "),"input");
  at.type="number";at.required=true;
  const first=Math.ceil(clip.start*p.fps.num/(240000*p.fps.den));
  const last=Math.ceil((clip.start+clip.duration)*p.fps.num/(240000*p.fps.den))-1;
  at.min=first;at.max=last;
  const next=button(controls,"›",()=>navigate(shown+1));
  next.setAttribute("aria-label","Next mask frame");
  button(controls,"Go",()=>{if(at.reportValidity())navigate(Number(at.value))});
  const steps=node(node(controls,"label","Steps "),"input");
  steps.type="number";steps.min=1;steps.max=300;steps.value=30;steps.required=true;
  const back=button(controls,"Track backward",()=>track(-1));
  const forward=button(controls,"Track forward",()=>track(1));
  const clear=button(controls,"Clear frame",()=>{
    remember();
    frames=replaceFrame(frames,{...windowAt(shown),alpha:null}).filter(f=>f.alpha);
    alpha=null;point=null;strokes=[];draw();note.textContent="Frame cleared.";
  });
  const footer=node(dialog,"div","","roto-bar");
  const inverse=node(node(footer,"label","Invert "),"input");inverse.type="checkbox";inverse.checked=!!clip.roto?.invert;
  const destination=node(footer,"select");destination.setAttribute("aria-label","Mask destination");
  destination.add(new Option("New foreground layer","copy"));
  destination.add(new Option("Mask selected clip","clip"));
  destination.value=clip.roto?"clip":"copy";
  const outside=node(footer,"select");outside.setAttribute("aria-label","Outside masked frames");
  outside.add(new Option("Transparent outside range","hide"));
  outside.add(new Option("Original outside range","keep"));
  outside.value=clip.roto?.passthrough?"keep":"hide";
  destination.onchange=()=>{outside.value=destination.value==="copy"?"hide":"keep"};
  const apply=button(footer,"Apply masks",commit,"primary");
  let frames=clip.roto?.frames.slice()??[],shown=Math.max(first,Math.min(last,current()));
  let w=clip.roto?.width,h=clip.roto?.height,base,alpha,point,strokes=[],history=[];
  const maxFrames=()=>Math.min(600,Math.floor(96*1024*1024/(w*h)));
  function windowAt(f){
    const t=frameTick(f,p);
    const start=sourceTick(t);
    const end=frameTick(f+1,p)>=clip.start+clip.duration?
      sourceTick(clip.start+clip.duration-1)+1:sourceTick(frameTick(f+1,p));
    if(end<=start)throw Error("No source time in this frame.");
    return {start,end};
  }
  function remember(){
    history.push({frames,point,strokes,alpha});
    if(history.length>12)history.shift();
  }
  function draw(){
    if(!base)return;
    const img=new ImageData(base.data.slice(),w,h),data=img.data;
    if(alpha&&view.value!=="Source"){
      for(let k=0;k<alpha.length;k++){
        const a=inverse.checked?255-alpha[k]:alpha[k],i=k*4;
        if(view.value==="Matte"){data[i]=data[i+1]=data[i+2]=a;data[i+3]=255}
        else if(view.value==="Cutout")data[i+3]=data[i+3]*a/255;
        else{
          const q=a/510;
          data[i]*=1-q;data[i+1]=data[i+1]*(1-q)+236*q;data[i+2]=data[i+2]*(1-q)+194*q;
        }
      }
    }
    ctx.putImageData(img,0,0);
    if(view.value==="Overlay"&&point){
      ctx.beginPath();ctx.arc(point.x,point.y,4,0,Math.PI*2);
      ctx.lineWidth=3;ctx.strokeStyle="#13191d";ctx.stroke();
      ctx.lineWidth=1.5;ctx.strokeStyle="#fff";ctx.stroke();
    }
    count.textContent=frames.length+" masked · "+first+"–"+last;
    at.value=shown;
    back.disabled=!point||shown===first;forward.disabled=!point||shown===last;
    prev.disabled=shown===first;next.disabled=shown===last;
    apply.disabled=!frames.length;clear.disabled=!alpha;undo.disabled=!history.length;
  }
  view.onchange=inverse.onchange=draw;
  function write(mask){
    const entry={...windowAt(shown),alpha:pack_mask(mask)};
    const updated=replaceFrame(frames,entry);
    if(updated.length>maxFrames()||updated.reduce((n,f)=>n+f.alpha.length,0)>16*1024*1024)
      throw Error("Mask budget reached. Apply these frames and split longer shots.");
    alpha=mask;frames=updated;
  }
  function busyState(value){
    busy=value;
    for(const item of [stage,tools,controls,footer])item.inert=value;
    close.textContent=value?"Stop":"Discard";
  }
  async function work(action){
    if(busy||brush)return;
    stop=false;busyState(true);
    try{if(!valid())throw Error("Project changed. Reopen the shot.");await action()}
    catch(e){note.textContent=String(e)}
    finally{busyState(false);draw()}
  }
  async function load(f){
    const tick=sourceTick(frameTick(f,p));
    const {src_width:sw,src_height:sh,rgba}=await readSource(tick);
    if(!w){
      const scale=Math.min(1,512/Math.max(sw,sh));
      w=Math.max(1,Math.round(sw*scale));h=Math.max(1,Math.round(sh*scale));
    }
    if(!base){
      canvas.width=raw.width=w;canvas.height=raw.height=h;
      canvas.style.width="min(100%, "+(49*w/h)+"vh, "+(510*w/h)+"px)";
    }
    full.width=sw;full.height=sh;
    fc.putImageData(new ImageData(new Uint8ClampedArray(rgba),sw,sh),0,0);
    small.clearRect(0,0,w,h);small.drawImage(full,0,0,w,h);
    base=small.getImageData(0,0,w,h);
    shown=f;point=null;strokes=[];history=[];
    const saved=frames.find(k=>k.start<=tick&&tick<k.end);
    alpha=saved?unpack_mask(saved.alpha,w*h):null;
    draw();
  }
  function navigate(f){
    if(f<first||f>last)return;
    return work(async()=>{
      await run(async()=>load(f));
      note.textContent=alpha?"Paint to refine this frame or select a subject to start a new pass.":
        "Click inside an object to select it. Paint in or out to refine the selection.";
    });
  }
  function track(direction){
    if(!point||!steps.reportValidity()||brush)return;
    const n=Math.min(Number(steps.value),direction>0?last-shown:shown-first);
    work(async()=>{
      let done=0;
      await run(async(_,progress,signal)=>{
        for(let i=1;i<=n;i++){
          if(stop||signal.aborted)break;
          progress(note.textContent="Tracking "+i+" / "+n);
          const before={base,shown,point,alpha,strokes,history};
          const f=shown+direction;
          try{
            await load(f);
            const a=before.base.data,b=base.data;
            const prompt=followPoint(a,b,w,h,before.point);
            const delta={x:prompt.x-before.point.x,y:prompt.y-before.point.y};
            const mask=await selectObject(raw,prompt);
            if(stop||signal.aborted)throw Error("Tracking stopped. Review the completed frames.");
            const carried=moveStrokes(before.strokes,a,b,w,h,delta);
            for(const s of carried)paint(mask,w,h,s);
            if(!consistent(before.alpha,mask,w,h,delta))
              throw Error("Selection changed at frame "+f+". Go there and select the subject again.");
            write(mask);strokes=carried;point=prompt;draw();done++;
          }catch(e){
            ({base,shown,point,alpha,strokes,history}=before);small.putImageData(base,0,0);
            throw e;
          }
          await waitPaint();
        }
      });
      note.textContent="Tracked "+done+" more frames. Review the mask before applying.";
    });
  }
  function coord(e){
    const r=canvas.getBoundingClientRect();
    return {x:Math.max(0,Math.min(w-1,Math.floor((e.clientX-r.left)*w/r.width))),
      y:Math.max(0,Math.min(h-1,Math.floor((e.clientY-r.top)*h/r.height)))};
  }
  canvas.onpointerdown=e=>{
    if(!base||busy||brush||e.button!==0)return;
    const pt=coord(e);
    if(mode==="Select"){
      work(async()=>{
        note.textContent="Selecting locally…";
        const mask=await selectObject(raw,pt);
        if(stop)return;
        remember();write(mask);point=pt;strokes=[];
        note.textContent="Refine with a brush or track from this frame.";
      });
    }else{
      canvas.setPointerCapture(e.pointerId);
      brush={points:[pt],radius:Number(radius.value),value:mode==="Paint in"?255:0};
      remember();alpha=alpha?.slice()??new Uint8Array(w*h);
      paint(alpha,w,h,brush);draw();
    }
  };
  canvas.onpointermove=e=>{
    if(!brush)return;
    const pt=coord(e),last=brush.points.at(-1);
    if(last.x===pt.x&&last.y===pt.y)return;
    brush.points.push(pt);paint(alpha,w,h,{...brush,points:[last,pt]});draw();
  };
  canvas.onpointercancel=()=>{if(brush){brush=null;undo.click()}};
  canvas.onpointerup=e=>{
    if(!brush)return;
    canvas.onpointermove(e);
    try{
      write(alpha);
      strokes=[...strokes,brush];brush=null;
      note.textContent=point?"Brush corrections will follow the next tracking pass.":"Painted this frame. Use Select to begin tracking.";
    }catch(e){canvas.onpointercancel();note.textContent=String(e)}
    draw();
  };
  function commit(){
    try{
      if(brush)return;
      if(!valid()||!frames.length)throw Error("Select a subject first.");
      const roto={width:w,height:h,frames,invert:inverse.checked,passthrough:outside.value==="keep"};
      const ops=[];
      let id=clip.id;
      if(destination.value==="copy"){
        id=newId();
        let track=Math.max(clip.track+2,...p.clips.map(c=>c.track+1));
        while(p.tracks?.[track]?.locked||p.tracks?.[track]?.visible===false)track++;
        // Do not copy linked narration, audio processing or paired transition metadata.
        const copy={...clip,id,track,gain:0,roto};
        delete copy.audio_effects;
        copy.effects=(copy.effects??[]).map(({edge,...fx})=>fx);
        ops.push({op:"add_clip",clip:copy});
      }else ops.push({op:"set_roto",id,roto});
      edit(ops);dialog.close();
    }catch(e){note.textContent=String(e)}
  }
  apply.disabled=undo.disabled=clear.disabled=back.disabled=forward.disabled=true;
  choose(mode);dialog.showModal();
  if(first>last){note.textContent="Clip does not contain a timeline frame.";apply.disabled=true;return}
  navigate(shown);
}
