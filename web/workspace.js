// Presentation-only workspace controls: project data remains in the Rust engine.
export function mountWorkspace(){
 for(const list of document.querySelectorAll("[role=tablist]")){
   const tabs=[...list.querySelectorAll("[role=tab]")];const activate=tab=>{for(const b of tabs){const active=b===tab;b.setAttribute("aria-selected",String(active));b.tabIndex=active?0:-1;document.getElementById(b.dataset.tab).hidden=!active;}};
   for(const tab of tabs){tab.onclick=()=>activate(tab);tab.onkeydown=e=>{if(!["ArrowLeft","ArrowRight","Home","End"].includes(e.key))return;e.preventDefault();e.stopPropagation();const i=tabs.indexOf(tab);const next=e.key==="Home"?0:e.key==="End"?tabs.length-1:(i+(e.key==="ArrowRight"?1:-1)+tabs.length)%tabs.length;activate(tabs[next]);tabs[next].focus();};}
   activate(tabs.find(b=>b.getAttribute("aria-selected")==="true")??tabs[0]);
 }
}
