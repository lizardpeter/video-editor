# Subject switch

In **Media pool → Media → Templates**, choose a masked video clip and the video that should take its place. Set the white headline, yellow accent and transition length. Use **Insert subject switch** to add the sequence. One undo removes the entire insertion.

- Trim and position the two clips first. Match poses with the existing position, scale and rotation controls. The template copies these transforms. Pose matching is manual.
- Cover the entire outgoing trim with a foreground mask. An inverted mask or a gap stops insertion. Inspect the matte edges in motion before export.
- Leave at least four frames before the transition and four frames of overlap. Both shots must cover the overlap. The default overlap is 64 frames at 60 fps or 128 frames at 120 fps.
- By default the sequence starts after the last visual clip. Pick a project marker to put the strongest background ripple exactly on that beat instead. This can overlay existing picture. The new video layers are silent. Place your sound on a separate track.
- The incoming shot sits underneath the outgoing plate, two editable title generators and the isolated foreground. The background fades first. Only the foreground lingers through the second half of the transition. All five layers remain ordinary clips.
- Inspect the project in/out range before exporting. The template preserves an existing selection.

## Batch use

Copy [the recipe](../examples/subject-switch.json) and change the two timeline clip IDs and text values. Use 240,000 ticks per second for `overlap_ticks`. An optional `peak_tick` is an absolute timeline position. Omit it to append. The first command checks the whole transaction in memory and reports start, peak and end ticks. The second saves it.

```sh
video-editor template project.json recipe.json
video-editor template project.json recipe.json --apply
```

Each application allocates fresh clip and title IDs. Reusing a recipe preserves previous instances. This is an editor-native recipe format. It does not import CapCut projects.
