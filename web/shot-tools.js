// All edits go through the same Rust transactions as the native editor.
const styles = {
  whip_left:"Whip left", whip_right:"Whip right", rise:"Rise", fall:"Fall",
  push_in:"Push in", pull_out:"Pull out", spin:"Spin", flash:"Flash",
  prism:"RGB split", ripple:"Ripple"
};

export function mountShots(root, {p, clip, edit, status, seek}) {
  const rate=p.fps.num/(240000*p.fps.den);
  const atFrame=n=>Math.floor(n*240000*p.fps.den/p.fps.num);
  const post = op => {
    try { edit([op]); } catch (e) { status(String(e)); }
  };
  function row() {
    const div=document.createElement("div");
    div.className="surface-actions shot-tools";
    root.append(div);
    return div;
  }
  function field(parent, title, input) {
    const label=document.createElement("label");
    label.append(title, input);
    parent.append(label);
    return input;
  }
  function number(parent,title,value,min,max) {
    const el=document.createElement("input");
    el.type="number"; el.min=min; el.max=max; el.step=1; el.value=value;
    return field(parent,title,el);
  }
  function button(parent,title,fn) {
    const el=document.createElement("button");
    el.type="button"; el.textContent=title; el.onclick=fn;
    parent.append(el);
    return el;
  }
  const join=p.clips.filter(c=>c.track===clip.track && c.start===clip.start+clip.duration
    && p.assets[c.asset].kind!=="audio");
  if (join.length===1) {
    const right=join[0];
    const edge=clip.effects?.find(f=>f.edge?.side==="out")?.edge;
    const other=right.effects?.find(f=>f.edge?.side==="in")?.edge;
    const controls=row();
    const select=field(controls,"Transition out",document.createElement("select"));
    for (const [key,name] of Object.entries(styles)) select.add(new Option(name,key));
    if (edge) select.value=edge.style;
    const max=Math.min(120,Math.floor((Math.min(clip.duration,right.duration)+0.99999)*rate));
    const duration=number(controls,"Frames per side",edge?Math.round(edge.ticks*rate):Math.min(max,5),2,max);
    const amount=number(controls,"Strength (%)",Math.round((edge?.strength??0.55)*100),1,100);
    const actions=row();
    const send=(style)=>post({op:"cut_transition",left:clip.id,right:right.id,style,
      ticks:style?atFrame(duration.valueAsNumber):0,strength:style?amount.valueAsNumber/100:1});
    button(actions,edge?"Update transition":"Add transition",()=>{
      if(duration.reportValidity() && amount.reportValidity()) send(select.value);
    }).disabled=max<2;
    button(actions,"View cut",()=>seek(Math.ceil(right.start*rate)));
    if (edge || other) button(actions,"Clear transition",()=>send(null));
  } else {
    row().textContent="For a transition, end this shot where the next one starts on the same track.";
  }
  const source=p.assets[clip.asset];
  const linked=Object.values(p.caption_links??{}).some(l=>l.clip_id===clip.id);
  if (linked || (source.has_audio && clip.gain!==0)) {
    row().textContent="Separate linked narration or mute embedded sound before replacing picture.";
    return;
  }
  const controls=row();
  const select=field(controls,"Replacement source",document.createElement("select"));
  for (const [key,a] of Object.entries(p.assets)) {
    if (a.kind==="audio" || (clip.ramp && a.kind!=="video")) continue;
    const item=new Option(a.path,key);
    item.disabled=a.kind==="video" && a.duration<(clip.ramp?.length??clip.duration);
    select.add(item);
  }
  select.value=clip.asset;
  const start=number(controls,"Source in (ticks)",0,0,0);
  const refresh=()=>{
    const a=p.assets[select.value];
    const min=clip.ramp?.offset??0;
    start.min=min;
    start.max=a.kind==="image"?Number.MAX_SAFE_INTEGER:a.duration-(clip.ramp?.length??clip.duration)+min;
    start.value=select.value===clip.asset?clip.source_in:min;
  };
  select.onchange=refresh; refresh();
  button(row(),"Replace picture",()=>{
    if (start.reportValidity()) post({op:"replace_shot",id:clip.id,asset:select.value,source_in:start.valueAsNumber});
  });
  row().textContent="Keeps this shot’s timing and effects. New audio stays muted.";
}
