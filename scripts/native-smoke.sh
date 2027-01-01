#!/usr/bin/env bash
set -euo pipefail
root="$(pwd)"
release="${VE_RELEASE_DIR:-$root/target/release}"
bin="$release/video-editor"
ff="$release/media/ffmpeg"
if ! command -v sha256sum >/dev/null; then sha256sum(){ shasum -a 256 "$@"; }; fi
mkdir -p native-smoke
cd native-smoke
"$ff" -v error -n -f lavfi -i testsrc2=size=160x90:rate=30 -f lavfi -i sine=frequency=440:sample_rate=48000 -t 1 -c:v libx264 -c:a aac input.mp4
sha256sum input.mp4 > input.sha256
# Native probe and decode use the library directly.
"$bin" media-info input.mp4 > info.json
"$bin" decode-frame input.mp4 frame.ppm --frame 15 > decoded.json
"$bin" new project.json --width 160 --height 90 --fps 30 --seconds 1
"$bin" import project.json input input.mp4
python3 - <<'PY'
import json
i=json.load(open('info.json')); d=json.load(open('decoded.json'))
assert i['video'] and i['audio'] and i['width']==160 and i['height']==90
assert d['width']==160 and d['height']==90 and abs(d['pts_us']-500000)<1000
assert open('frame.ppm','rb').read().startswith(b'P6\n160 90\n255\n')
PY
sha256sum -c input.sha256
if "$bin" decode-frame input.mp4 input.mp4; then exit 1; fi
sha256sum -c input.sha256

"$bin" add-clip project.json clip input --duration 240000
"$bin" acceleration-info --acceleration cpu > backend.json
"$bin" preview project.json preview.png --frame 15 --acceleration cpu
"$bin" preview project.json auto.png --frame 15
cmp preview.png auto.png
"$bin" render project.json output.mp4 --acceleration cpu
test -s output.mp4
# Matched full/limited range YUV fixtures, metadata and real decoding.
python3 - <<'PY'
open('limited.yuv','wb').write(bytes([16]*2048+[235]*2048+[128]*2048))
open('full.yuv','wb').write(bytes([0]*2048+[255]*2048+[128]*2048))
PY
for range in limited full; do
  tag=tv; if [ "$range" = full ]; then tag=pc; fi
  # Declare the source matrix too. Otherwise FFmpeg 9.1 converts the
  # untagged input when writing BT.709 and changes the lossless fixture.
  "$ff" -v error -n -f rawvideo -pixel_format yuv420p -video_size 64x64 -framerate 1 -color_range "$tag" -colorspace bt709 -i "$range.yuv" -c:v ffv1 -level 3 -slices 4 -slicecrc 1 -color_range "$tag" -colorspace bt709 "$range.mkv"
  "$ff" -v error -n -i "$range.mkv" -frames:v 1 -pix_fmt yuv420p -f rawvideo "$range-decoded.yuv"
  cmp "$range.yuv" "$range-decoded.yuv"
  "$bin" decode-frame "$range.mkv" "$range.ppm" --acceleration cpu
done
python3 - <<'PY'
for name in ('limited','full'):
    pixels=open(name+'.ppm','rb').read().split(b'\n',3)[3]
    assert len(pixels)==64*64*3
    assert max(pixels[:6144])<=3 and min(pixels[6144:])>=252,(name,max(pixels[:6144]),min(pixels[6144:]))
PY
"$bin" render-range project.json range-limited.mp4 --acceleration cpu
"$bin" render-range project.json range-full.mp4 --full --acceleration cpu
"$bin" media-report range-limited.mp4 > range-limited.json
"$bin" media-report range-full.mp4 > range-full.json
python3 - <<'PY'
import json
for name,tag in [('limited','tv'),('full','pc')]:
    v=next(s for s in json.load(open('range-'+name+'.json'))['streams'] if s['codec_type']=='video')
    assert v['color_range']==tag and v['color_space']=='bt709',v
