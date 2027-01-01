// A small canvas gives clips with offscreen or very close corners a numeric fallback.
const full = [[0,0],[1,0],[1,1],[0,1]];
const names = ["Top left","Top right","Bottom right","Bottom left"];
let refresh = null;
export function clearSurface(){ refresh=null; }
export function updateSurface(){ refresh?.(); }

export function mountSurface(parent,clip,engine,local,edit,status){
  refresh = null;
  const submit = surface => edit([{op:"set_surface",id:clip.id,surface}]);
  const actions = document.createElement("div");
  actions.className = "surface-actions";
  function attempt(fn){
    try { fn(); }
    catch(error){ status(String(error)); refresh?.(true); }
  }
  function button(label,fn){
    const b=document.createElement("button");
    b.type="button"; b.textContent=label; b.onclick=()=>attempt(fn);
    actions.append(b);
    return b;
  }
  if(!clip.surface){
    button("Fly to full frame",()=>edit([{op:"fly_to_full_frame",id:clip.id}]));
    button("Pin to four corners",()=>submit({keys:[{tick:local(),corners:full}]}));
    parent.append(actions);
    return;
  }
  const keys=clip.surface.keys;
  const at=tick=>JSON.parse(engine.surface_corners(clip.id,tick));
  const save=(tick,corners)=>{
    const next=keys.filter(k=>k.tick!==tick);
    next.push({tick,corners}); next.sort((a,b)=>a.tick-b.tick);
    submit({keys:next});
  };
  const canvas=document.createElement("canvas");
  canvas.width=540; canvas.height=304; canvas.className="surface-plane";
  canvas.setAttribute("aria-label","Drag the four corner handles or enter percentages below");
  const ctx=canvas.getContext("2d");
  const note=document.createElement("small");
  note.className="muted";
  const inputs=[];
  const grid=document.createElement("div"); grid.className="surface-grid";
  for(const [i,name] of names.entries()){
    const label=document.createElement("span");label.textContent=name;grid.append(label);
    for(const [axis,coord] of ["X","Y"].entries()){
      const input=document.createElement("input");
      input.type="number"; input.min="-800";input.max="900";input.step="any";
      input.setAttribute("aria-label",name+" "+coord+" (%)");
      input.onchange=()=>attempt(()=>{
        if(!input.checkValidity()||!Number.isFinite(input.valueAsNumber)) throw Error("Use a percentage from −800 to 900");
        const tick=local(),corners=at(tick);
        corners[i][axis]=input.valueAsNumber/100;
        save(tick,corners);
      });
      inputs.push(input);grid.append(input);
    }
  }
  const add=button("Add key",()=>save(local(),at(local())));
  button("Fill frame",()=>save(local(),full));
  const del=button("Delete key",()=>submit({keys:keys.filter(k=>k.tick!==local())}));
  button("Remove corner pin",()=>submit(null));
  parent.append(canvas,note,grid,actions);
  const screen=([x,y])=>[30+480*x,17+270*y];
  function paint(corners,force=false){
    ctx.clearRect(0,0,540,304);
    ctx.strokeStyle="#505963";ctx.lineWidth=2;ctx.strokeRect(30,17,480,270);
    ctx.beginPath();
    corners.forEach((point,i)=>{const [x,y]=screen(point);i?ctx.lineTo(x,y):ctx.moveTo(x,y);});
    ctx.closePath();ctx.fillStyle="#398bda33";ctx.fill();
    ctx.strokeStyle="#69baff";ctx.lineWidth=3;ctx.stroke();
    corners.forEach((point,i)=>{
      const [x,y]=screen(point);
      ctx.beginPath();ctx.arc(x,y,10,0,2*Math.PI);ctx.fillStyle=i?"#c5e8ff":"#61dbff";ctx.fill();
    });
    corners.flat().forEach((v,i)=>{
      if(force||inputs[i]!==document.activeElement)inputs[i].value=String(Number((100*v).toFixed(3)));
    });
  }
  let drag=null;
  function point(event){
    const b=canvas.getBoundingClientRect();
    return [(event.clientX-b.left)*540/b.width,(event.clientY-b.top)*304/b.height];
  }
  canvas.onpointerdown=e=>{
    if(drag||e.button!==0)return;
    const tick=local(),corners=at(tick),[x,y]=point(e);
    const dist=corners.map(c=>{const [u,v]=screen(c);return Math.hypot(x-u,y-v);});
    const best=Math.min(...dist);if(best>28)return;
    canvas.setPointerCapture(e.pointerId);
    drag={tick,corners,i:dist.indexOf(best),id:e.pointerId,changed:false};
  };
  canvas.onpointermove=e=>{
    if(!drag||drag.id!==e.pointerId)return;
    const [x,y]=point(e);drag.corners[drag.i]=[(x-30)/480,(y-17)/270];
    drag.changed=true;paint(drag.corners);
  };
  canvas.onpointerup=e=>{
    if(!drag||drag.id!==e.pointerId)return;
    const d=drag;drag=null;
    if(d.changed)attempt(()=>save(d.tick,d.corners));
  };
  canvas.onlostpointercapture=()=>{if(drag){drag=null;refresh?.(true);}};
  refresh=(force=false)=>{
    if(!parent.isConnected){refresh=null;return;}
    if(drag)return;
    const t=local(),isKey=keys.some(k=>k.tick===t);
    add.disabled=isKey;del.disabled=!isKey||keys.length===1;
    note.textContent=keys.length+(keys.length===1?" key":" keys")+" · X and Y in %";
    paint(at(t),force);
  };
  refresh();
}
