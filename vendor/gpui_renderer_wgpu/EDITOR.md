Based on the Apache 2.0 crate gpui_renderer_wgpu 0.3.0 from Zed Industries.
The published crate checksum is recorded in the parent repository's pre-patch lockfile at 3a0efdb. See LICENSE-APACHE.

Local changes are confined to the manifest, module declarations, wgpu_atlas.rs and resident.rs. The Linux renderer exposes a weak reference to its current device and a scoped image registration for a GPU producer. Its normal image, glyph, SVG and web paths are unchanged. This crate has no editor dependency and can be shared by GPUI hosts. Recheck these hooks when upgrading GPUI.
