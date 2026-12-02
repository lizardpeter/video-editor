import {scope_rgba,scope_options} from "./pkg/video_editor.js";
export class ScopesPanel{
 constructor(){this.mode=document.getElementById("scope-mode");this.canvas=document.getElementById("scope-view");this.panel=document.getElementById("scopes-panel");this.last=0;
 for(const m of JSON.parse(scope_options())){const o=document.createElement("option");o.value=m.id;o.textContent=m.name;this.mode.append(o);}
 this.mode.onchange=()=>this.refresh?.();
 }
 draw(rgba,w,h,force=false){if(this.panel.hidden)return;const now=performance.now();if(!force&&now-this.last<100)return;this.last=now;
 // Select the same pixel centers as the Rust scope sampler before crossing WASM.
 // This caps the transfer at 230400 bytes even for a 4K or 8K program frame.
 const nx=Math.min(320,w),ny=Math.min(180,h);let pixels=rgba;
 if(nx!==w||ny!==h){pixels=new Uint8Array(nx*ny*4);for(let y=0;y<ny;y++){const sy=Math.floor((2*y+1)*h/(2*ny));for(let x=0;x<nx;x++){const sx=Math.floor((2*x+1)*w/(2*nx)),a=(sy*w+sx)*4,b=(y*nx+x)*4;pixels[b]=rgba[a];pixels[b+1]=rgba[a+1];pixels[b+2]=rgba[a+2];pixels[b+3]=rgba[a+3];}}}
 const bytes=scope_rgba(this.mode.value,nx,ny,pixels),v=new DataView(bytes.buffer,bytes.byteOffset,8),sw=v.getUint32(0,true),sh=v.getUint32(4,true);
 this.canvas.width=sw;this.canvas.height=sh;this.canvas.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(bytes.subarray(8)),sw,sh),0,0);
 }
}
