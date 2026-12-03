// Title controls share the Rust shaping and animation engine, including the actual preview.
import {title_preview} from "./pkg/video_editor.js";
const T=240000;
const node=(tag,text)=>{const e=document.createElement(tag);if(text!==undefined)e.textContent=text;return e;};
const option=(id,label)=>{const o=node("option",label);o.value=id;return o;};
export function mountTitle(parent,{generator,getFonts,getDefault,getFontBytes,getCatalog,save,status,action="Create title asset"}){
 const draft=structuredClone(generator),t=draft.title;
 const root=node("section");root.className="title-editor";parent.append(root);
 const field=(label,input)=>{const el=node("label",label);el.className="field";input.setAttribute("aria-label",label);el.append(input);root.append(el);return input;};
 const text=node("textarea");text.rows=3;text.maxLength=512;text.value=t.text;field("Title text",text);text.oninput=()=>t.text=text.value;
 const font=node("select");field("Title font",font);font.onchange=()=>t.font_id=font.value;
 function refreshFonts(){
   const items=getFonts(),previous=t.font_id||getDefault()||items[0]?.id||"";
   font.replaceChildren();if(previous&&!items.some(f=>f.id===previous))font.append(option(previous,"Missing font · "+previous.slice(0,8)));
   for(const f of items)font.append(option(f.id,f.family+" · "+f.style));
   font.value=previous;if(font.value!==previous&&items.length)font.value=items[0].id;t.font_id=font.value;
 }
 refreshFonts();
 const num=(obj,key,label,min,max,step=1,scale=1)=>{
   const el=node("input");el.type="number";el.min=min;el.max=max;el.step=step;el.value=obj[key]/scale;
   el.oninput=()=>{obj[key]=el.valueAsNumber*scale;if(scale===T)obj[key]=Math.round(obj[key]);};
   field(label,el);return el;
 };
 const choice=(obj,key,label,items)=>{const el=node("select");for(const [id,name] of items)el.append(option(id,name));el.value=obj[key];el.onchange=()=>obj[key]=el.value;field(label,el);return el;};
 num(draft,"width","Title canvas width",1,4096);num(draft,"height","Title canvas height",1,4096);
 const wrap=node("input");wrap.type="checkbox";wrap.checked=!!t.wrap_words;wrap.onchange=()=>t.wrap_words=wrap.checked;field("Wrap words to canvas",wrap);
 num(t,"font_px","Font size (px)",4,512);num(t,"tracking_em","Tracking (em)",-.1,.5,.01);num(t,"line_height","Line height",.8,3,.05);num(t,"padding","Padding (px)",0,256);
 choice(t,"align","Text alignment",[["left","Left"],["center","Center"],["right","Right"]]);
 choice(t,"vertical","Vertical alignment",[["top","Top"],["center","Center"],["bottom","Bottom"]]);
 function color(key,label){
   const el=node("input");el.type="color";el.value="#"+t[key].slice(0,3).map(v=>v.toString(16).padStart(2,"0")).join("");
   el.oninput=()=>{t[key]=[1,3,5].map(i=>parseInt(el.value.slice(i,i+2),16)).concat(t[key][3]);};field(label,el);
   const alpha=node("input");alpha.type="range";alpha.min=0;alpha.max=255;alpha.value=t[key][3];alpha.oninput=()=>t[key][3]=Number(alpha.value);field(label+" opacity",alpha);
 }
 color("fill","Title fill");color("outline","Outline");num(t,"outline_px","Outline (px)",0,96);color("shadow","Shadow");num(t,"shadow_x","Shadow X",-64,64);num(t,"shadow_y","Shadow Y",-64,64);
 num(t,"shadow_blur","Shadow softness (px)",0,32);
 color("glow","Outer glow");num(t,"glow_blur","Glow softness (px)",0,32);num(t,"glow_strength","Glow strength (%)",0,400);
 root.append(node("small","Softness approximates Gaussian sigma in source pixels. Leave enough title canvas padding for the halo."));
 choice(t.reveal,"mode","Text reveal",[["none","None"],["typewriter","Typewriter"],["character","Stagger characters"],["word","Stagger words"],["line","Stagger lines"]]);
 num(t.reveal,"delay_ticks","Reveal delay (s)",0,600,.01,T);num(t.reveal,"duration_ticks","Reveal duration (s)",1/T,600,.01,T);num(t.reveal,"stagger","Stagger",0,.95,.01);num(t.reveal,"offset_y","Slide distance (px)",-512,512,1);
 choice(t.reveal,"order","Stagger order",[["forward","Forward"],["reverse","Reverse"],["center_out","Center out"],["outside_in","Outside in"]]);
 num(t.reveal,"offset_x","Horizontal slide (px)",-512,512,1);num(t.reveal,"start_scale","Starting scale",.1,2,.01);num(t.reveal,"start_rotation","Starting rotation (deg)",-180,180,1);
 const fade=node("input");fade.type="checkbox";fade.checked=t.reveal.fade;fade.onchange=()=>t.reveal.fade=fade.checked;field("Fade in during reveal",fade);
 const hint=node("small","Scale and rotation use the center of each shaped character, word or line. Typewriter reveals are instantaneous.");root.append(hint);
 const easing=node("select");easing.append(option("keep","Current: "+t.reveal.easing.type));for(const [id,e] of Object.entries(getCatalog()?.easings??{}))easing.append(option(id,e.name));easing.onchange=()=>{const e=getCatalog()?.easings[easing.value];if(e)t.reveal.easing=structuredClone(e.easing);};field("Reveal easing",easing);
 const slider=node("input");slider.type="range";slider.min=0;slider.max=100;slider.value=100;field("Reveal preview %",slider);
 const preview=node("canvas");preview.className="title-preview";preview.setAttribute("aria-label","Rendered title preview");root.append(preview);
 const render=(percent)=>{
   const bytes=getFontBytes(t.font_id);if(!bytes)throw Error("Select an available font");
   if(!Number.isInteger(draft.width)||!Number.isInteger(draft.height))throw Error("Title dimensions must be integers");
   const tick=t.reveal.delay_ticks+Math.round(t.reveal.duration_ticks*percent/100);
   const rgba=title_preview(JSON.stringify(t),draft.width,draft.height,tick,bytes);
   preview.width=draft.width;preview.height=draft.height;preview.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(rgba),draft.width,draft.height),0,0);
 };
 const b=node("button","Preview title");b.onclick=()=>{try{render(Number(slider.value));status("Title preview rendered");}catch(e){status(String(e));}};root.append(b);
 const commit=node("button",action);commit.onclick=()=>{try{render(100);save(structuredClone(draft));status("Title saved");}catch(e){status(String(e));}};root.append(commit);
 return {refreshFonts};
}
