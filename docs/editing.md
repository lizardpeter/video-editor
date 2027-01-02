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

Set program In and Out, then use **Cache range**. Once the status reads **Range cached**, press **Shift + Space**. Cached frames can also be scrubbed or stepped. The cache uses an estimated 256 MiB budget and at most 180 full-resolution frames. That permits 16 frames at 1920 × 1080 and four at UHD. Actual memory use varies with the graphics backend. Longer selections can play without pre-rendering. Visual edits, undo, refresh and backend changes invalidate the cache. The Color scopes view uses fresh pixel data. Export always renders directly from the project.
