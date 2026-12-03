// Ogg Opus packet muxer (RFC 7845). No WASM FFmpeg/libopus path or Workers.
import {encodeOpus} from "./opus.js";
const text=new TextEncoder();
const table=Uint32Array.from({length:256},(_,i)=>{
 let crc=(i<<24)>>>0;for(let bit=0;bit<8;bit++)crc=((crc<<1)^((crc&0x80000000)?0x04c11db7:0))>>>0;return crc;
});
export function oggCRC(bytes){let crc=0;for(const b of bytes)crc=((crc<<8)^table[((crc>>>24)^b)&255])>>>0;return crc;}
function page(packet,flags,granule,sequence,serial){
 if(!(packet instanceof Uint8Array)||packet.length>65024)throw Error("Ogg packet exceeds page limit");
 const segments=Math.floor(packet.length/255)+1;
 const out=new Uint8Array(27+segments+packet.length),v=new DataView(out.buffer);
 out.set(text.encode("OggS"));out[4]=0;out[5]=flags;
 v.setBigUint64(6,BigInt(granule),true);v.setUint32(14,serial,true);v.setUint32(18,sequence,true);
 out[26]=segments;out.fill(255,27,27+segments-1);out[26+segments]=packet.length%255;out.set(packet,27+segments);
 v.setUint32(22,oggCRC(out),true);return out;
}
export function muxOggOpus(encoded,samples){
 const {header,packets}=encoded;
 if(!Number.isSafeInteger(samples)||samples<=0||header.length<19||new TextDecoder().decode(header.subarray(0,8))!=="OpusHead"||header[9]!==2)throw Error("Invalid Opus stream");
 const skip=new DataView(header.buffer,header.byteOffset,header.byteLength).getUint16(10,true);
 const end=skip+samples;
 if(packets.length!==Math.ceil(end/960))throw Error("Opus packet count does not cover exact duration");
 const vendor=text.encode("video-editor"),tags=new Uint8Array(16+vendor.length),v=new DataView(tags.buffer);
 tags.set(text.encode("OpusTags"));v.setUint32(8,vendor.length,true);tags.set(vendor,12);v.setUint32(12+vendor.length,0,true);
 const serial=0x56454f50,pages=[page(header,2,0,0,serial),page(tags,0,0,1,serial)];
 for(let i=0;i<packets.length;i++){const final=i===packets.length-1;pages.push(page(packets[i].data,final?4:0,final?end:(i+1)*960,i+2,serial));}
 return new Blob(pages,{type:"audio/ogg"});
}
export async function exportOggOpus({pcm,bitrate=192000,signal,progress=()=>{}}){
 progress({phase:"Encoding Opus with WebCodecs"});
 const encoded=await encodeOpus(pcm,signal,bitrate);signal?.throwIfAborted();
 return {blob:muxOggOpus(encoded,pcm.length/2),extension:"opus",codec:"opus"};
}
