# Shared audio engine
48 kHz stereo f32 PCM and the 240,000 tick timeline. The shared mixer maps clip start/end to the first sample at or after each tick, source-in to the preceding sample; silence pads short sources, gain is linear (0 mute, 1 unity, max 64), summation is f64 and clipping occurs once at the output. Blocks are 4096 frames maximum. Order is project clip order. No changes to source media.
Native export now decodes audio through the bundled FFmpeg command into temporary per-asset PCM files; Rust mixes blocks into a temporary PCM stream before encoding AAC with FFmpeg. This avoids building complex audio filter graphs, but uses temporary disk space proportional to decoded source duration. It is not yet direct libav audio decoding or real-time audio playback. Source audio uses the first audio stream and currently normalizes decoded stream start to zero; discontinuous timestamps or multiple tracks require more work.
`video-editor mix-audio project.json mix.wav` exports 48 kHz stereo float WAV without overwrite. Gain edit: `{"op":"set_gain","id":"clip","gain":0.5}`. Browser WASM exposes the same sample planning and block mixer.

Browser audio uses OfflineAudioContext to decode/resample local files to 48 kHz stereo PCM. Browser preview and WAV export run the same Rust mixer in WASM. Playback uses AudioContext.currentTime as master clock, with visual frame skipping. Browser mix is limited to 128 MiB PCM and predecodes referenced audio; no realtime streaming yet. Browser video audio detection is best-effort at import, and unsupported codecs require native import. WebM export still silent; separate WAV is available. Native audio-device playback and direct libav audio decode remain pending.

Browser WebM export now encodes the same mixed 48 kHz PCM as Opus when audio is present. The muxer carries the encoder's OpusHead, codec delay, seek preroll and end discard padding, and interleaves audio with the video timestamps. Unsupported Opus encoding fails explicitly rather than silently discarding audio. Browser runtime and round-trip decode tests verify this path; native MP4 and WAV remain available.

WebCodecs requests raw Opus packet output (`opus.format = "opus"`), which Chromium supports, rather than Ogg format. The OpusHead must be supplied by the encoder, and discontinuous packet timestamps fail explicitly. The export smoke fixture uses a 440 Hz tone rather than a DC signal because perceptual codecs may remove DC.

Opus packet timing is validated relative to the first packet. A zero timestamp or a negative timestamp matching codec pre-skip is accepted; WebM stores normalized packet timecodes and the codec delay independently. Discontinuities and unexplained offsets report actual/expected timestamps rather than silently shifting audio.

Clip fade-in/out are durations in timeline ticks, applied sample-by-sample to the existing linear clip gain in native and WASM mixers. Overlapping fades multiply; trimming a clip shorter clamps each fade to its new duration. For example `{"op":"set_audio_fades","id":"music","fade_in":24000,"fade_out":120000}` makes a 100 ms entrance and 500 ms exit. The legacy FFmpeg reference path rejects fades instead of approximating them.

## Automation
Clips expose `volume` (0..4 multiplier) and `pan` (-1..1 stereo balance) as the same Curve properties used by transform and mask animations. Native and WASM evaluate them at each 48 kHz sample, independently of preview frame rate, seeking, or block partitioning. They multiply the original gain and fades; center pan preserves both channels, full left/right attenuates the opposite channel. Five reusable audio recipes are included. This is stereo balance, not a spatial audio panner. Browser mixing limits aggregate decoded source and per-block allocation; canceled preparation cannot replace a newer cached mix. Legacy reference rendering rejects non-neutral automation.

## Native desktop preview
The desktop native-media build prepares the same 48 kHz mixed PCM on a cancelable worker, then opens the default CPAL device (WASAPI on Windows, CoreAudio on macOS, ALSA on Linux). The audio callback performs rational linear resampling to the actual device rate and channel mapping, without allocating or decoding. Device callback timestamps estimate audible sample position and drive the video timeline, with monotonic latency compensation. Pause, seek, edit, undo and export stop the stream; unchanged projects reuse the prepared mix. Preview caches are capped at 256 MiB (about 11.6 minutes of stereo audio); longer projects can use silent preview or native export. Device initialization failure is explicit; an Audio checkbox enables silent preview. Output hardware and real latency must be validated on physical machines; CI tests the resampler and builds, not audible playback.

