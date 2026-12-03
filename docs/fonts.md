# Application font directory

No font installation or registration. Drop any supported individual TTF or OTF into `fonts/` (subdirectories are supported). Native builds recursively discover files in the executable's sibling `fonts/` directory each time the library is queried. Original files are read-only. The repository's `fonts/` directory is also automatically embedded at build time, in both native and WASM packages. Adding a repository font needs no source-code changes; rebuild the application to include it. Browser builds automatically enumerate bundled fonts at startup; browser security requires explicit file selection for additional local fonts. Selected local browser fonts can be retained in IndexedDB, separately from system fonts.

```sh
video-editor font-list
video-editor font-shape <font-id> "Hello world"
video-editor font-default <font-id>
```

The SHA-256 byte identity is the font ID. Duplicate files are deduplicated, invalid files skipped with diagnostics, and missing explicit IDs fail. Old .font files remain readable. A default preference is optional; without one the library chooses the lowest SHA-256 ID deterministically. Projects should specify font IDs to ensure identical rendering. Selecting a default does not install or copy any font. No system font lookup. Rustybuzz shaping and fontdue rasterization support timed highlighted captions; collections, variable axes and full bidi paragraph layout remain future work.

The supplied Futura Condensed Extra Bold is available immediately without any command or button. The pinned Noto Sans test fixture script places a raw TTF into the runtime folder. Copyright notices remain intact.

Both desktop and browser caption inspectors provide a font selector for every caption. Desktop discovery refreshes every two seconds while the editor is open. Agents can select a font by its ID using `{"op":"set_caption_font","id":"caption-1","font_id":"<sha256>"}`.

## Caption styling
Each caption has a `style` object (optional in older project JSON). Size is relative to canvas height; fill/highlight/outline/shadow are RGB values. Outline thickness and shadow displacement are relative to font size. `word_pop` (0–0.5) adds a smooth centered scale pulse to the active word during `pop_ticks` (default 48,000 ticks / 200 ms), capped to that word's duration. A stable padded bounding box avoids whole-caption movement. All native-media and browser frames use the shared Rust rasterizer at timeline time. Static styles also work in the reference renderer; animated captions require native-media or WASM. Current sampling is nearest-neighbor, outline radius capped at 12 pixels, font raster size capped at 512 pixels, and overly large caption blocks fail rather than clipping the canvas. Select styles in either inspector or use `set_caption_style` transactions. No font installation needed.

### Creator caption presets and group transitions

The `apply_caption_preset` transaction takes a `preset` identifier and optional caption `id`. Without an ID it applies to all captions, including source-linked groups outside the current trim. It retains existing font selections and each group's position.

| Preset | Style |
| --- | --- |
| `classic` | Legacy white text, yellow active word, no animation |
| `creator` | Spring pulse, short entry/exit fade and slide, centered multiline auto-fit |
| `impact` | Fast punch, large type and heavier outline |
| `highlight_pill` | Dark active text over an animated yellow rounded rectangle |

Every setting remains editable. `pop_mode` selects `sine`, `punch`, or `spring`; all use the existing word duration and pop amount. The spring is a bounded damped visual pulse, not a physics simulation. `auto_fit` enables progressive font size reduction down to 10 source pixels when the caption exceeds canvas bounds or `max_lines` (0 means unlimited; otherwise 1–8). `center_lines` centers each wrapped line. Auto-fit is calculated per group, so different groups can use different effective sizes. Original projects keep their previous layout by default.

The active word's `active_background` RGBA, `background_pad_em`, and `background_radius_em` define a rounded, antialiased background that follows its animated glyph bounds. `enter_ticks` and `exit_ticks` (0–240000) fade the full group at its boundaries; `transition_slide_em` adds vertical displacement, with positive values entering from below and exiting above. Both transition windows are limited to half the caption duration. The animated renderer is shared by the native-media and WASM paths; the legacy static FFmpeg renderer rejects animated captions. All effects are currently CPU rasterized before GPU/CPU compositing, and slide offsets are integer pixels.

Regression coverage includes deterministic frame seeking, actual glyph/background pixel colors, group opacity and adaptive line fitting. No runtime font installation is required.
