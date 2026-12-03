// Shared property descriptors from WASM. Every control issues an ordinary atomic edit.
import {animation_properties,sample_curve,sample_base_curve} from "./pkg/video_editor.js";
const groups=[
 ["Transform",["x","y","scale_x","scale_y","rotation","opacity"],true],
 ["Color correction",["exposure","brightness","contrast","saturation","warmth","tint"],false],
 ["Mask",["mask_left","mask_top","mask_right","mask_bottom","mask_feather"],false],
 ["Audio automation",["volume","pan"],false]
];
let controls=[],clipRef=null;const expanded=new Map();
export function section(parent,name,initial=false){
 const d=document.createElement("details");d.className="inspector-section";d.open=expanded.has(name)?expanded.get(name):initial;
 const s=document.createElement("summary");s.textContent=name;d.append(s);
 const body=document.createElement("div");body.className="section-content";d.append(body);parent.append(d);
 d.ontoggle=()=>expanded.set(name,d.open);return body;
}
export function updateProperties(tick){
 if(!clipRef)return;const local=Math.max(0,Math.min(clipRef.duration,tick-clipRef.start));
 for(const c of controls){
   if(!c.input.isConnected)continue;
   const k=c.curve.keys.find(k=>k.tick===local),value=c.curve.keys.length?sample_base_curve(c.json,local):c.curve.default;
   if(document.activeElement!==c.input)c.input.value=String(Number(value.toFixed(4)));
   c.key.textContent=k?"◆":"◇";c.key.classList.toggle("keyed",!!k);c.key.setAttribute("aria-pressed",String(!!k));c.key.title=k?"Remove key at playhead":"Add key at playhead";
 }
}
export function mountProperties(parent,p,clip,tick,edit,status){
 clipRef=clip;controls=[];const meta=JSON.parse(animation_properties());
 const local=()=>Math.max(0,Math.min(clip.duration,tick()-clip.start));
 const run=fn=>()=>{try{fn();}catch(e){status(String(e));}};
 for(const [name,ids,open] of groups){
   const items=meta.filter(m=>ids.includes(m.id));if(!items.length)continue;
   const body=section(parent,name,open);
   for(const m of items){
     const curve=m.path.length?m.path.reduce((o,k)=>o[k],clip):clip[m.id];if(!curve)continue;
     const row=document.createElement("div");row.className="property-row";const label=document.createElement("label");label.textContent=m.name+(curve.layers?.length?" · base":"");label.title=curve.layers?.length?"Editing base value; independent motion layers are evaluated on top.":m.name;
     const input=document.createElement("input");input.type="number";input.min=m.min;input.max=m.max;input.step=["x","y","rotation"].includes(m.id)?1:.01;input.setAttribute("aria-label",m.name);input.dataset.property=m.id;
     const key=document.createElement("button");key.type="button";key.className="key-toggle";key.setAttribute("aria-label","Toggle "+m.name+" keyframe");
     const reset=document.createElement("button");reset.type="button";reset.className="property-reset";reset.textContent="↺";reset.title="Reset base property and clear its base keyframes; keep motion layers";reset.setAttribute("aria-label","Reset "+m.name);
     const constant=["scale_x","scale_y","opacity","contrast","saturation","mask_right","mask_bottom","volume"].includes(m.id)?1:0;
     const existing=()=>curve.keys.find(k=>k.tick===local());
     input.onchange=run(()=>{const value=Number(input.value);if(!Number.isFinite(value)||value<m.min||value>m.max)throw Error("Invalid property value");
       if(curve.keys.length)edit([{op:"set_keyframe",id:clip.id,property:m.id,key:{tick:local(),value,easing:existing()?.easing??{type:"linear"}}}]);
       else edit([{op:"set_curve",id:clip.id,property:m.id,curve:{...curve,default:value,keys:[]}}]);
     });
     key.onclick=run(()=>{const k=existing();edit([k?{op:"remove_keyframe",id:clip.id,property:m.id,tick:k.tick}:{op:"set_keyframe",id:clip.id,property:m.id,key:{tick:local(),value:sample_base_curve(JSON.stringify(curve),local()),easing:{type:"linear"}}}]);});
     reset.onclick=run(()=>edit([{op:"set_curve",id:clip.id,property:m.id,curve:{...curve,default:constant,keys:[]}}]));
     row.append(label,input,key,reset);body.append(row);controls.push({curve,json:JSON.stringify(curve),input,key});
   }
 }
 updateProperties(tick());
}
