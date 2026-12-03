// Shared WASM evaluator; UI never approximates easing with JavaScript.
import {sample_curve,sample_base_curve,sample_easing,sample_easing_speed,merge_presets,animation_properties} from "./pkg/video_editor.js";
import {mountValueGraph} from "./value-graph.js";
// Property IDs and ranges come directly from the Rust registry.
const T=240000;
function node(tag,text){const e=document.createElement(tag);if(text!==undefined)e.textContent=text;return e;}
function option(value,text){const o=node("option",text);o.value=value;return o;}
function field(parent,label,input){const l=node("label",label);l.className="field";input.setAttribute("aria-label",label);l.append(input);parent.append(l);}
function number(value,min,max,step){const i=node("input");i.type="number";i.value=value;i.min=min;i.max=max;i.step=step;return i;}
function button(parent,label,action){const b=node("button",label);b.onclick=action;parent.append(b);return b;}
export class AnimationPanel{
 constructor({catalog,engine,edit,status,saveCatalog,download}){
   this.properties=JSON.parse(animation_properties());this.catalog=catalog;this.engine=engine;this.edit=edit;this.status=status;this.saveCatalog=saveCatalog;this.download=download;
   this.property="x";this.easing="studio.fast-settle";this.graphMode="speed";this.temporal={type:"temporal_bezier",outgoing_influence:.12,incoming_influence:.85,outgoing_velocity:0,incoming_velocity:0};this.spring={type:"damped_spring",damping_ratio:.72,cycles:2};this.custom={type:"cubic_bezier",x1:.2,y1:.0,x2:.3,y2:1};this.stack="studio.title-sequence";this.stackDuration=null;this.preset="pop-in";this.placement="start";this.duration=null;this.replace=false;this.applyMode="layer";this.layerWeight=1;this.holdBefore=false;this.holdAfter=false;this.name="My animation";this.id="custom.my-animation";
 }
 merge(pack){const next=JSON.parse(merge_presets(JSON.stringify(this.catalog),typeof pack==="string"?pack:JSON.stringify(pack)));this.catalog=next;this.saveCatalog(next);}
 mount(parent,p,clip,getTick){
   const section=node("section");section.className="animation-panel";parent.append(section);
   const run=fn=>()=>{try{fn();}catch(e){this.status(String(e));}};
   section.append(node("h2","Animation presets"));
   const pick=node("select");
   for(const [id,a] of Object.entries(this.catalog.animations).sort((a,b)=>a[1].category.localeCompare(b[1].category)||a[1].name.localeCompare(b[1].name)))pick.append(option(id,a.category+" · "+a.name));
   pick.value=this.preset;if(!pick.value)pick.selectedIndex=0;this.preset=pick.value;
   field(section,"Preset",pick);
   const duration=number(this.duration??this.catalog.animations[pick.value].duration_ms,1,600000,10);field(section,"Length (ms)",duration);
   pick.onchange=()=>{this.preset=pick.value;this.duration=this.catalog.animations[pick.value].duration_ms;duration.value=this.duration;};
   duration.onchange=()=>this.duration=Number(duration.value);
   const place=node("select");for(const [v,n] of [["start","Clip start"],["playhead","Playhead"],["end","Clip end"]])place.append(option(v,n));place.value=this.placement;place.onchange=()=>this.placement=place.value;field(section,"Place",place);
   const applyMode=node("select");applyMode.append(option("layer","Independent animation layer"),option("base","Base keyframes"));applyMode.value=this.applyMode;field(section,"Apply mode",applyMode);
   const layerControls=node("div"),baseControls=node("div");section.append(layerControls,baseControls);
   const replace=node("input");replace.type="checkbox";replace.checked=this.replace;replace.onchange=()=>this.replace=replace.checked;field(baseControls,"Replace existing base keys",replace);
   const weight=number(this.layerWeight*100,0,100,1);field(layerControls,"Layer weight (%)",weight);weight.onchange=()=>this.layerWeight=Number(weight.value)/100;
   const before=node("input"),after=node("input");before.type=after.type="checkbox";before.checked=this.holdBefore;after.checked=this.holdAfter;before.onchange=()=>this.holdBefore=before.checked;after.onchange=()=>this.holdAfter=after.checked;
   field(layerControls,"Hold before window",before);field(layerControls,"Hold after window",after);
   const showMode=()=>{layerControls.hidden=applyMode.value!=="layer";baseControls.hidden=applyMode.value!=="base";};applyMode.onchange=()=>{this.applyMode=applyMode.value;showMode();};showMode();
   const apply=()=>{const length=Math.round(Number(duration.value)*240);const offset=place.value==="end"?clip.duration-length:place.value==="playhead"?getTick():0;const cat=JSON.stringify(this.catalog);let ops;
      if(applyMode.value==="layer"){const id="motion-"+crypto.randomUUID();ops=this.engine().preset_layer_edits(cat,clip.id,pick.value,id,offset,length,JSON.stringify({name:this.catalog.animations[pick.value].name,enabled:true,weight:Number(weight.value)/100,hold_before:before.checked,hold_after:after.checked}));}
      else ops=this.engine().preset_edits(cat,clip.id,pick.value,offset,length,replace.checked);
      this.edit(JSON.parse(ops));this.status(applyMode.value==="layer"?"Independent motion layer added":"Base animation applied");};
   button(section,"Apply animation",run(apply));
   const hint=node("p","Layers keep base keys intact. Relative moves add, scales multiply, absolute tracks override at their selected weight. Layers normally affect only their time window.");hint.className="hint";section.append(hint);
   const stacks=Object.entries(this.catalog.stacks??{});
   if(stacks.length){
      section.append(node("h2","Motion stack presets"));
      const sp=node("select");for(const [id,s] of stacks)sp.append(option(id,s.category+" · "+s.name));
      sp.value=this.stack;if(!sp.value)sp.selectedIndex=0;this.stack=sp.value;field(section,"Motion stack",sp);
      const duration=number(this.stackDuration??Math.min(this.catalog.stacks[sp.value].duration_ms,clip.duration/240),1,600000,10);field(section,"Stack length (ms)",duration);
      const summary=node("p");summary.className="hint";section.append(summary);
      const describe=()=>{summary.textContent=this.catalog.stacks[sp.value].layers.map(l=>l.settings.name).join(" → ");};describe();
      sp.onchange=()=>{this.stack=sp.value;this.stackDuration=Math.min(this.catalog.stacks[sp.value].duration_ms,clip.duration/240);duration.value=this.stackDuration;describe();};
      duration.onchange=()=>this.stackDuration=Number(duration.value);
      button(section,"Fit stack to clip",()=>{duration.value=clip.duration/240;this.stackDuration=Number(duration.value);});
      button(section,"Apply motion stack",run(()=>{const length=Math.round(Number(duration.value)*240);const offset=place.value==="end"?clip.duration-length:place.value==="playhead"?getTick():0;const ops=this.engine().stack_edits(JSON.stringify(this.catalog),clip.id,sp.value,"stack-"+crypto.randomUUID(),offset,length);this.edit(JSON.parse(ops));this.status("Motion stack applied as editable layers");}));
   }
   mountMotionLayers(section,{clip,engine:this.engine,edit:this.edit,status:this.status,properties:this.properties,catalog:this.catalog,getTick});
   section.append(node("h2","Curve editor"));
   const property=node("select");for(const prop of this.properties)property.append(option(prop.id,prop.name));property.value=this.property;field(section,"Property",property);
   const value=number(0,-1000000,1000000,.01);field(section,"Key value",value);
   const ease=node("select");for(const [id,e] of Object.entries(this.catalog.easings))ease.append(option(id,e.name));ease.append(option("custom","Custom cubic Bézier"),option("temporal","Custom temporal handles"),option("physical","Custom physical spring"));ease.value=this.easing;if(!ease.value)ease.value="silk";field(section,"Outgoing easing",ease);
   const handles=node("div"),temporal=node("div"),physical=node("div");section.append(handles,temporal,physical);
   const graphMode=node("select");graphMode.append(option("value","Value / progress"),option("speed","Speed / normalized velocity"));graphMode.value=this.graphMode;field(section,"Graph",graphMode);
   const curveCanvas=node("canvas");curveCanvas.width=360;curveCanvas.height=180;curveCanvas.className="curve-graph";section.append(curveCanvas);
   let currentEasing=()=>ease.value==="custom"?this.custom:ease.value==="temporal"?this.temporal:ease.value==="physical"?this.spring:this.catalog.easings[ease.value].easing;
   const temporalInputs=[];
   for(const [key,label,min,max,scale] of [["outgoing_influence","Outgoing influence (%)",.1,100,100],["incoming_influence","Incoming influence (%)",.1,100,100],["outgoing_velocity","Outgoing velocity", -16,16,1],["incoming_velocity","Incoming velocity",-16,16,1]]){
     const i=number(this.temporal[key]*scale,min,max,.1);field(temporal,label,i);temporalInputs.push([key,i,scale]);i.oninput=()=>{if(!Number.isFinite(i.valueAsNumber))return;this.temporal={...this.temporal,[key]:Math.max(min,Math.min(max,i.valueAsNumber))/scale};draw();};
   }
   const springInputs=[];
   for(const [key,label,min,max] of [["damping_ratio","Damping ratio",.05,2],["cycles","Natural cycles",.25,8]]){
     const i=number(this.spring[key],min,max,.01);field(physical,label,i);springInputs.push([key,i]);i.oninput=()=>{if(!Number.isFinite(i.valueAsNumber))return;this.spring={...this.spring,[key]:Math.max(min,Math.min(max,i.valueAsNumber))};draw();};
   }
   const metrics=node("p");metrics.className="hint";section.append(metrics);
   const handleFields=[];
   for(const [name,min,max] of [["x1",0,1],["y1",-2,3],["x2",0,1],["y2",-2,3]]){
      const i=number(this.custom[name],min,max,.01);field(handles,name,i);handleFields.push([name,i]);
      i.oninput=()=>{this.custom={...this.custom,[name]:Math.max(min,Math.min(max,Number(i.value)))};draw();};
   }
   const draw=()=>{
      handles.hidden=ease.value!=="custom";temporal.hidden=ease.value!=="temporal";physical.hidden=ease.value!=="physical";
      const ctx=curveCanvas.getContext("2d"),w=curveCanvas.width,h=curveCanvas.height;
      const encoded=JSON.stringify(currentEasing()),speed=Array.from(sample_easing_speed(encoded,128)),values=Array.from(sample_easing(encoded,129)),isSpeed=this.graphMode==="speed";
      const samples=isSpeed?speed:values;
      const low=isSpeed?Math.min(0,...speed)-.1:Math.min(-.15,...samples,ease.value==="custom"?this.custom.y1:0,ease.value==="custom"?this.custom.y2:0);
      const high=isSpeed?Math.max(1,...speed)*1.1:Math.max(1.15,...samples,ease.value==="custom"?this.custom.y1:1,ease.value==="custom"?this.custom.y2:1);
      const peak=speed.reduce((i,v,j)=>v>speed[i]?j:i,0);
      metrics.textContent="Peak "+speed[peak].toFixed(2)+"× average at "+Math.round((peak+.5)/speed.length*100)+"% · "+Math.round(values[64]*100)+"% complete halfway";
      const X=x=>18+x*(w-36),Y=y=>h-16-(y-low)/(high-low)*(h-32);
      ctx.fillStyle="#181b20";ctx.fillRect(0,0,w,h);ctx.strokeStyle="#3c4653";ctx.lineWidth=1;
      for(let i=0;i<=4;i++){ctx.beginPath();ctx.moveTo(X(i/4),0);ctx.lineTo(X(i/4),h);ctx.stroke();}
      for(const v of isSpeed?[0,high/2,high*.9]:[0,.5,1]){ctx.beginPath();ctx.moveTo(0,Y(v));ctx.lineTo(w,Y(v));ctx.stroke();}
      ctx.strokeStyle="#78b8ff";ctx.lineWidth=2.5;ctx.beginPath();samples.forEach((s,i)=>i?ctx.lineTo(X(i/(samples.length-1)),Y(s)):ctx.moveTo(X(0),Y(s)));ctx.stroke();
      if(ease.value==="custom"&&!isSpeed){ctx.strokeStyle="#f5b85c";for(const [x,y,hx,hy] of [[0,0,this.custom.x1,this.custom.y1],[1,1,this.custom.x2,this.custom.y2]]){ctx.beginPath();ctx.moveTo(X(x),Y(y));ctx.lineTo(X(hx),Y(hy));ctx.stroke();ctx.fillStyle="#f5b85c";ctx.beginPath();ctx.arc(X(hx),Y(hy),5,0,Math.PI*2);ctx.fill();}}
      return {X,Y,low,high};
   };
   let drag=null,dragScale=null;
   curveCanvas.onpointerdown=e=>{if(ease.value!=="custom"||this.graphMode==="speed")return;const box=curveCanvas.getBoundingClientRect(),x=(e.clientX-box.left)*curveCanvas.width/box.width,y=(e.clientY-box.top)*curveCanvas.height/box.height;const g=draw();const distances=[1,2].map(i=>Math.hypot(g.X(this.custom["x"+i])-x,g.Y(this.custom["y"+i])-y));const i=distances[0]<distances[1]?1:2;if(distances[i-1]>25)return;drag=i;dragScale=g;curveCanvas.setPointerCapture(e.pointerId);};
   curveCanvas.onpointermove=e=>{if(!drag)return;const box=curveCanvas.getBoundingClientRect(),x=(e.clientX-box.left)*curveCanvas.width/box.width,y=(e.clientY-box.top)*curveCanvas.height/box.height;const g=dragScale;this.custom={...this.custom,["x"+drag]:Math.max(0,Math.min(1,(x-18)/(curveCanvas.width-36))),["y"+drag]:Math.max(-2,Math.min(3,g.low+(curveCanvas.height-16-y)/(curveCanvas.height-32)*(g.high-g.low)))};for(const [name,input] of handleFields)input.value=this.custom[name].toFixed(3);draw();};
   curveCanvas.onpointerup=curveCanvas.onpointercancel=()=>{drag=null;dragScale=null;};
   const setValue=()=>{const meta=this.properties.find(p=>p.id===property.value);value.min=meta.min;value.max=meta.max;value.value=Number(sample_base_curve(JSON.stringify(meta.path.length?meta.path.reduce((o,k)=>o[k],clip):clip[property.value]),getTick()).toFixed(5));};
   const refreshGraph=mountValueGraph(section,{clip,meta:()=>this.properties.find(p=>p.id===property.value),getTick,edit:this.edit,status:this.status});
   property.onchange=()=>{this.property=property.value;setValue();refreshGraph();};
   graphMode.onchange=()=>{this.graphMode=graphMode.value;draw();};
   ease.onchange=()=>{this.easing=ease.value;if(ease.value==="custom"){this.graphMode="value";graphMode.value="value";}draw();};
   button(section,"Edit selected curve parameters",run(()=>{
      const e=currentEasing();
      if(e.type==="temporal_bezier"){this.temporal={...e};this.easing=ease.value="temporal";for(const [k,i,scale] of temporalInputs)i.value=e[k]*scale;}
      else if(e.type==="damped_spring"){this.spring={...e};this.easing=ease.value="physical";for(const [k,i] of springInputs)i.value=e[k];}
      else if(e.type==="cubic_bezier"){this.custom={...e};this.easing=ease.value="custom";for(const [k,i] of handleFields)i.value=e[k];this.graphMode=graphMode.value="value";}
      else throw Error("This named curve has no editable handles; choose custom temporal, spring or Bézier.");
      draw();
   }));
   button(section,"Set key at playhead",run(()=>{this.edit([{op:"set_keyframe",id:clip.id,property:property.value,key:{tick:getTick(),value:Number(value.value),easing:currentEasing()}}]);}));
   button(section,"Remove key at playhead",run(()=>this.edit([{op:"remove_keyframe",id:clip.id,property:property.value,tick:getTick()}])));
   section.append(node("h2","Create reusable presets"));
   const name=node("input");name.value=this.name;name.onchange=()=>this.name=name.value;field(section,"Name",name);
   const id=node("input");id.value=this.id;id.onchange=()=>this.id=id.value;field(section,"Unique ID",id);
   const savePack=(pack)=>{this.merge(pack);this.download(new Blob([JSON.stringify(pack,null,2)],{type:"application/json"}),id.value+".json");this.status("Preset saved locally and exported");};
   button(section,"Save easing as preset",run(()=>{savePack({version:1,easings:{[id.value]:{name:name.value,easing:currentEasing()}},animations:{}});}));
   button(section,"Save clip animation as preset",run(()=>{const pack=JSON.parse(this.engine().capture_preset(clip.id,id.value,name.value));savePack(pack);}));
   button(section,"Save motion stack as preset",run(()=>{const pack=JSON.parse(this.engine().capture_stack(clip.id,id.value,name.value));savePack(pack);}));
   const file=node("input");file.type="file";file.accept=".json,application/json";field(section,"Import preset pack",file);file.onchange=async()=>{try{for(const f of file.files){if(f.size>2*1024*1024)throw Error("Preset pack too large");this.merge(await f.text());}this.status("Preset pack added");}catch(e){this.status(String(e));}finally{file.value="";}};
   setValue();draw();
 }
}

