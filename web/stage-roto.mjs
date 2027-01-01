// Stage first-party URLs for the lazy-loaded local segmenter. No CDN at runtime.
import fs from "node:fs/promises";
import {createHash} from "node:crypto";
import {execFileSync} from "node:child_process";
const dir="roto-runtime";
const vision="node_modules/@mediapipe/tasks-vision";
const url="https://storage.googleapis.com/mediapipe-models/interactive_segmenter/magic_touch/float32/1/magic_touch.tflite";
const digest="e24338a717c1b7ad8d159666677ef400babb7f33b8ad60c4d96db4ecf694cd25";
const model=process.env.ROTO_MODEL ? await fs.readFile(process.env.ROTO_MODEL) :
  execFileSync("curl",["--fail","--silent","--show-error","--location","--retry","3",url],{maxBuffer:8<<20});
if(createHash("sha256").update(model).digest("hex")!==digest)throw Error("Unexpected MagicTouch model");
await fs.mkdir(dir,{recursive:true});
await fs.writeFile(dir+"/magic_touch.tflite",model);
await fs.copyFile(vision+"/vision_bundle.mjs",dir+"/vision_bundle.mjs");
await fs.cp(vision+"/wasm",dir+"/wasm",{recursive:true});
await fs.writeFile(dir+"/SOURCE.md",[
  "MediaPipe Tasks Vision 0.10.35 (Apache-2.0) https://github.com/google-ai-edge/mediapipe",
  "Google MediaPipe Interactive Segmenter, MagicTouch float32 v1",url,"SHA-256 "+digest,
  "https://ai.google.dev/edge/mediapipe/solutions/vision/interactive_segmenter"
].join("\n")+"\n");
await fs.copyFile("mediapipe-LICENSE",dir+"/LICENSE");
