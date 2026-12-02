# Portable font library

Fonts are application-owned, not enumerated or installed from the OS. The CLI executable uses its sibling fonts/ directory. Import validates TTF/OTF and copies bytes into a content-addressed asset named by SHA-256. Original input remains untouched. The font ID is the exact byte identity, independent of family naming and host OS. Font list returns family, style, glyph count, units per em and ID. Missing/corrupt IDs fail explicitly. Font collections and variable axis selection are not exposed yet.

```sh
video-editor font-import /path/to/MyFont.ttf
video-editor font-list
video-editor font-shape <font-id> "Hello world"
```

Shaping is implemented with Rustybuzz and returns glyph IDs, UTF-8 clusters, advances and offsets in font units. This is one shaping run, not yet full bidi paragraph layout, wrapping or rasterization. No implicit system fallback. Future text layers reference font IDs and explicit fallback IDs, with packaged font license information. Curated default redistributable fonts should be distributed as a separate versioned pack; user imports stay local. The legacy ASS caption renderer still uses system fonts until the native text compositor replaces it; do not consider caption renders reproducible yet.
