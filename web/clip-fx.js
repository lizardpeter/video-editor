import {sample_curve} from "./pkg/video_editor.js";
const kinds={slide_left:"Slide left",slide_right:"Slide right",slide_up:"Slide up",slide_down:"Slide down",zoom_in:"Zoom in",zoom_out:"Zoom out",turn_left:"Turn left",turn_right:"Turn right",flash:"Flash",push:"Zoom blur",prism:"RGB split",ripple:"Ripple",key_green:"Green screen",sparks:"Embers",extrude:"Extruded shadow"};
export function mountEffects(root,{clip,asset,edit,status,tick}){
 const id=clip.id;
 const row=()=>{const div=document.createElement("div");div.className="surface-actions";root.append(div);return div};
 const label=(parent,text)=>{const el=document.createElement("span");el.textContent=text;parent.append(el);return el};
 const send=op=>{try{edit([{id,...op}])}catch(e){status(String(e))}};
 const button=(parent,text,fn)=>{const b=document.createElement("button");b.type="button";b.textContent=text;b.onclick=fn;parent.append(b);return b};
 const slider=(parent,name,v,min,max)=>{
   const el=document.createElement("input");el.type="range";el.min=min;el.max=max;el.value=v;el.setAttribute("aria-label",name);
   el.style.flex="1";el.style.width="100px";parent.append(el);return el;
 };
 const add=row();const choices=document.createElement("select");choices.setAttribute("aria-label","Source effect");
 for(const [k,v] of Object.entries(kinds))choices.add(new Option(v,k));add.append(choices);
 button(add,"Add effect",()=>send({op:"add_effect",kind:choices.value}));
 const effects=clip.effects??[];
 const replace=next=>send({op:"set_effects",effects:next});
 const local=()=>Math.max(0,Math.min(clip.duration,tick()-clip.start));
 for(const [i,fx] of effects.entries()){
   const head=row();label(head,kinds[fx.kind]+" · "+fx.amount.keys.length+" keys");
   if(fx.edge){label(head,"Transition "+fx.edge.side+" · "+Math.round(fx.edge.strength*100)+"%");continue;}
   button(head,"Remove",()=>replace(effects.filter((_,k)=>k!==i)));
   const controls=row();
   const value=slider(controls,kinds[fx.kind]+" intensity",Math.round(100*sample_curve(JSON.stringify(fx.amount),local())),0,100);
   const amount=label(controls,value.value+"%");value.oninput=()=>amount.textContent=value.value+"%";
   const apply=curve=>replace(effects.map((e,k)=>k===i?{...fx,amount:curve}:e));
   button(controls,"Set key",()=>{
     const t=local(),keys=fx.amount.keys.filter(k=>k.tick!==t);
     keys.push({tick:t,value:Number(value.value)/100,easing:{type:"smootherstep"}});
     apply({...fx.amount,keys:keys.sort((a,b)=>a.tick-b.tick)});
   });
   button(controls,"Constant",()=>apply({default:Number(value.value)/100,keys:[]}));
 }
 if(asset.kind==="video"){
   const box=row();
   if(asset.has_audio&&clip.gain!==0){label(box,"Set gain to zero before ramping a clip with sound.").className="muted";return;}
   const v=slider(box,"Speed ramp bias",Math.round(100*(clip.ramp?.bias??0)),-95,95);
   const text=label(box,"");v.oninput=()=>text.textContent=(1-v.value/100).toFixed(2)+"× → "+(1+v.value/100).toFixed(2)+"×";v.oninput();
   button(box,"Set speed ramp",()=>send({op:"set_ramp",bias:v.value/100||null}));
   if(clip.ramp)button(box,"Reset speed",()=>send({op:"set_ramp",bias:null}));
 }
}
