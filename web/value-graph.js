// Property-over-time editor. Samples use Rust, and dragging commits one typed transaction.
import {sample_curve_range} from "./pkg/video_editor.js";
let active=null;
export function updateValueGraph(){active?.();}
export function mountValueGraph(parent,{clip,meta,getTick,edit,status}){
 const section=document.createElement("div");section.className="value-graph-panel";
 const title=document.createElement("h2");title.textContent="Property over time";section.append(title);
 const canvas=document.createElement("canvas");canvas.width=400;canvas.height=190;canvas.className="value-curve-graph";canvas.setAttribute("aria-label","Animated property value graph");section.append(canvas);
 const caption=document.createElement("p");caption.className="hint";caption.textContent="Blue: composed value. Amber: editable base when layers are present. Drag a base key diamond to change its time and value.";section.append(caption);
 const table=document.createElement("div");table.className="key-list";section.append(table);parent.append(section);
 let drag=null,geometry=null,curve=null,graphCache=null;
 const read=()=>{const m=meta();return m.path.length?m.path.reduce((v,k)=>v[k],clip):clip[m.id];};
 function draw(){
  curve=read();let c=curve;if(drag){c={...curve,keys:curve.keys.map(k=>k.tick===drag.from?{...k,tick:drag.to,value:drag.value}:k).sort((a,b)=>a.tick-b.tick)};}
  const signature=JSON.stringify(c);let values,base;if(graphCache?.signature===signature){({values,base}=graphCache);}else{values=Array.from(sample_curve_range(signature,0,clip.duration,201));base=c.layers?.length?Array.from(sample_curve_range(JSON.stringify({...c,layers:[]}),0,clip.duration,201)):null;graphCache={signature,values,base};}const keys=c.keys.filter(k=>k.tick>=0&&k.tick<=clip.duration);
  let lo=Infinity,hi=-Infinity;for(const v of base?[...values,...base]:values){if(Number.isFinite(v)){lo=Math.min(lo,v);hi=Math.max(hi,v);}}for(const k of keys){lo=Math.min(lo,k.value);hi=Math.max(hi,k.value);}if(!Number.isFinite(lo)||!Number.isFinite(hi)){lo=0;hi=1;}const pad=Math.max(.05,(hi-lo)*.12,Math.abs(lo)*.04);lo-=pad;hi+=pad;
  if(drag){lo=drag.lo;hi=drag.hi;}const x=t=>40+t/clip.duration*344,y=v=>16+(hi-v)/(hi-lo)*145;
  const ctx=canvas.getContext("2d");ctx.fillStyle="#151618";ctx.fillRect(0,0,400,190);ctx.font="10px monospace";ctx.lineWidth=1;
  for(let i=0;i<=4;i++){const tx=x(clip.duration*i/4),v=lo+(hi-lo)*i/4,yy=y(v);ctx.strokeStyle="#383a3e";ctx.beginPath();ctx.moveTo(tx,16);ctx.lineTo(tx,161);ctx.stroke();ctx.beginPath();ctx.moveTo(40,yy);ctx.lineTo(384,yy);ctx.stroke();ctx.fillStyle="#a5a7ac";ctx.fillText((clip.duration*i/4/240000).toFixed(2),tx-10,177);ctx.fillText(Number(v.toPrecision(3)).toString(),2,yy+3);}
  if(base){ctx.strokeStyle="#e9ae66";ctx.lineWidth=1;ctx.setLineDash([4,3]);ctx.beginPath();base.forEach((v,i)=>{const a=x(clip.duration*i/200),b=y(v);if(i)ctx.lineTo(a,b);else ctx.moveTo(a,b);});ctx.stroke();ctx.setLineDash([]);}
  ctx.strokeStyle="#83b7dc";ctx.lineWidth=2;ctx.beginPath();values.forEach((v,i)=>{const a=x(clip.duration*i/200),b=y(v);if(i)ctx.lineTo(a,b);else ctx.moveTo(a,b);});ctx.stroke();
  const ph=x(getTick());ctx.strokeStyle="#ed9e54";ctx.beginPath();ctx.moveTo(ph,16);ctx.lineTo(ph,161);ctx.stroke();
  for(const k of keys){const xx=x(k.tick),yy=y(k.value);ctx.fillStyle=drag?.to===k.tick?"#fff1be":"#e9ae66";ctx.beginPath();ctx.moveTo(xx,yy-5);ctx.lineTo(xx+5,yy);ctx.lineTo(xx,yy+5);ctx.lineTo(xx-5,yy);ctx.closePath();ctx.fill();}
  geometry={x,y,lo,hi,keys};
 }
 function coordinates(e){const b=canvas.getBoundingClientRect();return {x:(e.clientX-b.left)*400/b.width,y:(e.clientY-b.top)*190/b.height};}
 canvas.onpointerdown=e=>{if(e.button!==0||!geometry)return;const p=coordinates(e),k=geometry.keys.map(k=>({k,d:Math.hypot(p.x-geometry.x(k.tick),p.y-geometry.y(k.value))})).sort((a,b)=>a.d-b.d)[0];if(!k||k.d>14)return;
   const before=curve.keys.filter(v=>v.tick<k.k.tick).at(-1),after=curve.keys.find(v=>v.tick>k.k.tick);
   drag={from:k.k.tick,to:k.k.tick,value:k.k.value,lo:geometry.lo,hi:geometry.hi,min:Math.max(0,(before?.tick??-1)+1),max:Math.min(clip.duration,(after?.tick??clip.duration+1)-1)};canvas.setPointerCapture(e.pointerId);e.preventDefault();
 };
 canvas.onpointermove=e=>{if(!drag)return;const p=coordinates(e),m=meta();drag.to=Math.max(drag.min,Math.min(drag.max,Math.round((p.x-40)/344*clip.duration)));drag.value=Math.max(m.min,Math.min(m.max,drag.hi-(p.y-16)/145*(drag.hi-drag.lo)));draw();};
 canvas.onpointercancel=()=>{drag=null;draw();};canvas.onpointerup=()=>{if(!drag)return;const d=drag;drag=null;if(d.to!==d.from||d.value!==curve.keys.find(k=>k.tick===d.from)?.value){try{edit([{op:"move_keyframe",id:clip.id,property:meta().id,from:d.from,to:d.to,value:d.value}]);}catch(e){status(String(e));draw();}}else draw();};
 function refresh(){
  drag=null;draw();table.replaceChildren();for(const k of read().keys.filter(k=>k.tick>=0&&k.tick<=clip.duration).slice(0,128)){
   const row=document.createElement("div");row.className="key-list-row";const t=document.createElement("input"),v=document.createElement("input");t.type=v.type="number";t.min=0;t.max=clip.duration/240000;t.step=.001;t.value=k.tick/240000;t.setAttribute("aria-label","Key time in seconds");v.value=k.value;v.step=.01;v.setAttribute("aria-label","Key value");const save=()=>{try{edit([{op:"move_keyframe",id:clip.id,property:meta().id,from:k.tick,to:Math.round(Number(t.value)*240000),value:Number(v.value)}]);}catch(e){status(String(e));}};t.onchange=v.onchange=save;row.append(t,v);table.append(row);
  }
 }
 active=()=>{if(canvas.isConnected&&!drag&&section.getBoundingClientRect().width>0)draw();};refresh();return refresh;
}
