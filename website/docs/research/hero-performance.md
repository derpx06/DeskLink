# Hero performance research: scroll-scrubbed WebGL video

Researched 2026-12-06. Chromium source links point at `main` on that date. Chrome 158 should be close, but check a line before relying on it.
Abbreviations: **MB** = 16x16 macroblock, **SI** = Chromium SharedImage, **HW** = hardware decoder.

## Recommendations, ranked by expected gain

1. **Fit the frame inside the H.264 level and hardware-decoder limits.** Largest gain on desktop, likely also on weak laptops.
   2560x4000 is 160x250 = 40,000 MBs. Levels 5.1 and 5.2 allow at most 36,864 (MaxFS), so the stream needs level 6.
   Chromium on Windows advertises H.264 HW decode by probing 1920x1080, 2560x1440, 3840x2160, 4096x2160, 4096x2304 and then 4096x4096. A portrait 2560x4000 stream is HW-decoded only where the GPU passes the 4096x4096 probe. Elsewhere it is software-decoded, and every frame's YUV planes are uploaded from the CPU.
   Re-pack the stack so the largest variant stays at or under 36,864 MBs and inside 4096x2304 in either orientation (for example half-resolution depth/background/sun strips, or strips placed beside the picture). Check each variant at runtime with `navigator.mediaCapabilities.decodingInfo()` (`powerEfficient`) or `VideoDecoder.isConfigSupported()`. (Q1, Q2)
2. **Budget decode throughput: playbackRate x source fps must be at most what the decoder sustains.** At 1600x2500 (15,700 MBs), level 5.1 guarantees only 983,040 / 15,700 = 62.6 fps, level 5.2 guarantees 132 fps, and level 5.0 guarantees 37.6 fps.
   A 30 fps source at 3x needs 90 decoded fps. The display can show at most 60 of them, because rVFC fires at the lower of the video rate and the display rate.
   Check the encoded level with `ffprobe` and cap `playbackRate` so that rate x fps <= ~60. Your measured 29-34 ms interval is consistent with a decoder- or level-bound pipeline. This is an inference, not a measurement: confirm with `chrome://media-internals`. (Q2, Q3)
3. **Replace play/rVFC/reversed-copy with WebCodecs `VideoDecoder`, decoding exactly the frame the scroll position needs** (GOP 8 or all-intra, one stream used for both directions). Upload each frame with `texImage2D` and call `close()` at once.
   This is deterministic in both directions, needs no playbackRate tuning and drops the second file. The worst case is about 8 decodes per frame jump with GOP 8, or 1 decode with all-intra.
   Keep the `<video>` path as the fallback; `VideoDecoder` is in Chrome 94+, Firefox 130+ and Safari 16.4+. (Q2)
4. **Keep the upload on Chromium's direct GPU-copy path.** Use `texImage2D` (not `texSubImage2D`) on `TEXTURE_2D`, level 0, unsized `RGBA`/`RGBA`/`UNSIGNED_BYTE`, the full frame (no `UNPACK_SKIP_*`), and leave `unpackColorSpace` at srgb.
   `FLIP_Y` and premultiply are folded into the same copy shader, so they cost nothing. RGB works but is "often surprisingly slow"; use RGBA.
   The gain is not quantified in any source. It is large only if you are currently on a fallback path, such as `texSubImage2D` on Linux, which takes the CPU path. (Q1)
5. **Download the MP4 whole (`fetch` → `blob()` → object URL, or an `ArrayBuffer` for WebCodecs) before enabling scrubbing.** Serve it from hashed names with `Cache-Control: max-age=31536000, immutable`.
   Chrome forces `preload` to `metadata` on cellular, so a scrub would otherwise wait on range requests mid-gesture. (Q6)
6. **Hero still: AVIF with a WebP fallback in `<picture>`, plus `<link rel=preload as=image type=image/avif fetchpriority=high imagesrcset=… imagesizes=…>`.** Fetch Priority took Google Flights' LCP from 2.6 s to 1.9 s.
   AVIF is often 30-50% smaller than WebP at similar quality. No primary source gives mobile decode times, so measure them. (Q4, Q6)
