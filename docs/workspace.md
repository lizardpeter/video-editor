# Editing workspace
The browser workspace uses a three-panel upper editor (media pool, program/source viewer, inspector) and a full-width timeline below. Media, generators and fonts are tabbed; clip, project, agent and export settings are separate inspector tabs. The native workspace mirrors the panel hierarchy with a full-width timeline, resizable sidebars, ruler, zoom, timecode, direct property controls and video scopes.
## Edit
Import local media or use procedural assets. Search and preview sources; drag media to the timeline or insert the chosen source range at the playhead. The independent source monitor uses a separate media element and never seeks the program decoder. Image/video thumbnails come from the local decoded source (generator swatches are illustrative). Browser waveform strips use actual bounded source PCM peak envelopes, respecting the clip source window; native timeline waveform drawing is not yet implemented.
Drag the center of a clip to move; either edge trims within the current interval. Shift disables snapping. Use the ruler to seek, transport buttons to step, timeline zoom to expand, Fit to restore. Source monitor in/out is a nondestructive source range. Project edits are atomic and undoable.
## Track settings
Each track has optional name, visual visibility, audio mute, audio solo and lock. Visibility affects video only. Solo excludes other tracks from the audio mixer; mute takes precedence over solo. Lock rejects edits to clips on that track (including insertion and moving into the track) unless explicitly unlocked. Asset relink/generator edits remain source-level operations. These settings are serialized and respected by preview, audio mix and export. Native toggles apply to selected clip's track; browser shows controls in headers.
## Color and Deliver
Color workspace shows luma waveform, RGB histogram, RGB parade and vectorscope from the actual composed SDR pixels. Native Scopes tab uses the same Rust algorithms. Scopes use a bounded 320×180 sampling grid and are diagnostic display-referred estimates, not calibrated HDR instruments. Deliver summarizes current output and invokes existing WebM/WAV exports.
The web smoke tests exercise the actual controls and capture desktop Edit, Color and narrow-screen screenshots. The UI is inspired by professional NLE workflows, not a reproduction of proprietary assets or branding.

## Keyframe value graph
The browser graph samples the actual selected clip property in Rust over its entire clip duration. Drag visible key diamonds to change time and value with one atomic move_keyframe operation; numeric inputs are also available. Easing stays attached to the key, duplicate key times are rejected, and out-of-clip inherited keys remain unchanged. Native presents the same value graph and numeric key editing. The separate easing graph controls interpolation shape.

The scope preview transfers only a center-sampled 320×180 (or smaller) pixel grid into WASM, preserving the Rust scope sampling positions without copying the full program canvas. The property graph caches sampled curve values until the curve changes. Ordinary constant properties do not require WASM sampling per displayed frame. Browser project JSON snapshots are cached by engine instance and transaction generation; the testing accessor returns a fresh snapshot.

## Interactive performance and controls

Click a media row to insert the source at the playhead. Right-click for relinking. The pool requests visible thumbnails one at a time and retains up to 96 small textures. The desktop probes imported files and refreshes the font list in background workers. Drag the timeline ruler to scrub. Hold Shift while moving clips to bypass snapping.

During playback the timeline shows workspace updates per second and preview images accepted per second over a one-second sample. These counters measure application activity. Monitor presentation, GPU queueing and display latency require a platform trace. When paused the readout is the last accepted preview's request-to-receipt time, including worker setup on a cold start. Use a sustained playback sample when comparing machines. Project cadence controls media timing independently.

The native renderer keeps its compositor across revisions with the same acceleration setting. It rebuilds project-specific source and raster caches. GPU preview still reads back pixels before uploading the UI texture. The next performance measurement should isolate decode, compositing, readback and presentation costs on the same footage.
