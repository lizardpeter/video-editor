# Editing with the shared workspace

## Choose part of a take

Click a file in **Media**. Press **Space** to listen or watch, drag the source bar or step with the arrow keys. Set **In** and **Out** with **I** and **O**. Out includes the current frame. **Shift + Space** reviews the selection. The speaker toggles audio. Press **Escape** to close the source without editing.

The target starts on the selected clip’s track, or the lowest track if there is no selection. Cycle targets with **T** or click **Target**. The program playhead is the destination. Its own export marks remain independent.

| Source command | Result |
| --- | --- |
| Insert · V or F9 | Split at the playhead when needed and shift later material on the target track |
| Overwrite · W or F10 | Replace the covered time on the target track and preserve both outside portions |
| New track · Enter | Place the selection above the existing tracks |
| + on a media row | Place the full file on a new track |

Use V and W if the operating system or browser reserves function keys. Generated assets insert directly. Track edits preserve other tracks, markers and existing gaps outside the affected interval. The project grows if needed. A locked target or overlapping stack is rejected. The source stays open on error. Each placement takes one undo step.

## Make a J-cut or L-cut

For video with sound, click **Video + audio** in the source viewer to cycle through **Video only**, **Audio only** and both streams. This controls Insert, Overwrite and New track. Audition still plays the original take. Place the picture on one track and the dialogue on another. Each keeps its own source marks after placement.

For an existing shot, select it, open **Edit → Clip**, and click **Detach audio to new track**. The editor selects the new sound clip. Both parts refer to the same original file. The audio clip keeps the gain, pan, fades, effects, volume automation and linked captions. The picture retains masks, transforms, color and motion. Drag the cut edge of just one part. Start the incoming dialogue before its picture for a J-cut or let the outgoing dialogue continue beyond its picture for an L-cut. The **A** and **V** labels identify the separated clips. Undo restores the previous edit.

The CLI accepts the same operation through `apply`. Use a separate unlocked track with room for the full audio interval. For example, save this batch as `detach.json` and run `video-editor apply project.json detach.json`.

```json
[{"op":"detach_audio","id":"shot","new_id":"dialogue","track":3}]
```

Clips without a `streams` field use all available streams. Older editor versions that ignore this field can play both parts twice, so open split edits with a build that supports stream selection.

## Edit the timeline

Select a clip to edit it. Drag the center to move or an edge to trim inward. Hold **Shift** while dragging to bypass snapping. Snapping checks both edges of a moving clip against the playhead, cuts, markers and export range. Tracks use their saved names. The four track controls toggle video visibility, audio mute, audio solo and edit lock.

| Shortcut | Action |
| --- | --- |
| Space, K, L | Toggle playback, stop, start |
| Left, Right | Step one frame |
| Home, End | First or last frame |
| Up, Down | Previous or next cut across tracks |
| Shift + Up, Shift + Down | Previous or next marker |
| M | Add or remove a manual marker at the playhead |
| I, O | Mark in or out in the active viewer |
| Alt + X | Clear the active range |
| B | Split the selected clip |
| [ or ] | Trim the start or end to the playhead |
| Delete | Remove the selected clip and leave a gap |
| Shift + Delete | Ripple delete on the selected track |
| T | Cycle Slip, Roll and Slide in the timeline |
| Comma, period | Adjust the chosen trim mode by −1 or +1 frame |
| Shift + comma, Shift + period | Adjust by −10 or +10 frames |
| Q | Cycle Program resolution through Full, Half and Quarter |
| Shift + R | Cache a marked program range or cancel caching |
| Shift + Space | Review the marked range in the active viewer |
| N | Toggle snapping |
| +, −, 0 | Zoom in, zoom out, fit the timeline |
| Shift + wheel | Pan horizontally while zoomed |
| Ctrl or Cmd + wheel | Zoom around the playhead |
| G | Cycle thirds, safe areas and no guides |
| F, Escape | Toggle viewer focus, return to editing |

Ripple delete shifts later clips on the selected track by the removed duration. It preserves existing gaps, other tracks, project duration and timeline markers. Linked captions follow their clip. Locked tracks and overlapping edits are rejected. Undo restores the entire operation.

## Read the timeline and inspector

Waveforms show source peaks before gain, fades and mixer processing. Each source uses a consistent display scale with up to 16× visual gain for quiet audio. The display uses a maximum of 16,384 peak pairs per file. It is useful for aligning cuts and does not measure loudness. The source bar and timeline share the same peak data. A missing decoder or unlinked file can leave the waveform blank.

Drag a numeric property to change it, then undo once to reverse the drag. The diamond toggles a keyframe. The curved arrow restores the base property value to its default. For animated values it sets the current key while retaining other keys and motion layers. The viewer's 5% and 10% guides are overlays and do not render into the exported movie.

## Change a cut without moving music

Select a clip, then cycle the trim mode using **T** or the mode button. Use **−1** and **+1** to move one frame at a time.

- **Slip** changes the media visible or audible inside a clip. Both cut points stay in place.
- **Roll** moves the selected clip’s outgoing cut. Its neighbor supplies or receives the same duration.
- **Slide** moves the selected shot intact and adjusts the two neighboring shots to fill the space.

Roll and Slide need touching clips. Extensions need sufficient media beyond the cut. A speed ramp, an existing transition or a fade envelope can also limit an extension. The editor rejects the entire change if any affected clip would be invalid.

## Review a short section

Use **Q** or click **Full** in the Program header to cycle preview resolution. Half and Quarter reduce each dimension, rounded to even pixels. The viewer keeps its size. This setting lasts for the open project and leaves the edit history, frame rate, audio and export dimensions unchanged. Color scopes use the full canvas and the source viewer keeps the original media.

Set In and Out, then use **Cache range**. Once **Range cached** appears, press **Shift + Space**. You can also scrub or step through these frames. Longer selections play without pre-rendering. The cache estimates 256 MiB of storage and caps the number of retained frames at 180.

| Project | Full | Half | Quarter |
| --- | ---: | ---: | ---: |
| 1920 × 1080 | 16 frames | 64 frames | 180 frames |
| 3840 × 2160 | 4 frames | 16 frames | 64 frames |

Actual memory use varies by graphics backend. A change in resolution, a picture edit, undo, refresh or a backend change clears the cache. Reduced previews approximate fine detail, masks, effects and caption layout. Check **Full** before approving the picture. The editor still decodes original media. Export always renders from the original project.

### Measure playback on desktop

Set `VIDEO_EDITOR_TIMINGS=1` in the launching environment and capture standard error. During playback the editor reports roughly once per second. Compare a cold pass with a cached pass over the same marked range.

- `ui_hz` counts workspace updates. `preview_fps` counts frames received by the workspace.
- `build_ui_ms` averages workspace construction time per update. Layout, painting and presentation happen separately.
- `render_ms` averages elapsed work per completed native preview job, including session setup when needed. `jobs` and `hits` count completed jobs and cached frames.

The counters measure application throughput. A monitor may display fewer frames. An empty job interval reports zero render time.
