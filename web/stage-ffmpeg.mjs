// Stage the pinned single-thread core; no Worker wrapper or CDN.
import fs from "node:fs/promises";
const target="ffmpeg-runtime";
await fs.rm(target,{recursive:true,force:true});
await fs.mkdir(target,{recursive:true});
await fs.cp("node_modules/@ffmpeg/core/dist/esm",target+"/core",{recursive:true});
for(const file of await fs.readdir("node_modules/@ffmpeg/core"))if(/^(license|copying|notice|readme)/i.test(file))await fs.copyFile("node_modules/@ffmpeg/core/"+file,target+"/"+file);
await fs.writeFile(target+"/SOURCE.md","FFmpeg WASM single-thread core 0.12.10. GPL components and build sources: https://github.com/ffmpegwasm/ffmpeg.wasm .\n");
