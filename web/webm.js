// Minimal finite WebM muxer. VP8/VP9 with optional Opus, millisecond timecodes.
// Encoded chunks are copied before callbacks return; original media is untouched.
const textEncoder=new TextEncoder();
function concat(parts){const n=parts.reduce((s,p)=>s+p.length,0),out=new Uint8Array(n);let at=0;for(const p of parts){out.set(p,at);at+=p.length;}return out;}
function hex(s){return Uint8Array.from(s.match(/../g),x=>parseInt(x,16));}
function uint(n){
 if(!Number.isSafeInteger(n)||n<0)throw Error("Invalid EBML integer");
 let x=BigInt(n),bytes=[];do{bytes.unshift(Number(x&255n));x>>=8n;}while(x);return Uint8Array.from(bytes);
}
function size(n){
 if(!Number.isSafeInteger(n)||n<0)throw Error("Invalid EBML size");
 const x=BigInt(n);
 for(let len=1;len<=8;len++){const marker=1n<<BigInt(7*len);if(x<marker-1n){let v=x|marker,out=new Uint8Array(len);for(let i=len-1;i>=0;i--){out[i]=Number(v&255n);v>>=8n;}return out;}}
 throw Error("WebM element too large");
}
function element(id,data){return concat([hex(id),size(data.length),data]);}
function fixedPosition(id,n){const b=new Uint8Array(8);new DataView(b.buffer).setBigUint64(0,BigInt(n),false);return element(id,b);}
const U=(id,n)=>element(id,uint(n)),S=(id,s)=>element(id,textEncoder.encode(s)),M=(id,parts)=>element(id,concat(parts));
function F(id,n){const b=new Uint8Array(8);new DataView(b.buffer).setFloat64(0,n,false);return element(id,b);}
export function muxWebM(chunks,{width,height,fpsNum,fpsDen,codec,durationUs,audio=null}){
 if(!chunks.length||!chunks[0].key)throw Error("WebM requires initial keyframe");
 if(!["V_VP8","V_VP9","V_AV1"].includes(codec))throw Error("Unsupported WebM codec");
 const ebml=M("1a45dfa3",[U("4286",1),U("42f7",1),U("42f2",4),U("42f3",8),S("4282","webm"),U("4287",4),U("4285",2)]);
 const info=M("1549a966",[U("2ad7b1",1000000),S("4d80","Video Editor"),S("5741","Video Editor"),F("4489",durationUs/1000)]);
 const tracks=[M("ae",[U("d7",1),U("73c5",1),U("83",1),U("9c",0),S("86",codec),U("23e383",Math.round(1e9*fpsDen/fpsNum)),M("e0",[U("b0",width),U("ba",height)])])];
 if(audio)tracks.push(M("ae",[U("d7",2),U("73c5",2),U("83",2),U("9c",0),S("86","A_OPUS"),element("63a2",audio.header),U("56aa",audio.delayNs),U("56bb",80000000),M("e1",[F("b5",48000),U("9f",2)])]));
 const track=M("1654ae6b",tracks);
 const all=chunks.map(c=>({...c,track:1}));
 if(audio)all.push(...audio.packets.map((c,i)=>({...c,discard:i===audio.packets.length-1?audio.discardNs:0})));
 all.sort((a,b)=>a.timestamp-b.timestamp||a.track-b.track);
 let clusters=[],blocks=[],base=0,last=-1,cueTime=null;
 function flush(){if(blocks.length){clusters.push({data:M("1f43b675",[U("e7",base),...blocks]),cueTime});blocks=[];cueTime=null;}}
 for(const c of all){
   const ms=Math.round(c.timestamp/1000);
   if(ms<last)throw Error("Out-of-order WebM timestamps");last=ms;
   if(!blocks.length||(c.track===1&&c.key)||ms-base>30000){flush();base=ms;}
   if(c.track===1&&c.key)cueTime=ms;
   const header=new Uint8Array(4);header[0]=0x80|c.track;new DataView(header.buffer).setInt16(1,ms-base,false);header[3]=c.key?0x80:0;
   if(c.discard){header[3]=0;const padding=new Uint8Array(8);new DataView(padding.buffer).setBigInt64(0,BigInt(c.discard),false);blocks.push(M("a0",[element("a1",concat([header,c.data])),element("75a2",padding)]));}
   else blocks.push(element("a3",concat([header,c.data])));
 }
 flush();
 // All positions are relative to the start of the Segment payload.
 // Fixed-width position fields make SeekHead sizing independent of actual offsets.
 const seekEntry=(id,position)=>M("4dbb",[element("53ab",hex(id)),fixedPosition("53ac",position)]);
 const seekHead=(infoPos,tracksPos,cuesPos)=>M("114d9b74",[seekEntry("1549a966",infoPos),seekEntry("1654ae6b",tracksPos),seekEntry("1c53bb6b",cuesPos)]);
 const infoPos=seekHead(0,0,0).length,tracksPos=infoPos+info.length;
 const cuesPos=tracksPos+track.length;
 // Put the seek index ahead of media. Fixed-width offsets prevent a
 // circular dependency between index size and the cluster positions.
 const makeCues=(first)=>{let position=first;const points=[];
   for(const cluster of clusters){
     if(cluster.cueTime!==null)points.push(M("bb",[U("b3",cluster.cueTime),M("b7",[U("f7",1),fixedPosition("f1",position)])]));
     position+=cluster.data.length;
   }
   return M("1c53bb6b",points);
 };
 const cues=makeCues(cuesPos+makeCues(0).length);
 const head=seekHead(infoPos,tracksPos,cuesPos);
 const parts=[head,info,track,cues,...clusters.map(c=>c.data)],length=parts.reduce((n,p)=>n+p.length,0);
 return new Blob([ebml,hex("18538067"),size(length),...parts],{type:"video/webm"});
}
