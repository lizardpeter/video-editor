// Controls for the shared procedural generator, not a second rendering implementation.
export function mountGenerator(parent,options,create,status){
 const g=structuredClone(options.default);
 function field(label,input){const l=document.createElement("label");l.className="field";l.textContent=label;l.append(input);parent.append(l);}
 function select(key,label,items){const s=document.createElement("select");for(const m of items){const o=document.createElement("option");o.value=m.id;o.textContent=m.name;s.append(o);}s.value=g[key];s.onchange=()=>g[key]=s.value;field(label,s);}
 function number(key,label,min,max,step,curve=false){const i=document.createElement("input");i.type="number";i.min=min;i.max=max;i.step=step;i.value=curve?g[key].default:g[key];i.onchange=()=>{if(curve)g[key].default=Number(i.value);else g[key]=Number(i.value);};field(label,i);}
 function color(key,label){const c=document.createElement("input");c.type="color";c.value="#"+g[key].slice(0,3).map(v=>v.toString(16).padStart(2,"0")).join("");c.oninput=()=>{g[key]=[1,3,5].map(i=>parseInt(c.value.slice(i,i+2),16)).concat(g[key][3]);};field(label,c);const a=document.createElement("input");a.type="range";a.min=0;a.max=255;a.value=g[key][3];a.oninput=()=>g[key][3]=Number(a.value);field(label+" alpha",a);}
 select("shape","Shape",options.shapes);select("fill","Fill",options.fills);
 number("width","Width",1,4096,1);number("height","Height",1,4096,1);color("color_a","Color A");color("color_b","Color B");
 number("angle","Angle (°)",-36000,36000,1,true);number("radius","Corner radius",0,.5,.01,true);number("ring_width","Ring width",0,.5,.01,true);number("checker_size","Checker px",1,4096,1);
 const b=document.createElement("button");b.textContent="Create generated asset";b.onclick=()=>{try{create(structuredClone(g),options.shapes.find(s=>s.id===g.shape).name+" / "+options.fills.find(f=>f.id===g.fill).name);status("Generated asset created");}catch(e){status(String(e));}};parent.append(b);
}
