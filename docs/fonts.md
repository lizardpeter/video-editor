# Portable font library

Fonts are application-owned, not enumerated or installed from the OS. The CLI executable uses its sibling fonts/ directory. Import validates TTF/OTF and copies bytes into a content-addressed asset named by SHA-256. Original input remains untouched. The font ID is the exact byte identity, independent of family naming and host OS. Font list returns family, style, glyph count, units per em and ID. Missing/corrupt IDs fail explicitly. Font collections and variable axis selection are not exposed yet.

```sh
video-editor font-import /path/to/MyFont.ttf
video-editor font-list
video-editor font-shape <font-id> "Hello world"
```

Shaping is implemented with Rustybuzz and returns glyph IDs, UTF-8 clusters, advances and offsets in font units. This is one shaping run, not yet full bidi paragraph layout, wrapping or rasterization. No implicit system fallback. Future text layers reference font IDs and explicit fallback IDs, with packaged font license information. Curated default redistributable fonts should be distributed as a separate versioned pack; user imports stay local. Reference captions now rasterize glyphs using Rustybuzz and fontdue, and composite transparent PNGs over video. A caption may specify font_id, otherwise it uses the application default (font-default). No OS font lookup. Basic per-word shaping, wrapping and highlights are supported; complex paragraph bidi and variable font axes remain future work. The default font pack installs pinned Noto Sans v2.015 with its OFL license. Projects should use explicit font IDs for reproducibility.

## Bundled Futura Condensed Extra Bold
The original OTF is stored under `fonts/bundled/` and included in native and WASM builds. The font's SHA-256 is `7b2a2ee8f09aa0b57ad689dac5a64efc4a04fc367684fce1600986d138619ef6`. The native command `video-editor font-install-bundled` installs it into the application font store; add `--make-default` if desired. In the web editor, select **Install bundled Futura** and optionally set it as the default. Existing explicit project font IDs and default selections are preserved. The regression suite tests import identity, shaping, CFF rasterization, word-level highlight colors and browser persistence.
