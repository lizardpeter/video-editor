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
