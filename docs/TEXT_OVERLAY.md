# Author signature

Proposal: https://github.com/neerajsunil/pip-recorder/issues/3

Open **Settings → Recording → Author signature** and enable **Show a text signature**.
Enter your name, website, social handle or other attribution. Choose one of four
corners, Small/Medium/Large text, White/Black/Yellow, and an optional contrast panel.
The signature is off by default. The text and choices are stored locally in the
existing preferences file; no contact details are sent anywhere by this feature.
Visible URLs are pixels in the MP4, not clickable links.

## Behavior

- Unicode, including Cyrillic, is drawn using Segoe UI / Windows font fallback.
- Up to 300 Unicode characters and three explicit lines. Empty/invalid enabled
  signatures show guidance and prevent starting a recording.
- Long text wraps within the captured picture. Text exceeding the available
  texture area is shortened/clipped by Windows; check the actual preview.
- The size is relative to picture height (18, 26 or 36 px at 1080p). The margin is
  2.5% of picture height. The signature stays inside the captured picture when the
  source resizes; if the output is letterboxed, it is anchored inside the picture,
  rather than in the black bars.
- Both display and application-window recording use the same compositor.
- Preview and recording use the same rasterizer. Text is composited after HDR to
  SDR normalization and before output scaling / conversion to NV12, so it reaches
  all encoders without a CPU readback of the video.
- Settings are locked during recording. Stop before editing the signature.
- With the feature disabled, no signature texture or additional preview copy is
  allocated. Previously saved preferences remain compatible and keep it disabled.

## Testing

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets --features diagnostics --locked -- -D warnings
cargo test --workspace --locked
cargo run -p fastrecorder --profile fast --locked
```

Windows builds need Rust MSVC, C++ Build Tools and the Windows SDK. The recording
and playback checks require a running native Windows build; the settings mockup
does not establish that the MP4 path works.

For an isolated UI screenshot with sample text and no private capture:

```powershell
cargo run -p fastrecorder --features diagnostics -- --docs-snapshot signature-settings.png --docs-view signature-settings --docs-height 1750 --software-ui
```

Core-only tests can also run through WASI when a native linker is unavailable:

```powershell
rustup target add wasm32-wasip1
rustc --edition=2024 --test --target wasm32-wasip1 crates/core/src/lib.rs -o target/core-tests.wasm
node scripts/run-wasi-tests.cjs target/core-tests.wasm
```

Native manual checks before upstream review:

1. Open old settings; signature is off. Configure Cyrillic, `&`, URLs and multiple
   lines; restart and verify all options and text survive unchanged.
2. Verify all four positions on light/dark/changing backgrounds, panel on/off,
   every color/size. Check visibility in idle and recording preview.
3. Edit or disable on a static desktop; old text should disappear. Toggle preview,
   minimize/restore and change sources; no ghost signatures or capture-buffer edits.
4. Record display/window, resize the window, test non-primary monitors and mixed
   desktop DPI, HDR input, 720p/1080p output and letterboxing. Play the MP4 and
   compare signature text, placement and contrast with preview.
5. Test a long unbroken URL, maximum text, blank text and small source windows.
6. Verify disabled recordings contain no signature and performance remains normal.

The implementation is separate from the local click-highlighting draft. Neither
proposal implies that the upstream maintainer has agreed to merge it.
