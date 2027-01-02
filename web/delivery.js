// Delivery settings are ephemeral, independent of the editable project.
export function deliveryPlan(p,{size="project",width=p.width,height=p.height,rate="project",range="entire",from=0,to=p.duration/240000}={}){
 const T=240000;
 const sizes={"720p":[1280,720],"1080p":[1920,1080],"1440p":[2560,1440],"4k":[3840,2160],"vertical1080":[1080,1920],"square1080":[1080,1080]};
 if(size==="project"){width=p.width;height=p.height;}else if(size!=="custom"){if(!sizes[size])throw Error("Unknown delivery resolution");[width,height]=sizes[size];}
 const [fpsNum,fpsDen]=rate==="project"?[p.fps.num,p.fps.den]:rate.split("/").map(Number);
 if(![width,height,fpsNum,fpsDen].every(Number.isSafeInteger)||width<2||height<2||width>16384||height>16384||width%2||height%2||width*height>16777216||fpsNum<1||fpsDen<1||fpsNum/fpsDen>240)throw Error("Invalid delivery resolution or frame rate (even dimensions, up to 16 Mi pixels)");
 if(!["entire","marked","custom"].includes(range))throw Error("Unknown delivery range");
 const start=range==="entire"?0:range==="marked"?p.timeline_range?.start:Math.round(from*T),end=range==="entire"?p.duration:range==="marked"?p.timeline_range?.end:Math.round(to*T);
 if(![start,end].every(Number.isSafeInteger)||start<0||end>p.duration||end<=start)throw Error("Invalid export in/out range");
 const denominator=BigInt(T)*BigInt(fpsDen),numerator=BigInt(end-start)*BigInt(fpsNum);
 const frames=Number((numerator+denominator-1n)/denominator);
 if(frames<1||frames>1000000)throw Error("Invalid output frame count");
 return {width,height,fpsNum,fpsDen,start,end,frames,audioStart:Math.ceil(start/5),audioEnd:Math.ceil(end/5)};
}
export function fitGeometry(sourceWidth,sourceHeight,width,height,mode="fit"){
 if(![sourceWidth,sourceHeight,width,height].every(n=>Number.isSafeInteger(n)&&n>0)||!["fit","fill"].includes(mode))throw Error("Invalid output fitting");
 const ratio=(mode==="fill"?Math.max:Math.min)(width/sourceWidth,height/sourceHeight);
 const w=Math.max(1,Math.round(sourceWidth*ratio)),h=Math.max(1,Math.round(sourceHeight*ratio));
 if(w>16384||h>16384)throw Error("Output fitting exceeds compositor geometry limit");
 return {x:Math.floor((width-w)/2),y:Math.floor((height-h)/2),width:w,height:h};
}


// Shared with WebCodecs; estimates must use the same default as the encoder.
export function defaultVideoBitrate(width,height,fps){return Math.max(250000,Math.min(60000000,Math.round(width*height*fps*0.12)));}
export function deliveryEstimate(q,settings,hasAudio){
 const duration=q.frames*q.fpsDen/q.fpsNum;
 const rawBytes=q.width*q.height*4*q.frames;
 const fixed=settings.format==="webp"||settings.backend==="ffmpeg"&&(["mov","mov4444","gif"].includes(settings.format)||settings.bitrate===null);
 const videoBitrate=fixed?null:settings.bitrate??defaultVideoBitrate(q.width,q.height,q.fpsNum/q.fpsDen);
 const audioBitrate=hasAudio?(settings.format==="mov"?48000*2*16:settings.format==="mov4444"?48000*2*32:settings.audioBitrate):0;
 if(videoBitrate!==null&&(!Number.isFinite(videoBitrate)||videoBitrate<100000||videoBitrate>200000000))throw Error("Invalid video bitrate");
 if(!Number.isFinite(audioBitrate)||audioBitrate<0)throw Error("Invalid audio bitrate");
 return {duration,rawBytes,videoBitrate,audioBitrate,estimatedBytes:videoBitrate===null?null:Math.round(duration*(videoBitrate+audioBitrate)/8)};
}
export function hasDeliveryAudio(p,q,settings,audible){
 return !["gif","webp"].includes(settings.format)&&settings.includeAudio&&p.clips.some(c=>c.streams!=="video"&&c.start<q.end&&c.start+c.duration>q.start&&audible.has(c.track)&&c.gain>0&&(p.assets[c.asset].has_audio||p.assets[c.asset].kind==="audio"));
}

/** Same framing as fitGeometry, rounded to even internal dimensions for the
 * project renderer. Fit never exceeds the output; Fill never leaves a gap. */
export function renderFitGeometry(sourceWidth,sourceHeight,width,height,mode="fit"){
 const g=fitGeometry(sourceWidth,sourceHeight,width,height,mode);
 const even=n=>Math.max(2,mode==="fill"?Math.ceil(n/2)*2:Math.floor(n/2)*2);
 const w=even(g.width),h=even(g.height);
 if(w>16384||h>16384)throw Error("Fitted composition exceeds geometry limit");
 return {x:Math.floor((width-w)/2),y:Math.floor((height-h)/2),width:w,height:h};
}