PY
# Generate exact transparent fixture, no external image library needed.
python3 - <<'PY'
import struct,zlib
def chunk(k,v):
    return struct.pack('>I',len(v))+k+v+struct.pack('>I',zlib.crc32(k+v)&0xffffffff)
w,h=16,16
row=b'\x00'+bytes([255,0,0,128])*8+bytes([0,0,0,0])*8
open('alpha.png','wb').write(b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',w,h,8,6,0,0,0))+chunk(b'IDAT',zlib.compress(row*h))+chunk(b'IEND',b''))
PY
"$bin" new alpha-project.json --width 16 --height 16 --fps 30 --seconds 1
"$bin" import alpha-project.json alpha alpha.png
"$bin" add-clip alpha-project.json alpha-clip alpha --duration 240000
printf '%s' '[{"op":"set_transparent","transparent":true}]' > smoke-edits.json
"$bin" apply alpha-project.json smoke-edits.json
"$bin" preview alpha-project.json alpha-preview.png --acceleration cpu
"$bin" render-alpha alpha-project.json alpha.mov --acceleration cpu
"$bin" media-report alpha.mov > alpha-container.json
python3 -c 'import json; assert json.load(open("alpha-container.json"))["container_layout"]["metadata_before_media"] is True'
"$bin" render-alpha alpha-project.json alpha.gif --gif --acceleration cpu
"$bin" render-webp alpha-project.json alpha.webp --acceleration cpu
"$bin" new roundtrip-webp.json --width 16 --height 16 --fps 30 --seconds 1
"$bin" import roundtrip-webp.json webp alpha.webp
"$bin" add-clip roundtrip-webp.json webp-clip webp --duration 240000
printf '%s' '[{"op":"set_transparent","transparent":true}]' > smoke-edits.json
"$bin" apply roundtrip-webp.json smoke-edits.json
"$bin" preview roundtrip-webp.json webp-roundtrip.png --acceleration cpu
cmp alpha-preview.png webp-roundtrip.png
if "$bin" render alpha-project.json forbidden.mp4 --acceleration cpu; then exit 1; fi
"$ff" -v error -n -i alpha-preview.png -frames:v 1 -f rawvideo -pix_fmt rgba alpha-preview.rgba
"$ff" -v error -n -i alpha.mov -frames:v 1 -f rawvideo -pix_fmt rgba alpha-mov.rgba
"$ff" -v error -n -i alpha.gif -frames:v 1 -f rawvideo -pix_fmt rgba alpha-gif.rgba
python3 - <<'PY'
p=open('alpha-preview.rgba','rb').read()
assert p[:4]==bytes([255,0,0,128]) and p[8*4+3]==0
p=open('alpha-mov.rgba','rb').read()
assert abs(p[3]-128)<=2 and p[8*4+3]<=2
p=open('alpha-gif.rgba','rb').read()
assert p[8*4+3]==0 and p[3]==255
PY

# Test actual native imports and rendered animation frames from the same fixtures
# used by the browser (0.1 second red, 0.2 second blue, transparent pixels).
python3 - <<'PY'
import base64
fixtures={
 'timed.gif':'R0lGODlhBAAEAIEAAAAAAP8AAAAAAAAAACH/C05FVFNDQVBFMi4wAwEAAAAh+QQJCgAAACwAAAAABAAEAAAIDgADBAAAQCBBgwUHAggIACH5BAkUAAAALAAAAAAEAAQAgQAAAAAA/wAAAAAAAAgOAAMEAABAIEGDBQcCCAgAOw==',
 'timed.webp':'UklGRoQAAABXRUJQVlA4WAoAAAACAAAAAwAAAwAAQU5JTQYAAAAAAAAAAABBTk1GKAAAAAAAAAAAAAEAAAMAAGQAAAJWUDhMDwAAAC8BwAAABxD9j/4HIqL/AQBBTk1GKAAAAAAAAAAAAAEAAAMAAMgAAABWUDhMDwAAAC8BwAAABxDR//4HIqL/AQA=',
 'still.jxl':'/woYELASCBAQAHgASxiLFcIR4m2ouAvIAED83TahHklWbh6fBYcqHQ0A'
}
for path,data in fixtures.items():open(path,'wb').write(base64.b64decode(data))
PY
for ext in gif webp; do
  "$bin" new "timed-$ext.json" --width 4 --height 4 --fps 30 --seconds 1
  "$bin" import "timed-$ext.json" timed "timed.$ext"
  "$bin" add-clip "timed-$ext.json" timed-clip timed --duration 72000
  printf '%s' '[{"op":"set_transparent","transparent":true}]' > smoke-edits.json
  "$bin" apply "timed-$ext.json" smoke-edits.json
  for frame in 0 3 8; do
    "$bin" preview "timed-$ext.json" "timed-$ext-$frame.png" --frame "$frame" --acceleration cpu
    "$ff" -v error -n -i "timed-$ext-$frame.png" -frames:v 1 -f rawvideo -pix_fmt rgba "timed-$ext-$frame.rgba"
  done
done
"$bin" new still-project.json --width 4 --height 4 --fps 30 --seconds 1
"$bin" import still-project.json still still.jxl
"$bin" add-clip still-project.json still-clip still --duration 240000
printf '%s' '[{"op":"set_transparent","transparent":true}]' > smoke-edits.json
"$bin" apply still-project.json smoke-edits.json
"$bin" preview still-project.json still-preview.png --acceleration cpu
"$ff" -v error -n -i still-preview.png -frames:v 1 -f rawvideo -pix_fmt rgba still-preview.rgba
python3 - <<'PY'
import json
for ext in ('gif','webp'):
    a=json.load(open('timed-'+ext+'.json'))['assets']['timed']
    assert a['kind']=='video' and not a['has_audio'] and a['duration']==72000,a
    for i in (0,3,8):
        p=open(f'timed-{ext}-{i}.rgba','rb').read()
        assert p[:4]==(bytes([255,0,0,255]) if i==0 else bytes([0,0,255,255])) and p[11]==0,(ext,i,list(p))
a=json.load(open('still-project.json'))['assets']['still']
assert a['kind']=='image' and a['duration']==1200000
p=open('still-preview.rgba','rb').read()
assert p[:8]==bytes([255,0,0,128,0,0,255,255]) and p[11]==0
PY

sha256sum -c input.sha256

"$ff" -v error -n -f lavfi -i testsrc2=size=160x90:rate=30 -t 6 -c:v libx264 -g 30 -bf 2 seek.mp4
cd "$root"
VE_SEEK_TEST_MEDIA="$root/native-smoke/seek.mp4" cargo test --features native-media --test native_seek -- --nocapture

cd "$root/native-smoke"
"$bin" render-frames project.json frames --start 15 --end 18 --acceleration cpu
cmp preview.png frames/frame-0000000015.png
python3 - <<'PY'
import json,pathlib
m=json.load(open('frames/manifest.json'))
assert m['start_frame']==15 and m['end_frame_exclusive']==18
assert len(list(pathlib.Path('frames').glob('*.png')))==3
PY
if "$bin" render-frames project.json frames --start 15 --end 18; then exit 1; fi

# Agent-facing inspection and preflight use the actual project and renderer.
sha256sum project.json input.mp4 > agent-before.sha256
"$bin" project-report project.json > agent-project.json
"$bin" timeline-report project.json --tick 120000 > agent-timeline.json
"$bin" audit-frames project.json --start 0 --end 30 --step 15 --acceleration cpu > agent-frames.json
"$bin" audit-audio project.json --start 0 --end 240000 --window-ms 250 > agent-audio.json
"$bin" media-report output.mp4 --decode --loudness > agent-final-media.json
"$bin" review-sheet project.json agent-sheet.png --start 0 --end 30 --step 10 --columns 2 --tile-width 160 --acceleration cpu > agent-sheet.json
python3 - <<'PY'
import hashlib,json,struct
m=json.load(open('agent-final-media.json'))
assert m['has_audio'] and m['has_video'] and m['decode']['all_audio_video_streams_decoded']
assert m['file_sha256']==hashlib.sha256(open('output.mp4','rb').read()).hexdigest()
assert m['container_layout']['metadata_before_media'] is True,m['container_layout']
v=next(s for s in m['streams'] if s['codec_type']=='video')
assert v['codec_name']=='h264' and v['width']==160 and v['height']==90
a=next(s for s in m['streams'] if s['codec_type']=='audio')
assert a['codec_name']=='aac'
assert -70 < m['loudness']['integrated_lufs'] < 0
assert -70 < m['loudness']['true_peak_dbtp'] < 0
sheet=json.load(open('agent-sheet.json'))
assert [c['frame'] for c in sheet['cells']]==[0,10,20]
assert sheet['width']==320 and sheet['height']==180
assert struct.unpack('>II',open('agent-sheet.png','rb').read()[16:24])==(320,180)
PY
if "$bin" review-sheet project.json agent-sheet.png --start 0 --end 30; then exit 1; fi

printf '%s' '[{"op":"set_gain","id":"clip","gain":64.0}]' > agent-edits.json
"$bin" check-edits project.json agent-edits.json > agent-preflight.json
sha256sum -c agent-before.sha256
python3 - <<'PY'
import json, hashlib
p=json.load(open('agent-project.json'))
assert p['frame_count']==30 and p['audio_frames']==48000 and not p['missing_asset_ids']
assert p['revision']==hashlib.sha256(open('project.json','rb').read()).hexdigest()
t=json.load(open('agent-timeline.json'))
assert t['visual_layers'][0]['clip']=='clip' and t['audio_clips'][0]['id']=='clip'
f=json.load(open('agent-frames.json'))['frames']
assert [x['frame'] for x in f]==[0,15] and all(x['pixels']['width']==160 for x in f)
assert all(len(x['pixels']['rgba_sha256'])==64 for x in f)
a=json.load(open('agent-audio.json'))
assert len(a['windows'])==4 and a['metrics']['sample_frames']==48000
assert a['metrics']['channels'][0]['pre_clamp_peak']>0.01
assert a['metrics']['channels'][0]['overload_samples']==0
assert json.load(open('agent-preflight.json'))['revision']==p['revision']
PY
cp project.json agent-overload.json
revision=$(python3 -c 'import json; print(json.load(open("agent-preflight.json"))["revision"])')
"$bin" apply agent-overload.json agent-edits.json --expect-revision "$revision"
"$bin" audit-audio agent-overload.json --window-ms 250 > agent-overload-report.json
python3 - <<'PY'
import json
a=json.load(open('agent-overload-report.json'))['metrics']['channels'][0]
assert a['pre_clamp_peak']>1 and a['overload_samples']>0, a
PY
if "$bin" apply agent-overload.json agent-edits.json --expect-revision "$revision"; then exit 1; fi
sha256sum -c agent-before.sha256

# Master DSP must operate on the real mixed signal, before output saturation.
cp project.json master-project.json
printf '%s' '[{"op":"set_gain","id":"clip","gain":32},{"op":"set_master_audio","settings":{"eq":[{"hz":440,"q":1,"gain_db":6}],"compressor":{"enabled":true,"threshold_db":-18,"ratio":3,"attack_ms":1,"release_ms":80,"makeup_db":6},"limiter":{"enabled":true,"ceiling_db":-12,"release_ms":60}}}]' > smoke-edits.json
"$bin" apply master-project.json smoke-edits.json
"$bin" mix-audio master-project.json master.wav
"$bin" audit-audio master-project.json --window-ms 250 > master-audit.json
"$bin" audit-audio master-project.json --start 60000 --end 120000 --window-ms 250 > master-range.json
python3 - <<'PY'
import math,struct,json
p=open('master.wav','rb').read()
assert struct.unpack_from('<H',p,20)[0]==3
samples=struct.unpack('<'+'f'*((len(p)-44)//4),p[44:])
peak=max(map(abs,samples))
assert 0.15<peak<=10**(-12/20)+1e-7,peak
a=json.load(open('master-audit.json'));b=json.load(open('master-range.json'))
assert a['windows'][1]['metrics']==b['windows'][0]['metrics'],(a['windows'][1],b['windows'][0])
PY
sha256sum -c agent-before.sha256
# Read-only loudness planning must use actual Float32 project PCM and verify
# its proposed gain, not mutate the timeline or normalize the source.
"$bin" loudness-plan project.json --target-lufs -16 --ceiling-dbtp -1.5 > loudness-plan.json
python3 - <<'PY'
import json,hashlib
p=json.load(open('loudness-plan.json'))
assert p['revision']==hashlib.sha256(open('project.json','rb').read()).hexdigest()
assert p['measured_peak_within_ceiling'],p
assert abs(p['measured_proposal']['integrated_lufs']+16)<=0.5,p
assert p['edits'][0]['op']=='set_master_audio'
json.dump(p['edits'],open('loudness-edits.json','w'))
PY
cp project.json loudness-project.json
"$bin" apply loudness-project.json loudness-edits.json
"$bin" mix-audio loudness-project.json loudness.wav
"$bin" media-report loudness.wav --loudness > loudness-applied.json
python3 - <<'PY'
import json
a=json.load(open('loudness-applied.json'))['loudness']
b=json.load(open('loudness-plan.json'))['measured_proposal']
assert a==b,(a,b)
PY
sha256sum -c agent-before.sha256
# Marked export must leave the original timeline and source unchanged.
cp project.json marked-project.json
printf '%s' '[{"op":"set_timeline_range","range":{"start":60000,"end":180000}}]' > smoke-edits.json
"$bin" apply marked-project.json smoke-edits.json
sha256sum marked-project.json > marked-before.sha256
"$bin" render marked-project.json marked.mp4 --marked --acceleration cpu
"$bin" mix-audio marked-project.json marked.wav --marked
"$bin" media-report marked.mp4 --decode > marked-report.json
sha256sum -c marked-before.sha256
"$bin" mix-audio project.json mixed.wav
python3 - <<'PY'
import struct
a=open('marked.wav','rb').read()
b=open('mixed.wav','rb').read()
assert struct.unpack_from('<I',a,40)[0]==24000*8
assert a[44:]==b[44+12000*8:44+36000*8]
PY
"$ff" -v error -n -i marked.mp4 -map 0:v:0 -pix_fmt rgba -f rawvideo marked.rgba
python3 - <<'PY'
assert len(open('marked.rgba','rb').read())==15*160*90*4
PY

python3 - <<'PY'
import struct
b=open("mixed.wav","rb").read()
assert b[:4]==b"RIFF" and b[8:12]==b"WAVE"
assert struct.unpack_from("<H",b,20)[0]==3
assert struct.unpack_from("<I",b,24)[0]==48000
assert len(b)==44+48000*2*4
s=struct.unpack_from("<"+"f"*((len(b)-44)//4),b,44)
assert max(abs(x) for x in s)>0.01
PY
sha256sum -c input.sha256

# Real imported video + audio, grouped word-timed captions, preview and MP4 output.
cp project.json caption-project.json
cat > transcript.json <<'JSON'
[{"text":"ONE","start":0,"end":60000},{"text":"TWO","start":60000,"end":120000},{"text":"THREE","start":120000,"end":180000},{"text":"FOUR","start":180000,"end":240000}]
JSON
"$bin" caption-import caption-project.json transcript.json --words-per-caption 2 --font-id 7b2a2ee8f09aa0b57ad689dac5a64efc4a04fc367684fce1600986d138619ef6
python3 - <<'PY'
import json
p=json.load(open('caption-project.json'))
assert [len(c['words']) for c in p['captions']]==[2,2]
assert [w for c in p['captions'] for w in c['words']]==json.load(open('transcript.json'))
assert all(c['style']['word_pop']>0 for c in p['captions'])
PY
"$bin" preview caption-project.json caption-preview.png --frame 15 --acceleration cpu
if cmp -s preview.png caption-preview.png; then echo "Caption did not alter output pixels"; exit 1; fi
"$bin" render caption-project.json caption-output.mp4 --acceleration cpu
"$bin" media-info caption-output.mp4 > caption-output-info.json
python3 - <<'PY'
import json
i=json.load(open('caption-output-info.json'))
assert i['video'] and i['audio'] and i['width']==160 and i['height']==90
PY
sha256sum -c input.sha256

# TTS Render v1 manifest uses sample indices in the original audio domain.
cp project.json tts-project.json
cat > word-timing.json <<'JSON'
{"schema_version":1,"alignment_method":"qwen3-forced-aligner-0.6b-q8","sample_rate":44100,"duration_samples":44100,"transcript_coverage_matches":true,"words":[{"text":"ONE","start_sample":0,"end_sample":11025},{"text":"TWO","start_sample":11025,"end_sample":22050},{"text":"THREE","start_sample":22050,"end_sample":33075},{"text":"FOUR","start_sample":33075,"end_sample":44100}]}
JSON
"$bin" caption-import tts-project.json word-timing.json --clip clip --words-per-caption 2 --font-id 7b2a2ee8f09aa0b57ad689dac5a64efc4a04fc367684fce1600986d138619ef6
python3 - <<'PY'
import json
a=json.load(open('tts-project.json'))['captions']
b=json.load(open('caption-project.json'))['captions']
assert a==b, 'TTS sample-clock and timeline-clock imports must produce identical captions'
PY
"$bin" preview tts-project.json tts-preview.png --frame 15 --acceleration cpu
cmp caption-preview.png tts-preview.png

# Moving the source clip also moves its projected captions; trimming is reversible.
printf '%s' '[{"op":"trim_clip","id":"clip","source_in":60000,"duration":120000}]' > smoke-edits.json
"$bin" apply tts-project.json smoke-edits.json
python3 - <<'PY'
import json
p=json.load(open('tts-project.json'))
assert len(p['caption_links'])==2
assert [w['text'] for c in p['captions'] for w in c['words']]==['TWO','THREE']
PY
printf '%s' '[{"op":"trim_clip","id":"clip","source_in":0,"duration":240000}]' > smoke-edits.json
"$bin" apply tts-project.json smoke-edits.json
"$bin" preview tts-project.json tts-restored.png --frame 15 --acceleration cpu
cmp tts-restored.png caption-preview.png

# Explicit silence analysis cannot change project JSON or source bytes.
python3 - <<'PY'
import wave,struct,math
with wave.open('pause.wav','wb') as f:
    f.setparams((2,2,48000,0,'NONE','not compressed'))
    f.writeframes(b''.join(struct.pack('<hh',v,v) for i in range(48000)
        for v in [0 if 12000<=i<36000 else round(8192*math.sin(2*math.pi*440*i/48000))]))
PY
"$bin" new pause-project.json --width 160 --height 90 --fps 30 --seconds 1
"$bin" import pause-project.json a pause.wav
"$bin" add-clip pause-project.json voice a --duration 240000
sha256sum pause-project.json pause.wav > pause-before.sha256
"$bin" silence-plan pause-project.json voice --minimum-ms 400 --padding-ms 100 --compact > pause-plan.json
sha256sum -c pause-before.sha256
python3 - <<'PY'
import json
p=json.load(open('pause-plan.json'))
assert p['ranges']==[{'start':84000,'end':156000}],p
assert p['removed_ticks']==72000
json.dump(p['edits'],open('pause-edits.json','w'))
PY
"$bin" apply pause-project.json pause-edits.json
python3 - <<'PY'
import json
p=json.load(open('pause-project.json'))
assert len(p['clips'])==2 and p['duration']==240000
assert p['clips'][0]['duration']==p['clips'][1]['start']==84000
assert p['clips'][1]['source_in']==156000
PY
if "$bin" apply pause-project.json pause-edits.json; then exit 1; fi
sha256sum -c <(grep 'pause.wav$' pause-before.sha256)