Splitting preserves original fade-envelope time through a `fade_window` and shifts volume/pan curves without baking. Sample lookup uses source_in plus the absolute timeline sample phase, so non-5-tick-aligned cuts (e.g. NTSC video frames) preserve PCM exactly. Editing fade durations or explicitly trimming resets the inherited envelope to the new clip length. This corrects the previous sample rounding for nonaligned clip starts.


## Narration-driven ducking

Project-level `ducking` stores up to 32 rules (one rule per target track). Native media and WASM share the same sample-clock mixer for playback and export. Rules are nondestructive and do not modify source PCM.

```json
[{"op":"set_ducking","rules":[{"source_track":1,"target_track":0,"source":"words","reduction_db":12,"attack_ticks":19200,"hold_ticks":48000,"release_ticks":72000}]}]
```

At 240,000 project ticks per second, this example reduces music on track 0 by up to 12 dB while linked narration on track 1 speaks, starting its attack 80 ms before a word, holding 200 ms after speech, then releasing over 300 ms. Closely spaced intervals merge; smoothstep interpolation is applied in dB, and the resulting gain multiplies clip gain, volume and fades before mixing. Use `source:"clips"` to duck throughout audible source clip ranges without a transcript. Empty rule arrays disable ducking. Each rule also has an `enabled` switch (default true for explicitly added rules); bypass it without losing its settings. Projects with no rules remain unaffected. Both project inspectors expose the controls.

Word mode follows projected linked caption timings, including clip movement and trimming; unlinked captions do not trigger ducking. Muted/unsoloed source tracks and zero-gain source clips do not trigger the envelope. This is scheduled automation, not signal-level detection: a silent portion inside a timed interval or a zero-volume automation curve does not cancel the trigger. The legacy FFmpeg export backend rejects ducking rather than silently omitting it. Timing is partition-independent; browser and native mixer tests cover exact sample behavior and recovery.


## Optional silence analysis and cuts

Silence analysis is never triggered by import, playback, or export. In the browser select an audio-bearing clip, open **Optional silence removal**, choose the threshold, minimum quiet duration and retained padding, then click **Analyze silence**. Review the proposed timeline intervals and use **Apply reviewed silence cuts** only if desired. Changing settings invalidates the preview.

Native CLI:
```sh
video-editor silence-plan project.json narration --threshold-db -42 --minimum-ms 450 --padding-ms 100
video-editor silence-plan project.json narration --threshold-db -42 --minimum-ms 450 --padding-ms 100 --edits-only > approved-edits.json
# Only after reviewing the proposed edits:
video-editor apply project.json approved-edits.json
```

The analyzer reads the selected source's stereo PCM at 48 kHz, before gain, fades, music or ducking. Both channels must remain below the threshold in 10 ms windows. This is conservative peak-based detection, not voice activity recognition. Linked spoken-word intervals are protected by default; use `--allow-word-cuts` only when intentionally disabling that safeguard. Unknown/nonfinite samples are never treated as silence. A truncated decoded source fails analysis instead of guessing.

Cuts use ordinary split/remove transactions and leave source media unchanged. By default they leave timeline gaps. Optional `--compact` closes gaps only within the selected clip, without moving other tracks, adjusting independent captions, or shortening the project. Linked captions follow their clip segments. Review synchronization with other footage before using compact mode. No crossfades are inserted automatically. A cut that would remove the whole clip is rejected; deletion is a separate explicit operation.

The proposed transaction checks the analyzed clip's asset ID, start, source window and track before applying. Browser plans additionally invalidate on project edits or source relinking. CLI users should regenerate after source replacement or caption timing changes, since the transaction does not hash the source audio or transcript. Tests cover deterministic analysis, word protection, native source decoding, browser review, stale clip-window rejection and preservation of source bytes.
