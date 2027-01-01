// The analysis is disposable. Accepted cues and generated layers are project data.
import {rhythm_analysis} from "./pkg/video_editor.js";
const T=240000;
let analysis=null,signature="",current=null;
const fingerprint=p=>JSON.stringify({...p,markers:[]});
export function clearRhythm(){analysis=null;signature="";current=null;}
export function updateRhythm(){current?.();}
export function rhythmPanel(root,{p,clip,engine,read,edit,seek,tick,status,valid}){
  root.classList.add("rhythm");
  const marks=p.markers||[];
  const estimate=analysis&&signature===fingerprint(p)?analysis:null;
  const make=(tag,text,parent=root)=>{
    const el=document.createElement(tag);if(text)el.textContent=text;parent.append(el);return el;
  };
  const action=(parent,name,fn)=>{
    const el=make("button",name,parent);el.type="button";
    el.onclick=async()=>{try{await fn()}catch(e){status(String(e))}};return el;
  };
  const put=markers=>edit([{op:"set_markers",markers:markers.sort((a,b)=>a.tick-b.tick)}]);
  const frameAt=t=>Math.round(t*p.fps.num/(T*p.fps.den));
  const heading=make("div",null);heading.className="rhythm-head";
  make("strong",marks.length+" markers",heading);
  make("span",estimate?.bpm?estimate.bpm.toFixed(1)+" BPM est.":estimate?"No steady pulse":"",heading);
  const wave=make("canvas");wave.width=700;wave.height=150;
  wave.setAttribute("aria-label","Timeline overview. Click to seek, or select a marker below.");
  const ctx=wave.getContext("2d"),toX=t=>Math.round(t/p.duration*699);
  const draw=()=>{
    if(!root.isConnected){current=null;return;}
    ctx.fillStyle="#101217";ctx.fillRect(0,0,700,150);
    ctx.fillStyle="#476478";ctx.fillRect(0,74,700,2);
    if(estimate)estimate.waveform.forEach((v,i)=>{
      const h=Math.max(1,Math.round(60*v/Math.max(.001,estimate.peak)));
      ctx.fillRect(toX(i*estimate.waveform_hop),75-h,Math.ceil(700/estimate.waveform.length),2*h);
    });
    marks.forEach(m=>{ctx.fillStyle=m.kind==="manual"?"#e9ebf1":m.kind==="drop"?"#ff995f":"#50dfc9";ctx.fillRect(toX(m.tick),9,3,132);});
    ctx.fillStyle="#ffda87";ctx.fillRect(toX(tick()),0,4,150);
  };
  current=draw;draw();wave.onclick=e=>seek(frameAt((e.clientX-wave.getBoundingClientRect().left)/wave.clientWidth*p.duration));
  const bar=make("div");bar.className="surface-actions";
  const run=action(bar,"Analyze mix",async()=>{
    run.disabled=true;
    try{
      status("Listening for accents…");
      const pcm=await read();
      if(!valid()||!root.isConnected)return;
      const r=JSON.parse(rhythm_analysis(pcm));
      signature=fingerprint(p);analysis=r;
      rhythmPanel(root.replaceChildren()||root,{p,clip,engine,read,edit,seek,tick,status,valid});
      status(r.cues.length+" attacks found. Review and add a selection.");
    }finally{run.disabled=false}
  });
  action(bar,"Add marker",()=>put([...marks,{tick:tick(),kind:"manual",label:""}]));
  if(estimate){
    const row=make("div");row.className="surface-actions";
    const filter=make("select",null,row);filter.setAttribute("aria-label","Detected accents");
    const groups=[["All attacks",()=>true],["Bass and drops",m=>["bass","drop"].includes(m.kind)],["Beats",m=>m.kind==="beat"],["Drops",m=>m.kind==="drop"]];
    groups.forEach(([name,test])=>make("option",name+" · "+estimate.cues.filter(test).length,row.querySelector("select")));
    action(row,"Add hits",()=>{
      const out=new Map(marks.map(m=>[m.tick,m]));
      for(const m of estimate.cues.filter(groups[filter.selectedIndex][1]))if(m.tick<p.duration&&!out.has(m.tick))out.set(m.tick,m);
      put([...out.values()]);
    });
  }
  if(!marks.length){make("small","Analyze the mix or mark a frame by hand.").className="muted";return;}
  const list=make("div");list.className="cue-list";
  const picker=make("select",null,list);picker.setAttribute("aria-label","Timeline markers");
  marks.forEach(m=>make("option",(m.tick/T).toFixed(3)+"s · "+(m.label||m.kind),picker));
  picker.selectedIndex=Math.max(0,marks.findLastIndex(m=>m.tick<=tick()));
  const selected=()=>marks[picker.selectedIndex];
  picker.onchange=()=>seek(frameAt(selected().tick));
  const row=make("div");row.className="surface-actions";
  action(row,"Go to",()=>seek(frameAt(selected().tick)));
  action(row,"Move here",()=>put(marks.map(m=>m===selected()?{...m,tick:tick()}:m)));
  action(row,"Delete",()=>put(marks.filter(m=>m!==selected())));
  action(row,"Clear markers",()=>put([]));
  if(p.assets[clip.asset].kind!=="audio"){
    const fx=make("div");fx.className="surface-actions";
    const style=make("select",null,fx);style.setAttribute("aria-label","Motion on markers");
    ["Punch","Flash","Shake","Spin"].forEach(x=>make("option",x,style));
    const amount=make("input",null,fx);amount.type="range";amount.min=1;amount.max=200;amount.value=80;amount.setAttribute("aria-label","Accent strength");
    action(fx,"Animate hits",()=>edit([{op:"accent_markers",id:clip.id,effect:style.value.toLowerCase(),strength:Number(amount.value)/100,layer_id:"accent-"+crypto.randomUUID()}]));
  }
  const shots=p.clips.filter(c=>c.track===clip.track&&p.assets[c.asset].kind!=="audio").sort((a,b)=>a.start-b.start);
  if(shots.length&&marks.length===shots.length+1){
    make("small","Copy "+shots.length+" shots in track order to a new muted picture layer.").className="muted";
    action(root,"Cut to markers",()=>edit(JSON.parse(engine.montage(JSON.stringify(shots.map(c=>c.id)),JSON.stringify(marks.map(m=>m.tick)),Math.max(...p.clips.map(c=>c.track))+1,crypto.randomUUID()))));
  }
}
