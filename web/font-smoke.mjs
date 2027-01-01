import {chromium} from "playwright";
import assert from "node:assert/strict";
const id="7b2a2ee8f09aa0b57ad689dac5a64efc4a04fc367684fce1600986d138619ef6";
const browser=await chromium.launch({headless:true,args:["--disable-gpu"]});
try{
 const page=await browser.newPage();
 await page.goto("http://127.0.0.1:8080/web/tools.html");
 await page.waitForSelector('body[data-ready="true"]',{timeout:60000});
 await page.selectOption("#mode","cpu");
 await page.waitForFunction(()=>window.editorTest.compositor.mode==="cpu");
 await page.waitForFunction(id=>window.editorTest.fontIds().includes(id),id);
 await page.getByRole("tab",{name:"Fonts",exact:true}).click();
 await page.locator("#fonts .asset").filter({hasText:"7b2a2ee8"}).getByRole("button",{name:"Set default",exact:true}).click();
 await page.waitForFunction(id=>window.editorTest.defaultFont()===id,id);
 await page.evaluate(()=>window.editorTest.apply([{op:"add_caption",caption:{id:"futura-test",words:[{text:"FUTURA",start:0,end:120000},{text:"BOLD",start:120000,end:240000}]}}]));
 assert.equal(await page.evaluate(()=>window.editorTest.getProject().captions[0].font_id),id);
 await page.waitForFunction(()=>{const c=document.getElementById("view"),d=c.getContext("2d").getImageData(0,0,c.width,c.height).data;for(let i=0;i<d.length;i+=4)if(d[i]===255&&d[i+1]===224&&d[i+2]===0)return true;return false;});
 await page.screenshot({path:"web-futura.png"});
 await page.getByRole("tab",{name:"Clip",exact:true}).click();
 await page.getByLabel("futura-test caption preset",{exact:true}).selectOption("highlight_pill");
 await page.getByRole("button",{name:"Apply caption preset",exact:true}).click();
 await page.waitForFunction(()=>window.editorTest.getProject().captions[0].style.active_background[3]===255);
 await page.waitForFunction(()=>{const c=document.getElementById("view"),d=c.getContext("2d").getImageData(0,0,c.width,c.height).data;let yellow=0,dark=0;for(let i=0;i<d.length;i+=4){if(d[i]===255&&d[i+1]===224&&d[i+2]===0)yellow++;if(d[i]===18&&d[i+1]===20&&d[i+2]===24)dark++;}return yellow>100&&dark>10;});
 await page.screenshot({path:"web-caption-pill.png"});

 await page.getByRole("tab",{name:"Agent",exact:true}).click();
 const words=["THIS","IS","A","TIMED","CAPTION"].map((text,i)=>({text,start:240000+i*60000,end:240000+(i+1)*60000}));
 await page.locator("#caption-transcript").setInputFiles({name:"words.json",mimeType:"application/json",buffer:Buffer.from(JSON.stringify(words))});
 await page.locator("#caption-count").fill("2");
 await page.locator("#caption-pop").fill("18");
 await page.getByRole("button",{name:"Create timed captions",exact:true}).click();
 await page.waitForFunction(()=>window.editorTest.getProject().captions.length===4);
 const groups=await page.evaluate(()=>window.editorTest.getProject().captions.slice(1));
 assert.deepEqual(groups.map(c=>c.words.length),[2,2,1]);assert.deepEqual(groups.flatMap(c=>c.words),words);
 assert.ok(groups.every(c=>c.font_id===id&&c.style.word_pop===0.18));
 await page.locator("#scrub").evaluate(e=>{e.value=32;e.dispatchEvent(new Event("input",{bubbles:true}));});
 await page.waitForFunction(()=>{const d=document.getElementById("view").getContext("2d").getImageData(0,0,1280,720).data;for(let i=0;i<d.length;i+=4)if(d[i]===255&&d[i+1]===224&&d[i+2]===0)return true;return false;});

 await page.evaluate(()=>window.editorTest.flushDraft());
 await page.reload();await page.waitForSelector('body[data-ready="true"]');
 assert.ok((await page.evaluate(()=>window.editorTest.fontIds())).includes(id));
 assert.equal(await page.evaluate(()=>window.editorTest.defaultFont()),id);
 assert.equal(await page.evaluate(()=>window.editorTest.getProject().captions[0].font_id),id);
 assert.equal(await page.evaluate(()=>window.editorTest.getProject().captions[0].style.active_background[3]),255);

 await page.locator("#scrub").evaluate(e=>{e.value=0;e.dispatchEvent(new Event("input",{bubbles:true}));});
 await page.getByRole("tab",{name:"Clip",exact:true}).click();
 await page.getByLabel("futura-test caption preset",{exact:true}).selectOption("gaming_red");
 await page.getByRole("button",{name:"Apply caption preset",exact:true}).first().click();
 await page.waitForFunction(()=>window.editorTest.getProject().captions[0].style.fill[0]===255&&window.editorTest.getProject().captions[0].style.fill[1]===0);
 await page.evaluate(()=>{const e=window.editorTest,c=e.getProject().captions[0];e.apply([{op:"set_caption_words",id:c.id,words:[{text:"Zombies",start:0,end:240000}]},{op:"set_caption_style",id:c.id,style:{...c.style,offset_y:-0.35}}]);});
 await page.waitForFunction(()=>{const c=document.getElementById("view"),d=c.getContext("2d").getImageData(0,0,c.width,c.height).data;let red=0;for(let i=0;i<d.length;i+=4)if(d[i]===255&&d[i+1]===0&&d[i+2]===0)red++;return red>500;});
 await page.screenshot({path:"web-caption-gaming.png"});
 await page.getByLabel("Letter spacing",{exact:true}).first().fill("0.12");
 await page.waitForFunction(()=>window.editorTest.getProject().captions[0].style.tracking_em===0.12);
 await page.getByLabel("Word spacing",{exact:true}).first().fill("0.55");
 await page.waitForFunction(()=>window.editorTest.getProject().captions[0].style.word_spacing_em===0.55);
 await page.waitForFunction(()=>{const c=document.getElementById("view"),d=c.getContext("2d").getImageData(0,0,c.width,c.height).data;let red=0;for(let i=0;i<d.length;i+=4)if(d[i]===255&&d[i+1]===0&&d[i+2]===0)red++;return red>500;});
 await page.screenshot({path:"web-caption-gaming-spaced.png"});
 for(const preset of ["neon_cyan","neon_magenta","neon_red","synthwave_purple","toxic_green"]){
   await page.getByLabel("futura-test caption preset",{exact:true}).selectOption(preset);
   await page.getByRole("button",{name:"Apply caption preset",exact:true}).first().click();
   const style=await page.evaluate(()=>window.editorTest.getProject().captions[0].style);
   assert.ok(style.glow[3]>0&&style.core_glow[3]>0&&style.active_glow_boost>0);
   await page.waitForFunction(({rgb})=>{const c=document.getElementById("view"),d=c.getContext("2d").getImageData(0,0,c.width,c.height).data;let halo=0;for(let i=0;i<d.length;i+=4){const a=d[i],b=d[i+1],c=d[i+2];if(rgb[0]>rgb[1]*1.4&&rgb[0]>rgb[2]*1.4?a>b*1.5&&a>c*1.5&&a>60:rgb[1]>rgb[0]*1.4&&rgb[1]>rgb[2]*1.4?b>a*1.5&&b>c*1.5&&b>60:rgb[2]>rgb[0]*1.4?c>a*1.5&&c>60:a>b*1.5&&c>b*1.5&&a>60)halo++;}return halo>100;},{rgb:style.glow.slice(0,3)});
   await page.screenshot({path:"web-caption-"+preset+".png"});
 }


 console.log("Automatic bundled Futura discovery, exact hash, CFF caption rendering and persistence passed");
}finally{await browser.close();}
