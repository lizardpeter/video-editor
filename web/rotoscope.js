// The model sees only the selected asset, before effects, compositing and titles.
let model;
async function load(){
  const root=new URL("./roto-runtime/",import.meta.url);
  const {FilesetResolver,InteractiveSegmenter}=await import("./roto-runtime/vision_bundle.mjs");
  const files=await FilesetResolver.forVisionTasks(new URL("wasm",root).href);
  return InteractiveSegmenter.createFromOptions(files,{
    baseOptions:{modelAssetPath:new URL("magic_touch.tflite",root).href,delegate:"CPU"},
    outputConfidenceMasks:true
  });
}
export async function selectObject(canvas,point){
  model??=load().catch(e=>{model=null;throw e});
  const segmenter=await model;
  let alpha;
  const x=Math.min(.999999,point.x/canvas.width),y=Math.min(.999999,point.y/canvas.height);
  segmenter.segment(canvas,{keypoint:{x,y}},result=>{
    const m=result.confidenceMasks.at(-1);
    if(m.width!==canvas.width||m.height!==canvas.height)throw Error("Unexpected mask size");
    // Quantize very low confidence fringes and retain a soft boundary.
    alpha=Uint8Array.from(m.getAsFloat32Array(),v=>Math.round(255*Math.min(1,Math.max(0,(v-.12)/.76))));
  });
  if(!alpha.some(v=>v>=128))throw Error("No subject found. Click farther inside or paint a mask.");
  return alpha;
}

export function paint(mask,w,h,stroke){
  const {radius:r,points,value}=stroke;
  const dab=(x,y)=>{
    for(let j=Math.max(0,Math.floor(y-r));j<=Math.min(h-1,Math.ceil(y+r));j++)
      for(let i=Math.max(0,Math.floor(x-r));i<=Math.min(w-1,Math.ceil(x+r));i++){
        const coverage=Math.min(1,Math.max(0,r+.5-Math.hypot(i-x,j-y)));
        const k=j*w+i;
        mask[k]=Math.round(mask[k]+(value-mask[k])*coverage);
      }
  };
  dab(points[0].x,points[0].y);
  for(let i=1;i<points.length;i++){
    const a=points[i-1],b=points[i],dx=b.x-a.x,dy=b.y-a.y;
    const n=Math.max(1,Math.ceil(Math.hypot(dx,dy)/Math.max(1,r*.4)));
    for(let t=1;t<=n;t++)dab(a.x+dx*t/n,a.y+dy*t/n);
  }
}

// Coarse-to-fine RGB patch matching around a prompt or a brush dab.
// Search a local neighborhood and prefer small displacements on equal texture.
export function followPoint(a,b,w,h,point,prior={x:0,y:0}){
  const x=Math.round(point.x),y=Math.round(point.y);
  const radius=Math.min(32,Math.max(5,Math.round(Math.min(w,h)*.055)));
  let best=Infinity,dx=0,dy=0;
  let stride=2;
  const cost=(u,v)=>{
    if(x+u<0||x+u>=w||y+v<0||y+v>=h)return;
    let sum=0,n=0;
    for(let j=-9;j<=9;j+=stride)for(let i=-9;i<=9;i+=stride){
      const l=x+i,t=y+j;
      if(l<0||t<0||l>=w||t>=h||l+u<0||l+u>=w||t+v<0||t+v>=h)continue;
      const p=(t*w+l)*4,q=p+(v*w+u)*4;
      sum+=Math.abs(a[p]-b[q])+Math.abs(a[p+1]-b[q+1])+Math.abs(a[p+2]-b[q+2]);
      n++;
    }
    const score=sum/(n*3)+.085*Math.hypot(u-prior.x,v-prior.y);
    if(score<best){best=score;dx=u;dy=v}
  };
  cost(prior.x,prior.y);cost(0,0);
  for(let j=-radius;j<=radius;j+=3)for(let i=-radius;i<=radius;i+=3)cost(i,j);
  const u=dx,v=dy;
  best=Infinity;stride=1;
  for(let j=v-2;j<=v+2;j++)for(let i=u-2;i<=u+2;i++)cost(i,j);
  return {x:x+dx,y:y+dy};
}

export function moveStrokes(strokes,prev,next,w,h,delta){
  return strokes.map(s=>{
    // Track sparse control points, then join them with continuous brush marks.
    const points=[];
    let last;
    for(let i=0;i<s.points.length;i++){
      const pt=s.points[i];
      if(!last||i===s.points.length-1||Math.hypot(pt.x-last.x,pt.y-last.y)>=Math.max(2,s.radius/2)){
        points.push(followPoint(prev,next,w,h,pt,delta));
        last=pt;
      }
    }
    return {...s,points};
  });
}

export function consistent(prev,next,w,h,{x,y}){
  let a=0,b=0,overlap=0;
  for(let j=0;j<h;j++)for(let i=0;i<w;i++){
    const k=j*w+i;
    if(next[k]>=128)b++;
    if(prev[k]<128)continue;
    a++;
    if(i+x>=0&&i+x<w&&j+y>=0&&j+y<h&&next[k+y*w+x]>=128)overlap++;
  }
  return a>0&&b>0&&overlap/(a+b-overlap)>.24;
}

// Split overwritten intervals, preserving both sides even when a ramp changed.
export function replaceFrame(frames,frame){
  const out=[];
  for(const old of frames){
    if(old.end<=frame.start||old.start>=frame.end){out.push(old);continue}
    if(old.start<frame.start)out.push({...old,end:frame.start});
    if(old.end>frame.end)out.push({...old,start:frame.end});
  }
  out.push(frame);
  return out.sort((a,b)=>a.start-b.start);
}