function mountMotionLayers(parent,{clip,engine,edit,status,properties,catalog,getTick}){
 const root=node("section");root.className="motion-layers";root.append(node("h2","Motion layers"));parent.append(root);
 const groups=JSON.parse(engine().motion_layers(clip.id));if(!groups.length){const p=node("p","No independent layers yet.");p.className="hint";root.append(p);return;}
 const run=fn=>()=>{try{fn();}catch(e){status(String(e));}};
 const move=(index,delta)=>{const order=groups.map(g=>g.id);const other=index+delta;if(other<0||other>=order.length)return;[order[index],order[other]]=[order[other],order[index]];edit([{op:"reorder_motion_layers",id:clip.id,order}]);};
 for(const [index,group] of groups.entries()){
   const box=node("div");box.className="motion-layer-card";root.append(box);
   const title=node("strong",group.settings.name);box.append(title);
   const earlier=button(box,"Earlier",run(()=>move(index,-1))),later=button(box,"Later",run(()=>move(index,1)));earlier.disabled=index===0;later.disabled=index===groups.length-1;
   const info=node("p",group.properties.join(" · "));info.className="hint";box.append(info);
   const strip=node("div");strip.className="motion-layer-strip";const bar=node("div");bar.className="motion-layer-bar";
   const left=Math.max(0,Math.min(1,group.start/clip.duration)),right=Math.max(0,Math.min(1,group.end/clip.duration));
   bar.style.left=left*100+"%";bar.style.width=Math.max(0,(right-left)*100)+"%";bar.style.opacity=group.settings.enabled?String(.35+.65*group.settings.weight):".15";strip.append(bar);box.append(strip);
   const name=node("input");name.value=group.settings.name;field(box,"Name",name);
   const enabled=node("input");enabled.type="checkbox";enabled.checked=group.settings.enabled;field(box,"Enabled",enabled);
   const weight=number(group.settings.weight*100,0,100,1);field(box,"Weight (%)",weight);
   const before=node("input"),after=node("input");before.type=after.type="checkbox";before.checked=group.settings.hold_before;after.checked=group.settings.hold_after;field(box,"Hold before",before);field(box,"Hold after",after);
   const start=number(group.start/T,0,clip.duration/T,.001),end=number(group.end/T,0,clip.duration/T,.001);field(box,"Start (s)",start);field(box,"End (s)",end);
   button(box,"Update layer",run(()=>{
     const ops=[{op:"set_motion_layer",id:clip.id,layer_id:group.id,settings:{name:name.value,enabled:enabled.checked,weight:Number(weight.value)/100,hold_before:before.checked,hold_after:after.checked}}];
     const a=Math.round(Number(start.value)*T),b=Math.round(Number(end.value)*T);if(a!==group.start||b!==group.end)ops.push({op:"retime_motion_layer",id:clip.id,layer_id:group.id,start:a,end:b});
     edit(ops);status("Motion layer updated");
   }));
   mountLayerTracks(box,{clip,group,properties,catalog,getTick,edit,status});
   button(box,"Remove layer",run(()=>{edit([{op:"remove_motion_layer",id:clip.id,layer_id:group.id}]);status("Motion layer removed");}));
 }
}

