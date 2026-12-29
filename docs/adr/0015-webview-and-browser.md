# 0015 — A current WebView and a browser in every device: Chromium's own builds as a layer

- Status: accepted
- Date: 2026-12-03

## Context

Images carry the WebView of their Android build: Android 17 (Cuttlefish build 16968706) has AOSP's prebuilt
`com.android.webview` 145.0.7632.218, while Chromium's Stable channel for Android is 159 (2026-12-03). Apps that
render web content, sign-in pages and in-app browsers then see a WebView fourteen milestones old. The image has no
browser at all. The WebView must be renewable without building the image again, for x86_64 and arm64
images, and free to redistribute; no Google services (ADR 0009).

Candidates, checked 2026-12-03:

| Source | Licence | x86_64 / arm64 WebView | Browser | Cadence | Verdict |
|---|---|---|---|---|---|
| Chromium snapshot builds (`chromium-browser-snapshots`: `AndroidDesktop_x64`, `Android_Arm64`) | BSD-3-Clause (Chromium) | both, every revision | ChromePublic, same revision | every few hours, from `main` | **chosen** |
| Cromite (`uazo/cromite`) | GPL-3.0 (Bromite patches), GPL-2.0+ | arm64 every release; x86_64 only in v144 and v147 of 2026 | both | irregular (v153 2026-09-15, then none) | not for x86_64; a user may add it as their own layer |
| Vanadium (GrapheneOS) | own terms | x86_64 64-bit only | yes | with GrapheneOS | not offered outside GrapheneOS |
| AOSP prebuilt (`external/chromium-webview`) | Apache-2.0 / BSD | both | none | with Android releases | what images have today; stays as the fallback |
| Mulch (DivestOS), Bromite | — | — | — | discontinued | — |

## Decision

- **Source:** Chromium's own snapshot builds, `SystemWebView.apk` and `ChromePublic.apk` of one revision per
  architecture (x86_64: `AndroidDesktop_x64/<revision>/chrome-android-desktop.zip`; arm64:
  `Android_Arm64/<revision>/chrome-android.zip`). The pinned revision is the snapshot at or right after the `main`
  branch position of the current Stable milestone (`chromiumdash` `fetch_releases`, channel Stable, platform
  Android), so devices get what Chrome Stable users run, without Google's services. The pin (revision, URL,
  SHA-256 of each APK) lives in the image pipeline; a new milestone renews it after the stability check (ADR 0014)
  and a web check (pages, JavaScript, video, text input).
- **Delivery:** a system layer `webview` (ADR 0012 mechanism) built by the pipeline and shipped with the image pack.
  Chromium's WebView keeps the package name of the image's own (`com.android.webview`, Chromium's default
  `system_webview_package_name`): the layer's `product/app/webview/webview.apk` takes the place of the image's file,
  so there is one provider and a device without the layer keeps the image's. The browser goes to
  `product/app/Chromium/Chromium.apk` and holds the browser role. Renewing the layer renews only the layer; every
  image of the same architecture and API level takes it.
- **Provider list:** unchanged while the package name is the same; a provider with another name (a user's layer)
  comes with a framework resource overlay of `config_webview_packages`.
- **Notices:** Chromium's licence file (`about:credits`, `LICENSE`) goes into the layer; the pack names the
  revision and its source (`chromium.googlesource.com`).
- A user who prefers another provider (Cromite on arm64, a build of their own) adds it as their own layer.

## Checked on a device (2026-12-04, image luz22)

- WebView 159.0.8154.0 becomes the provider (`dumpsys webviewupdate`, version code 815400007); pages, network,
  JavaScript, CJK / Cyrillic text and the board's input method work.
- **No H.264 / AAC**: Chromium's open builds are made without the proprietary codecs (`MediaSource.isTypeSupported`:
  avc1 and mp4a false; VP8, VP9, AV1, Opus true) — MP4 video in apps' web content does not play, which the image's
  AOSP WebView 145 (built by Google with them) plays.
- **The browser does not render yet**: its GPU process needs more than the software graphics of phase A (Skia Graphite
  on Dawn loses its device on the guest's software Vulkan; with Graphite off the GL path is refused) — it comes back
  with stage A9. The package builder takes the browser only with `--with-browser`.
- Owner's decision (2026-12-04): the default WebView is chosen after the GPU stage A9, among ready-made builds
  only — no own Chromium build. Until then devices keep the image's WebView (145, every codec); the `webview-159`
  layer is there for those who add it.

## Consequences

- The layer is large (x86_64: WebView 420 MB, browser 430 MB, uncompressed native code), stored once per
  architecture and shared by every device; a device without a need for it may leave it out.
- Snapshot builds come from `main` at the branch point: they lack fixes merged to the Stable branch later; the pin is
  renewed with every milestone (about every four weeks).
- Snapshot builds are signed with Chromium's development key: the provider list carries no signature (userdebug
  images check none).
