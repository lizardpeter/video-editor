// Parse top-level ISO BMFF boxes rather than searching for text inside payloads.
import assert from "node:assert/strict";
export function assertFastStart(bytes){
 const b=Buffer.from(bytes),boxes=[];
 let offset=0;
 while(offset<b.length){
   assert.ok(boxes.length<10000&&offset+8<=b.length,"Truncated or excessive MP4 boxes");
   let size=BigInt(b.readUInt32BE(offset)),header=8;
   const type=b.toString("ascii",offset+4,offset+8);
   if(size===1n){assert.ok(offset+16<=b.length);size=b.readBigUInt64BE(offset+8);header=16;}
   else if(size===0n)size=BigInt(b.length-offset);
   if(type==="uuid")header+=16;
   assert.ok(size>=BigInt(header)&&size<=BigInt(b.length-offset),"Invalid "+type+" box size");
   boxes.push({type,offset});offset+=Number(size);
 }
 const moov=boxes.find(x=>x.type==="moov"),mdat=boxes.find(x=>x.type==="mdat");
 assert.ok(moov&&mdat&&moov.offset<mdat.offset,"Expected moov before first mdat: "+JSON.stringify(boxes));
 return boxes;
}
