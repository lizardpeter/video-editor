// Independent source monitor: never seeks the program decoder or mutates the input.
const T=240000;
export function thumbnail(element,kind){
 if(kind==="audio")return null;
 const sw=kind==="image"?element.naturalWidth:element.videoWidth,sh=kind==="image"?element.naturalHeight:element.videoHeight;
 if(!sw||!sh||kind==="video"&&element.readyState<2)return null;
 const c=document.createElement("canvas");c.width=160;c.height=90;const ctx=c.getContext("2d");const scale=Math.min(c.width/sw,c.height/sh);
 ctx.fillStyle="#101113";ctx.fillRect(0,0,c.width,c.height);ctx.drawImage(element,(c.width-sw*scale)/2,(c.height-sh*scale)/2,sw*scale,sh*scale);return c.toDataURL("image/jpeg",.8);
}
export class SourceViewer{
 constructor({getAsset,getMedia,getEngine,renderGenerated,insert,status}){
  this.asset=getAsset;this.media=getMedia;this.engine=getEngine;this.renderGenerated=renderGenerated;this.insert=insert;this.status=status;this.id=null;this.url=null;this.element=null;this.open=false;this.key=null;this.token=0;
  this.panel=document.getElementById("source-panel");this.container=document.getElementById("source-preview");this.toggle=document.getElementById("source-toggle");this.name=document.getElementById("source-name");this.input=document.getElementById("source-in");this.output=document.getElementById("source-out");this.ranges=new Map();
  this.toggle.onclick=()=>{this.open=!this.open;this.render();};
  const save=()=>{if(!this.id)return;const a=this.asset(this.id);if(!a)return;const start=Math.round(Number(this.input.value)*T),end=Math.round(Number(this.output.value)*T);if(Number.isSafeInteger(start)&&Number.isSafeInteger(end)&&start>=0&&end>start&&end<=a.duration)this.ranges.set(this.id,{start,end});};
  this.input.onchange=this.output.onchange=save;
  const mark=(which)=>{if(!this.element||!Number.isFinite(this.element.currentTime))return;const a=this.asset(this.id),r=this.range(a);let v=Math.round(this.element.currentTime*T);v=Math.max(0,Math.min(a.duration,v));if(which==="in"&&v<r.end){r.start=v;}else if(which==="out"&&v>r.start){r.end=v;}else{this.status("Source out must follow source in");return;}this.ranges.set(this.id,r);this.fields(a);};
  document.getElementById("source-mark-in").onclick=()=>mark("in");document.getElementById("source-mark-out").onclick=()=>mark("out");
  document.getElementById("source-insert").onclick=()=>{try{if(!this.id)throw Error("Select source media");const a=this.asset(this.id);if(!a)throw Error("Source no longer exists");const start=Math.round(Number(this.input.value)*T),end=Math.round(Number(this.output.value)*T);if(!Number.isSafeInteger(start)||!Number.isSafeInteger(end)||start<0||end<=start||end>a.duration)throw Error("Invalid source in/out range");this.ranges.set(this.id,{start,end});this.insert(this.id,start,end-start);}catch(e){this.status(String(e));}};
 }
 range(a){const r=this.ranges.get(this.id);return r&&r.start<a.duration&&r.end<=a.duration?{...r}:{start:0,end:a.duration};}
 fields(a){const r=this.range(a);this.input.max=this.output.max=a.duration/T;this.input.value=r.start/T;this.output.value=r.end/T;}
 select(id,show=true){this.id=id;if(show)this.open=true;this.render();}
 clear(){this.id=null;this.open=false;this.ranges.clear();this.render();}
 dispose(){this.token++;if(this.element?.pause)this.element.pause();if(this.element?.removeAttribute){this.element.removeAttribute("src");if(this.element.load)this.element.load();}this.element=null;if(this.url)URL.revokeObjectURL(this.url);this.url=null;this.container.replaceChildren();this.key=null;}
 render(){
  const a=this.id?this.asset(this.id):null,src=this.id?this.media(this.id):null;
  if(!a){this.id=null;this.open=false;}this.toggle.disabled=!a;this.toggle.setAttribute("aria-pressed",String(this.open));this.panel.hidden=!this.open;this.panel.parentElement.classList.toggle("dual",this.open);
  if(!this.open||!a){this.dispose();return;}
  this.name.textContent=a.path;this.fields(a);
  const key=this.id+"|"+a.path+"|"+JSON.stringify(a.generator??null);
  if(this.key===key&&this.element&&this.element.dataset.sourceUrl===(src?.url??""))return;
  this.dispose();this.key=key;const token=this.token;
  if(a.generator){try{
    const t=a.generator.title,at=t?t.reveal.delay_ticks+t.reveal.duration_ticks:0;
    const bytes=this.renderGenerated?this.renderGenerated(this.id,a,at):this.engine().generated_rgba(this.id,0),dv=new DataView(bytes.buffer,bytes.byteOffset,8),w=dv.getUint32(0,true),h=dv.getUint32(4,true);
    const c=document.createElement("canvas");c.dataset.sourceUrl="";c.width=w;c.height=h;c.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(bytes.subarray(8)),w,h),0,0);this.element=c;this.container.append(c);
  }catch(e){this.container.textContent=String(e);}}
  else if(!src){this.container.textContent="Relink this source to preview it.";}
  else if(src.animation){
    const el=document.createElement("img");el.dataset.sourceUrl=src.url;el.src=src.thumb;this.element=el;this.container.append(el);const hint=document.createElement("p");hint.textContent=a.kind==="image"?"Decoded still image.":"Animated image · first-frame poster. Set source in/out numerically; timeline preview uses exact frame timing.";this.container.append(hint);
  }
  else{
    const el=document.createElement(a.kind==="image"?"img":a.kind==="audio"?"audio":"video");this.url=URL.createObjectURL(src.file);el.dataset.sourceUrl=src.url;el.src=this.url;
    if(a.kind!=="image"){el.controls=true;el.preload="metadata";el.playsInline=true;}
    el.onerror=()=>{if(token===this.token)this.status("Source monitor could not decode "+a.path);};this.element=el;this.container.append(el);
  }
  document.getElementById("source-mark-in").disabled=document.getElementById("source-mark-out").disabled=!(this.element instanceof HTMLMediaElement);
 }
 pause(){if(this.element?.pause)this.element.pause();}
}
