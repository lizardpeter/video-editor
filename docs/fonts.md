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


### Gaming captions and text effects

`gaming_red` is an explicit caption preset inspired by red, heavy condensed gaming subtitles: pure red fill and highlight, black circular stroke (0.12 em), 11.5% canvas-height requested type, single-line auto-fit, no default animation. Set position separately to place it over the center of vertical footage. As with other presets, the current font and position are retained. Use the bundled Futura Condensed Extra Bold or any compatible OTF/TTF in the editor font library.

Caption `outline_em` now supports up to 0.30 em (maximum 96 source pixels); the actual rounded stroke is a circular max-filter of antialiased coverage, cached in the glyph bitmap instead of stamping every pixel on every frame. The animated word scales its stroke with its glyphs. Titles now support `outline_px` up to 96 with the same exact disk filter. The browser retains two recent caption raster caches, keyed by caption index and SHA-256 of supplied font bytes; any successful edit invalidates the cache. CPU rasterization remains the reference implementation.

Caption `word_colors` maps exact transcript tokens to RGB, e.g. `{"Zombies":[255,0,0],"RETURN":[0,220,255]}`. Each matching token overrides both fill and active highlight, retaining speech timing and motion. Case and punctuation are significant, and repeated identical tokens in a group share a color. Source-linked groups retain these settings through trims and splits.

Caption `shadow_blur_em` (0–0.5), `glow` RGBA, `glow_blur_em` (0–0.5), and `glow_strength` (0–400 percent) control optional soft effects. Blur sigma is bounded to 32 source pixels and uses the shared cropped soft mask filter. Shadow offset, opacity, shadow/outline colors and glow remain independently configurable. Effects are off unless selected or configured. Native-media and browser render paths share these features; no system font installation is needed. Tests check circular filter equivalence, thick stroke coverage, red/cyan keyword colors, animated glow, and browser rendering of the actual bundled font.


### Letter spacing and word spacing

Caption styles expose `tracking_em` (−0.10 to +0.50 em, default 0) and `word_spacing_em` (0 to 1.0 em, default 0.30). At 100-pixel type, +0.10 em adds 10 pixels between shaped character clusters. These distances scale with font size, including auto-fit. Tracking preserves font shaping and kerning and does not insert gaps inside a combining-character cluster or ligature. Word spacing is independently configurable. Both values participate in line measurement, centering and wrapping before rasterization, and use the existing caption preset/global-style and source-link machinery. Generated titles already have their own tracking control.

For thick outlines, start with +0.05 to +0.12 em tracking and adjust by eye; +0.20 em or more can create a visibly more separated effect. Tracking is not an automatic stroke collision solver: adjacent glyph contours can still meet, especially with very thick strokes or tight kerning. Existing styles retain their prior spacing unless explicitly changed.


### Neon captions (opt-in)

Five palette presets are available in both caption inspectors and the agent transaction API:

| ID | Look |
| --- | --- |
| `neon_cyan` | Electric blue outer halo and pale cyan core |
| `neon_magenta` | Hot pink halo and soft pink-white text |
| `neon_red` | Hot orange-red halo and coral text |
| `synthwave_purple` | Violet outer halo and pink tight halo |
| `toxic_green` | Electric green halo and lime-white core |

Use `{"op":"apply_caption_preset","id":"caption-id","preset":"neon_cyan"}` or omit the ID to apply to all groups. Presets preserve font and position; all remain optional. Each preset enables auto-fit, mild tracking and a short spring word pop. No flicker is enabled by default.

The existing `glow` RGBA, `glow_blur_em`, `glow_strength` represent the wide outer halo. `core_glow` RGBA, `core_glow_blur_em` (0–0.25 em) and `core_glow_strength` (0–400%) independently control the tight halo close to the glyph. Alpha zero disables either layer. Both are bounded to 32 source pixels of blur sigma. `active_glow_boost` (0–200%, default 0) adds gain only to the blurred coverage of the currently spoken word, before layer opacity. `glow_flicker` (0–0.5, default 0) smoothly modulates both halo intensities as a deterministic function of timeline time, without changing timing, text alpha or outline. No flicker is applied to existing projects. All parameters serialize with caption styles, including source-linked captions.

Paint order: shadow, wide halo, tight halo, outline, glyph fill (the optional active background is behind these). Halos use cropped soft coverage masks and normal alpha compositing in the existing CPU rasterizer; this is not yet a linear-light HDR additive bloom pass over the footage. Animated previews and native exports use the same rasterizer. The static reference export backend rejects time-varying flicker just as it rejects other unsupported animations.

The browser smoke test saves actual Futura engine-rendered screenshots of each neon preset as CI artifacts; native tests verify independent layer changes, real pixel coverage, word-local boost, deterministic seeking, and all five palettes.


### Linear-light emission and spill

The shared CPU/WGSL compositor now exposes the separate `linear_add` blend mode (code 8). It converts source and destination sRGB channels to a fixed Q16 linear-light lookup table, adds source radiance weighted by opacity, clamps to SDR white, and maps back using the identical integer inverse lookup on every backend. Existing blend modes retain their previous arithmetic. This is distinct from the legacy gamma-space Add mode.

Caption `spill_strength` (0–200%, default 0) enables an independent light-emission layer behind normal caption paint, with `spill_blur_em` (0–0.5 em) controlling softness. It uses the outer halo's RGB/alpha, follows active-word scale, boost, flicker and group transitions, and shares caption placement. Native and browser compositors add this layer in linear light onto the actual footage. New applications of the neon presets use 35% spill; existing saved styles remain unchanged unless edited. Set spill strength to zero for the previous behavior.

The output remains an opaque RGBA8 SDR frame, with per-pass clipping at SDR white. This is not an HDR framebuffer, tone mapper, scene-wide bloom, or HDR10 export pipeline. Blur masks are CPU-generated; light addition runs on the selected CPU/GPU compositor. Static reference export rejects enabled spill. Tests cover linear-light arithmetic, CPU/Vulkan and WASM/WebGPU parity and light emission over a nonblack backdrop.
