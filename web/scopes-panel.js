import {scope_rgba,scope_options} from "./pkg/video_editor.js";
export class ScopesPanel{
 constructor(){this.mode=document.getElementById("scope-mode");this.canvas=document.getElementById("scope-view");this.panel=document.getElementById("scopes-panel");this.last=0;
 for(const m of JSON.parse(scope_options())){const o=document.createElement("option");o.value=m.id;o.textContent=m.name;this.mode.append(o);}
 this.mode.onchange=()=>this.refresh?.();
 }
 draw(rgba,w,h,force=false){if(this.panel.hidden)return;const now=performance.now();if(!force&&now-this.last<100)return;this.last=now;
 const bytes=scope_rgba(this.mode.value,w,h,rgba),v=new DataView(bytes.buffer,bytes.byteOffset,8),sw=v.getUint32(0,true),sh=v.getUint32(4,true);
 this.canvas.width=sw;this.canvas.height=sh;this.canvas.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(bytes.subarray(8)),sw,sh),0,0);
 }
}
