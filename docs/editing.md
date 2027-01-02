# Editing with the shared workspace

## Choose part of a take

Click a file in **Media** to open the source viewer. Drag the source bar or use the arrow keys to find a frame. Set **In** and **Out**, then press **Enter** or **Add selection**. The editor places the selection on a new track at the program playhead. The program range stays unchanged. Press **Escape** to close the source without editing. Click **+** on the file row to insert the whole file. Generated assets insert directly.

Source marks use the project frame rate. Out includes the current frame and stops at the source end. The viewer supports frame stepping and scrubbing. Use the program viewer for timed playback with sound.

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
