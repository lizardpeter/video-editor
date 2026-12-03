// Non-drop-frame timecode, with integer rational frame boundaries.
const T=240000;
export function frameTick(f,p){return Number(BigInt(f)*BigInt(T)*BigInt(p.fps.den)/BigInt(p.fps.num));}
export function frameAt(t,p){const n=BigInt(t)*BigInt(p.fps.num),d=BigInt(T)*BigInt(p.fps.den);return Number((n+d/2n)/d);}
export function frameCount(p){const n=BigInt(p.duration)*BigInt(p.fps.num),d=BigInt(T)*BigInt(p.fps.den);return Number((n+d-1n)/d);}
export function formatTimecode(t,p){
 const f=t===p.duration?frameCount(p):frameAt(t,p),rate=Math.max(1,Math.round(p.fps.num/p.fps.den)),s=Math.floor(f/rate);
 return [Math.floor(s/3600),Math.floor(s/60)%60,s%60,f%rate].map((v,i)=>String(v).padStart(i===3?Math.max(2,String(rate-1).length):2,"0")).join(":");
}
export function parseTimecode(s,p){
 const m=/^(\d{2,6}):([0-5]\d):([0-5]\d):(\d{2,3})$/.exec(s.trim());
 if(!m)throw Error("Use HH:MM:SS:FF (non-drop-frame timecode)");
 const rate=Math.max(1,Math.round(p.fps.num/p.fps.den)),f=Number(m[4]);if(f>=rate)throw Error("Frame number exceeds nominal FPS");
 const frame=((Number(m[1])*3600+Number(m[2])*60+Number(m[3]))*rate)+f;
 if(frame>frameCount(p))throw Error("Timecode is beyond the timeline");
 return Math.min(p.duration,frameTick(frame,p));
}
export function markRange(p,which,tick){
 const r=p.timeline_range??{start:0,end:p.duration},f=frameAt(tick,p);
 const value=tick===p.duration?p.duration:Math.min(p.duration,Math.max(0,frameTick(f,p)));
 let start=which==="in"?value:r.start,end=which==="out"?value:r.end;
 if(start>=end)throw Error("Timeline out must be after in");
 return {start,end};
}