7. **Drop `filter: drop-shadow()` from the animating SVG.** Use a wide translucent stroke under the thin one, or a pre-blurred static copy.
   `stroke-dashoffset` is not a compositor-accelerated property, so the SVG repaints every frame and the blur, a convolution whose cost grows with area and radius, runs again every frame. (Q5)
8. **rVFC hygiene:**
   - Key frames off `metadata.mediaTime`, not `currentTime`.
   - Detect drops through `presentedFrames` gaps.
   - Expect no callbacks while paused.
   - Keep the `<video>` element rendered, and don't rely on the `autoplay` attribute on Android: Chrome pauses invisible muted autoplay videos. (Q3)
9. Not researched, flagged only: the shader makes ~40 texture reads per pixel at full devicePixelRatio, which may cost more GPU time than the upload. Profile GPU time before and after rows 1-4.

---

## 1. Fastest path from decoded video to a WebGL texture (Chrome)

**How Chromium uploads `HTMLVideoElement` and `VideoFrame`.** Both go through `TexImageHelperMediaVideoFrame` ([webgl_rendering_context_base.cc](https://source.chromium.org/chromium/chromium/src/+/main:third_party/blink/renderer/modules/webgl/webgl_rendering_context_base.cc)). The direct path, `use_copy_texture_chromium`, requires every one of the following (quoted from the source):

```
params.function_id == kTexImage2D && source_image_rect_is_default &&
params.depth.value_or(1) == 1 && GL_TEXTURE_2D == params.target &&
(have_image_external_essl3 || !may_need_image_external_essl3) &&
CanUseTexImageViaGPU(params) && transform == media::kNoTransformation &&
unpack_color_space_is_srgb;
```

- **`texSubImage2D` is excluded** from this direct copy. It falls to the snapshot path: an accelerated intermediate image, which means an extra GPU copy.
- **On Linux, `texSubImage2D` goes unaccelerated**, because `function_supports_gpu_teximage = params.function_id == kTexImage2D` there (crbug.com/1181562). That is a CPU-side image, i.e. a readback for GPU-decoded frames (same file).
- **Reallocation does not matter.** The fast path itself calls `gl->TexImage2D(..., nullptr)` and then copies into the texture on every upload. Using `texSubImage2D` to "avoid reallocation" saves nothing and loses the fast path (same file).
- MDN agrees in general terms: "image and video uploads through `texSubImage` can be slower than `texImage`, so benchmark those uploads before switching" ([MDN WebGL best practices](https://developer.mozilla.org/en-US/docs/Web/API/WebGL_API/WebGL_best_practices)).
- **The GPU-GPU copy.** If the frame has an SI (HW decode), Chromium first tries `CopySharedImageDirectlyToGLTexture`, then `CopyVideoFrameTexturesToGLTextureViaIntermediateSI`. The code comment reads: "Go through the fast path doing a GPU-GPU textures copy without a readback to system memory if possible. Otherwise, it will fall back to the normal SW path" (same file).
- **Android:** the Skia direct route is compiled out (`#if BUILDFLAG(IS_ANDROID) return false;`, crbug.com/40075313). The texture-copy route (`CopySubTextureCHROMIUM`) is used when the SI is single-plane or uses an external sampler ([gles2_implementation.cc](https://source.chromium.org/chromium/chromium/src/+/main:gpu/command_buffer/client/gles2_implementation.cc)).
- **Unpack flags are free on the fast path.** `CopySubTextureCHROMIUM(..., do_flip_y, do_premultiply_alpha, do_unpremultiply_alpha)` applies flip and premultiply inside the copy shader (gles2_implementation.cc). Video is opaque, so premultiply is a no-op.
- **`UNPACK_COLORSPACE_CONVERSION_WEBGL`** only changes the colour interpretation on the fallback path (`kReinterpretAsSRGB` vs `kPreserve`).
- **What does disable the fast path:** setting `gl.unpackColorSpace` to anything but srgb, a rotated video (`transform != kNoTransformation`), and a sub-rectangle (webgl_rendering_context_base.cc).

**RGB vs RGBA.**
- Both unsized `GL_RGB` and `GL_RGBA` with `UNSIGNED_BYTE` are valid direct-upload formats (`ValidFormatForDirectUploading`, gles2_implementation.cc).
- MDN: "RGB8 in particular is often surprisingly slow … Prefer to use RGBA8 and ignore the alpha yourself" ([MDN](https://developer.mozilla.org/en-US/docs/Web/API/WebGL_API/WebGL_best_practices)). Use RGBA.

**WebGL2 differences.**
- `texStorage2D` + `texSubImage2D` is the recommended pattern for static textures, but for video it loses the direct path (above).
- The WebGL2 sized formats (`RGBA8`, `RGB8`, …) return `false` in `ValidFormatForDirectUploading`: "RasterContextProvider never has ES3 context" (crbug.com/356649879, gles2_implementation.cc). That only matters for the desktop Skia route.
- Upshot: even under WebGL2, upload video with unsized `RGBA`/`RGBA`/`UNSIGNED_BYTE` through `texImage2D`. WebGL2 adds no faster video upload.

**WebCodecs `VideoFrame` → `texImage2D`.**
- `TexImageHelperVideoFrame` calls the same `TexImageHelperMediaVideoFrame`, but without the player's renderer or caches, so the conversion intermediates are rebuilt on each call (webgl_rendering_context_base.cc).
- Frames that carry only a CPU `SkImage` go `TexImageStaticBitmapImage(..., allow_copy_via_gpu=false)`, which is a CPU upload.
- So HW-decoded frames get the same single GPU YUV→RGB copy as `<video>`. The upload is not zero-copy and not faster; the gain is in control over which frame is decoded, not in upload cost.
- The spec: "VideoFrame is a CanvasImageSource" ([W3C WebCodecs §9.4](https://www.w3.org/TR/webcodecs/#videoframe-interface)).

**When the upload falls back to a CPU path:**
- `texSubImage2D` on Linux.
- Frames without an SI. Software-decoded frames get their YUV planes uploaded and converted on the GPU (`CopyVideoFrameYUVDataToGLTexture`).
- No accelerated raster context (`ShouldCreateAcceleratedImages` false, e.g. software compositing or a blocklisted GPU).
- Float or half-float destinations (`CanUseTexImageViaGPU`: `GL_FLOAT` is excluded on Android, crbug.com/710874).

**The decoder matters more than the upload.**
- H.264 table A-1 limits as implemented in FFmpeg ([h264_levels.c](https://github.com/FFmpeg/FFmpeg/blob/master/libavcodec/h264_levels.c)):

  | Level | MaxMBPS | MaxFS |
  |---|---|---|
  | 5.0 | 589,824 | 22,080 |
  | 5.1 | 983,040 | 36,864 |
  | 5.2 | 2,073,600 | 36,864 |
  | 6 | 4,177,920 | 139,264 |

- Chromium's D3D11 helper assumes H.264 to 1920x1088 and probes larger sizes. It records a portrait maximum only when the flipped landscape size also passes ([supported_profile_helpers.cc](https://source.chromium.org/chromium/chromium/src/+/main:media/gpu/windows/supported_profile_helpers.cc)).
- `decodingInfo()` returns `supported`, `smooth` and `powerEfficient`. Note: "Browsers will report a supported media configuration as smooth and powerEfficient until stats on this device have been recorded" ([MDN decodingInfo](https://developer.mozilla.org/en-US/docs/Web/API/MediaCapabilities/decodingInfo)).

**MDN also notes** that DOM uploads switch GL programs internally and flush the pipeline: "Prefer doing uploads before starting drawing" ([MDN](https://developer.mozilla.org/en-US/docs/Web/API/WebGL_API/WebGL_best_practices)). Upload first in the rAF, then draw.

## 2. Smooth scrubbing in both directions

| Approach | Cost model (sourced) | Verdict for 72 frames at ~1600x2500 |
|---|---|---|
| (a) play + rVFC | Decoder must sustain rate x fps (level table above). Callbacks are capped at the lower of the video and display rates ([rVFC spec](https://wicg.github.io/video-rvfc/)). Chrome accepts playbackRate 0.0625-16 ([html_media_element.h](https://source.chromium.org/chromium/chromium/src/+/main:third_party/blink/renderer/core/html/media/html_media_element.h)). Forward only. | What you have. Frame choice is indirect and drifts. |
| (b) seek, short GOP / all-intra | Chrome has no `fastSeek` ([BCD](https://github.com/mdn/browser-compat-data/blob/main/api/HTMLMediaElement.json), crbug.com/41276303), so every `currentTime` set is an exact seek: decode from the previous key frame. Seeks are async (`seeking`/`seeked`, [WHATWG HTML](https://html.spec.whatwg.org/multipage/media.html#seeking)). All-intra makes each seek one decode but grows the file (unquantified here; measure). | Works, but a seek's latency includes pipeline overhead you cannot see or control. Seeks must be coalesced (one in flight). |
| (c) reversed copy | Doubles bytes. A direction change needs a seek in the other element, plus a second decoder. | Fragile at direction changes. Drop it once (d) exists. |
| (d) WebCodecs ring | Configure → key chunk → deltas. "The next chunk passed to decode() MUST describe a key chunk" after `configure()`/`flush()` ([WebCodecs §4](https://www.w3.org/TR/webcodecs/#videodecoder-interface)). | **Most robust.** Random access costs at most GOP-length decodes and is identical in both directions. |

**WebCodecs details.**
- **Demuxing.** Demux the MP4 once (e.g. with mp4box.js) into an array of `EncodedVideoChunk`s with their key flags.
- **Decoding to frame N.** If N is ahead of the decoder within the same GOP, feed the deltas up to N. Otherwise feed from N's key frame. Keep at most one target in flight and skip stale targets.
- **Latency.** Set `optimizeForLatency: true`: "Hint that the selected decoder SHOULD be configured to minimize the number of EncodedVideoChunks that have to be decoded before a VideoFrame is output" ([WebCodecs §7.6](https://www.w3.org/TR/webcodecs/#dom-videodecoderconfig-optimizeforlatency)).
- **Closing frames.** "Authors are encouraged to call close() on output VideoFrames immediately … failing to release them (or waiting for garbage collection) can cause decoding to stall" ([WebCodecs §4.5](https://www.w3.org/TR/webcodecs/#dom-videodecoder-decode)).
- **How many frames are safe on Android.** Chromium's MediaCodec output goes through an `AImageReader` sized at 2 images (non-SurfaceControl), 3 (SurfaceControl) or 5 (high-frame-rate feature) ([image_reader_gl_owner.cc](https://source.chromium.org/chromium/chromium/src/+/main:gpu/command_buffer/service/image_reader_gl_owner.cc)). Inference: holding more than one or two decoder-owned `VideoFrame`s on Android will stall the HW decoder. So the "ring" must live in WebGL textures, not in `VideoFrame`s: upload, `close()`, keep the texture.
- **Memory per frame.**

  | Form | 1600x2500 | 2560x4000 |
  |---|---|---|
  | Decoded NV12 (1.5 bytes/px, [WebCodecs §9.9](https://www.w3.org/TR/webcodecs/#pixel-format)) | ~6.0 MB | ~15.4 MB |
  | RGBA8 texture | 16 MB | 41 MB |

  All 72 frames as textures would be ~1.15 GB at 1600x2500, which is not feasible. A ring of 3-4 textures around the scroll position (~48-64 MB) is a sane mobile budget. Decode ahead in the scroll direction.
- **Fallback.** Feature-detect `VideoDecoder` and `VideoDecoder.isConfigSupported({codec, codedWidth, codedHeight, hardwareAcceleration: 'prefer-hardware'})`. Keep (a) as the fallback.

## 3. requestVideoFrameCallback pitfalls

- **One-shot.** Re-register inside the callback ([web.dev rVFC](https://web.dev/articles/requestvideoframecallback-rvfc)).
- **Paused video.** Callbacks run only "if a new frame has been presented since the last run" ([spec §4.2](https://wicg.github.io/video-rvfc/)), so a paused video produces none.
- **After a seek.** One callback should follow the new frame being presented. This is inferred from the same rule; the spec does not mention seeking.
- **Chromium stops rescheduling after 2 stale frames**: `consecutive_stale_frames_ < 2`, "to make sure we don't schedule executions when paused" ([video_frame_callback_requester_impl.cc](https://source.chromium.org/chromium/chromium/src/+/main:third_party/blink/renderer/modules/video_rvfc/video_frame_callback_requester_impl.cc)).
- **`mediaTime` vs `currentTime`.** In Chromium, `currentTime` is backed by the audio clock, while `mediaTime` "is directly populated by the presentationTimestamp of the frame". Use `mediaTime` "to exactly identify frames" ([web.dev](https://web.dev/articles/requestvideoframecallback-rvfc)). Map it to a frame index with `Math.round(mediaTime * fps)`.
- **Late callbacks.**
  - A callback may be "one v-sync late". Compare `expectedDisplayTime` with `now` ([spec §1](https://wicg.github.io/video-rvfc/)).
  - Under main-thread load "we might not get a callback for every frame": watch for `presentedFrames` gaps.
- **Rate cap.** The callback rate is the lower of the video and display rates. A 3x-played 30 fps clip on a 60 Hz panel shows at most 60 fps, with frames dropped (web.dev, spec).
- **Playback-rate limits.**
  - Chrome rejects rates outside 0.0625-16 with `NotSupportedError` (`kMinPlaybackRate`/`kMaxPlaybackRate`, [html_media_element.h](https://source.chromium.org/chromium/chromium/src/+/main:third_party/blink/renderer/core/html/media/html_media_element.h)).
  - No Android- or muted-specific limit appears in that code. In practice the limit is decoder throughput (section 2).
- **Hidden `<video>`.** When nothing composites the video, Chromium's `VideoFrameCompositor` falls back to "background rendering" after `kBackgroundRenderingTimeoutMs = 250` ([video_frame_compositor.cc](https://source.chromium.org/chromium/chromium/src/+/main:third_party/blink/renderer/platform/media/video_frame_compositor.cc)). Keep the element in the layout (tiny, under the canvas) rather than `display:none`. This is a risk to verify, not a measured effect.
- **Android pauses invisible muted autoplay video.** Since Chrome 58, Android pauses videos started by the `autoplay` attribute when they are invisible ([Chrome 58 media updates](https://developer.chrome.com/blog/media-updates-in-chrome-58)). Start playback from script on scroll instead.

## 4. Stills: AVIF vs WebP (2560x1600 photographic render)

**Support.** Both are Baseline ([web-features avif](https://github.com/web-platform-dx/web-features/blob/main/features/avif.yml.dist), [webp](https://github.com/web-platform-dx/web-features/blob/main/features/webp.yml.dist)):

| Format | Status | Newly available | Widely available | Last engines to ship |
|---|---|---|---|---|
| AVIF | high | 2024-01-25 | 2026-07-25 | Chrome 85, Edge 121, Firefox 113, Safari 16.4 / iOS 16.1 |
| WebP | high | 2020 | 2023 | — |

**Size at equal quality.**
- Jake Archibald's F1 photo at "standard quality": JPEG 74.4 kB, WebP 43 kB, AVIF 18.2 kB. A high-resolution image at roughly the same quality: JPEG 249 kB, WebP 153 kB, AVIF 96 kB ([AVIF has landed](https://jakearchibald.com/2020/avif-has-landed/)).
- imgix reported 35% savings vs WebP ([web.dev AVIF updates 2023](https://web.dev/articles/avif-updates-2023)).
- AVIF's weaknesses: it smooths fine detail and gradients, and its rendering is "all-or-nothing" rather than progressive (Archibald).
- For a smooth CG render, AVIF should win clearly. Check gradients for banding: use 10-bit and a moderate quality.

**Decode time on mid-range Android.**
- No primary-source benchmark found. Cloudinary measures decode speed only in charts on a MacBook ([Sneyers 2022](https://cloudinary.com/blog/contemplating-codec-comparisons)). Blog claims that WebP decodes faster on low-end phones have no methodology.
- For one hero image the extra decode time is likely smaller than the transfer saving on mobile networks. Measure with `await img.decode()` timing and the DevTools "Image Decode" track on the Pad 7.

**Recommendation.** Use `<picture>` with an AVIF source, a WebP source and an `<img>` fallback.

## 5. `filter: drop-shadow()` on an SVG with an animating `stroke-dashoffset`

- **Accelerated properties.** Chrome's hardware-accelerated animation properties are "only `opacity`, `filter`, and `transform`". SVG acceleration in Chromium 89 covers those, not SVG geometry or paint attributes ([Chrome blog](https://developer.chrome.com/blog/hardware-accelerated-animations)). An animated `stroke-dashoffset` therefore repaints the SVG every frame.
- **Blur cost.** "anything that involves a blur (like a shadow…) takes longer to paint than drawing a red box" ([web.dev animations guide](https://web.dev/articles/animations-guide)).
- **Convolution cost.** Blur is a convolution: "The bigger the image or the bigger the blur radius, the more costly the effect is". A promoted blurred element "needs to be re-blurred every frame by the GPU" ([Chrome blog: animated blur](https://developer.chrome.com/blog/animated-blur)).
- **Recommendation.**
  - Draw the glow as a second, wider path with low `stroke-opacity` (and round caps), animated with the same dash. That costs plain path fills, with no convolution.
  - If a soft edge is essential, pre-blur a static copy once and reveal it with the same dash or a mask.
  - Verify with DevTools Paint flashing and the Performance panel. No source quantifies the difference.

## 6. Static-host delivery

- **Hashed assets.** `Cache-Control: max-age=31536000, immutable` for hashed names and `no-cache` for `index.html` ([MDN Cache-Control](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Cache-Control)). `immutable` "will be ignored in some browsers", so treat it as an optimisation only ([web.dev HTTP cache](https://web.dev/articles/http-cache)).
- **Hero still preload.**
  - The `type` on a preload makes browsers skip unsupported formats ([MDN preload](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Attributes/rel/preload)).
  - Use `imagesrcset`/`imagesizes` for the phone and desktop variants. Preload only the AVIF: "unlike `<picture>` it won't stop at the first supported type", so multiple typed preloads all download ([web.dev](https://web.dev/articles/preload-responsive-images)).
  - Add `fetchpriority="high"`: Google Flights went from 2.6 s to 1.9 s LCP. "Preloaded" images otherwise "still get a low priority" until layout ([web.dev Fetch Priority](https://web.dev/articles/fetch-priority)).
- **MP4: range requests vs whole file.**
  - `preload` is a hint. Chrome forces `metadata` on cellular and `none` with Data Saver ([web.dev fast playback](https://web.dev/articles/fast-playback-with-preload)).
  - `<link rel=preload as=video>` is "not currently supported in Chrome or Safari" and is incompatible with Range requests (same article).
  - For a scrubbed hero of a few MB, `fetch()` the whole file after the still has painted, then use `URL.createObjectURL(await res.blob())`. A blob is a file handle, not renderer memory (same article). For WebCodecs, use `arrayBuffer()` and demux.
  - Every scrub then hits local data. Range requests stay fine for the initial metadata only if the file is fast-start (moov first); that is unsourced here, so check with `ffprobe`.