function mountLayerTracks(parent,{clip,group,properties,catalog,getTick,edit,status}){
 const details=node("details");details.className="layer-track-editor";details.append(node("summary","Edit layer keyframes"));parent.append(details);
 const prop=node("select");for(const id of group.properties){const m=properties.find(p=>p.id===id);if(m)prop.append(option(id,m.name));}field(details,"Layer property",prop);
 const body=node("div");details.append(body);
 const run=fn=>()=>{try{fn();}catch(e){status(String(e));}};
 const redraw=()=>{
   body.replaceChildren();const m=properties.find(p=>p.id===prop.value);if(!m)return;
   const curve=m.path.length?m.path.reduce((v,k)=>v[k],clip):clip[m.id];
   const layer=curve.layers.find(l=>l.id===group.id);if(!layer)return;
   const keys=layer.keys.map(k=>({...k}));const mode=node("select");for(const id of ["add","multiply","override"])mode.append(option(id,id));mode.value=layer.mode;field(body,"Blend operation",mode);
   const save=()=>{edit([{op:"set_motion_layer_track",id:clip.id,layer_id:group.id,track:{property:m.id,mode:mode.value,keys:keys.slice().sort((a,b)=>a.tick-b.tick)}}]);status("Layer keyframes updated");};
   const table=node("div");table.className="layer-keys";body.append(table);
   const drawKeys=()=>{
     table.replaceChildren();for(const [index,k] of keys.entries()){
       const line=node("div");line.className="layer-key-row";table.append(line);
       const time=number(k.tick/T,group.start/T,group.end/T,.001);time.setAttribute("aria-label","Layer key time");time.disabled=index===0||index===keys.length-1;
       time.onchange=()=>{k.tick=Math.round(Number(time.value)*T);};
       const value=number(k.value,-1000000,1000000,.01);value.setAttribute("aria-label","Layer key value");value.onchange=()=>{k.value=Number(value.value);};
       const easing=node("select");easing.setAttribute("aria-label","Layer key easing");easing.append(option("keep","Current: "+k.easing.type));for(const [id,e] of Object.entries(catalog.easings))easing.append(option(id,e.name));easing.onchange=()=>{if(easing.value!=="keep")k.easing={...catalog.easings[easing.value].easing};};
       line.append(time,value,easing);
       const remove=button(line,"Remove key",()=>{keys.splice(index,1);drawKeys();});remove.disabled=index===0||index===keys.length-1;
     }
   };
   drawKeys();
   button(body,"Add key at playhead",run(()=>{const t=getTick();if(t<=group.start||t>=group.end||keys.some(k=>k.tick===t))throw Error("Playhead must be inside the layer, at a free time");const value=sample_base_curve(JSON.stringify({default:0,keys:keys.slice().sort((a,b)=>a.tick-b.tick)}),t);keys.push({tick:t,value,easing:{type:"linear"}});keys.sort((a,b)=>a.tick-b.tick);drawKeys();}));
   button(body,"Save layer keyframes",run(save));
 };
 prop.onchange=redraw;redraw();
}
