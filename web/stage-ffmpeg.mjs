// Stage the pinned local worker and core. No third-party CDN is used at runtime.
import fs from "node:fs/promises";
import path from "node:path";
const target="ffmpeg-runtime";
await fs.mkdir(target,{recursive:true});
await fs.cp("node_modules/@ffmpeg/ffmpeg/dist/esm",path.join(target,"wrapper"),{recursive:true});
await fs.cp("node_modules/@ffmpeg/core/dist/esm",path.join(target,"core"),{recursive:true});
for(const [name,source] of [["wrapper","node_modules/@ffmpeg/ffmpeg"],["core","node_modules/@ffmpeg/core"]]){
  for(const file of await fs.readdir(source)){if(/^(license|copying|notice|readme)/i.test(file)){await fs.copyFile(path.join(source,file),path.join(target,name+"-"+file));}}
}
await fs.writeFile(path.join(target,"SOURCE.md"),"Pinned upstream ffmpeg.wasm wrapper 0.12.15 and core 0.12.10. Source and build recipes: https://github.com/ffmpegwasm/ffmpeg.wasm/releases/tag/v0.12.15 ; https://github.com/ffmpegwasm/ffmpeg.wasm . Core includes GPL components; see upstream licensing and corresponding build sources.\n");
