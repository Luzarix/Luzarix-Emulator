# 0033 — Own images from a recipe: a folder becomes a layer (lea/1 1.9, `luz_recipe` 1.0)

- Status: accepted (task G1); checked on a device 2026-12-23 (image `luz28`, `tests/spikes/release/image_check.py`: files,
  property, setting, scripts, an app of each kind, an app taken away). `properties`, `settings`, `scripts` and apps with
  `"install": "user"` need an image with the feature `layer_setup`, which images have from `luz28` on
- Date: 2026-12-23

## Context

- A user wants devices that start with their own apps, files, defaults and scripts, without WSL, Python, a compiler or a
  signing key. The image pipeline (`rom/pipeline`) needs all four.
- A layer (ADR 0012) already puts files and system apps over `product` and `system_ext`. `layers.add` takes a finished
  package, though: a tree the user has to lay out by hand, with nothing that says what is wrong in it.
- What a layer lacked before this decision:

| What | Why | Now |
|---|---|---|
| Rights and owner of a file | the writer gave everything `0644 root:root`, so a program in `/product/bin` could not run | the erofs writer takes them per file |
| Leaving out an app of the image | a layer could only add | a whiteout (character device 0/0), which overlayfs reads as "not here" |
| Properties | `init` reads `build.prop` before `/data` and the layers are there | the device applies them (below) |
| `.rc` files | `init` reads them once, before the layers are there | not possible; scripts instead |
| Apps the user can remove, settings | they live in `/data`, which a layer does not touch | the device applies them (below) |

## Decision

- **A recipe makes a layer, not an image.** The image, its signature and its version stay as they are; a new version of
  the image keeps working with the layer while the API level is the same. Building takes seconds and no key. What a layer
  cannot reach (`system`, `vendor`, the kernel, the boot chain) stays the matter of an imported image (ADR 0013).
- **A recipe** is a folder with `recipe.json` and the files it names. The contract is [`recipe.md`](../recipe.md), the schema
  [`recipe.schema.json`](../recipe.schema.json), generated from the types of `luz-layers`. Members: `name`, `image`, `apps`,
  `files`, `remove`, `properties`, `settings`, `scripts`.
- **Every refusal names its line**, and all of them come at once. The text is read into the types directly, so an unknown
  member or a wrong type has the reader's own line; a rule broken by a correct text (a file that is not there, an APK for
  another processor) names the member, and its line is looked up in the text. No JSON library with positions is needed.
- **The service builds** (`luz-layers`), so `luzctl`, the Manager and other clients use the same calls. `lea/1` 1.9:
  - `layers.check {path, image?}` → `RecipeReport`: refusals, warnings, and what the layer would hold. Writes nothing.
  - `layers.build {path, name?, image?}` → `LayerInfo`; progress as `layer.add_progress`, stages `check`, `read`, `build`.
    A recipe with refusals is `invalid_params`, one refusal per line in `detail`. A second build makes a second layer;
    devices keep the one they have.
  - `layers.build_cancel {path}`. The end of the client's connection cancels its builds too, and leaves no folder.
  - `LayerInfo.recipe`: the app folders it leaves out and which parts the device has to apply.
  - All three name a path of the service's computer, so a client over the network (ADR 0031) does not get them.
- **What the device applies itself** travels in the layer as `setup/` beside `product/` and `system_ext/`: `setup.json`
  (`luz_setup` 1.0), APK files and scripts. The agent reads it from the mounted layer; no channel to the host is needed.
  An image that can do it names the feature `layer_setup`. Without it `devices.create` and `devices.update` answer
  `not_supported` with the detail `config.layers`: a device must not start without half of its recipe and say nothing.
  - `properties`: before the first app starts. `persist.*` once per build of the layer, so that a later change made on the
    device stays; the others at every start.
  - `settings`, apps for the user and `"run": "first_start"`: once per build of the layer, after the boot.
  - `"run": "every_start"`: after each boot. Scripts run as root, one after another, with a time limit.
- **`remove` names a folder** (`/product/app/Calendar`), as `pm path` prints it, and `image` must name the image: the service
  reads the folder list from the image's own `super` partition table and its erofs directories, so a name that is not there is
  refused with the names that are. Apps a device cannot work without (System UI, Settings, the launcher, WebView, …) are
  refused. A package name would need every APK of the image to be decompressed and read.
- **Refreshing** (ADR 0016) a layer made from a recipe is refused: the recipe is its source, and a rebuilt tree would lose
  the rights and the whiteouts.
- **No library is added.** `serde`, `serde_json`, `schemars` and `zip` are in the workspace; the erofs writer, the readers of
  the sparse format, of the logical partitions and of erofs directories are small and our own.

## Decision: a recipe is somebody else's file

A recipe may come from a chat or a forum. On the host it can do nothing but fill its own layer:

- `file` and `from` stay inside the recipe's folder: plain names with `/`, no drive, no `..`, and no link in any part of the
  path, junctions included. `to` starts with `/product/` or `/system_ext/`.
- Bounds: `recipe.json` 1 MiB, 10 000 files, 2 GiB per file, 3 GiB together, an APK's manifest 4 MiB unpacked, its native
  libraries 1 GiB unpacked. What is copied is measured again while it is copied.
- Nothing of a recipe becomes a command line or a part of one, on the host or in the device. A script reaches the device as
  a file, and only its path is handed to `sh`.
- In the device a script is root. `luzctl image recipe check` therefore lists the scripts, and the document says to read them.

## Decision: the boundary of ADR 0009

- **Properties are an allowlist**: `persist.`, `debug.`, `log.tag.`, `dalvik.vm.` and `ro.config.`, without the names that belong
  to the board or to the identity of a device. `ro.product.*`, `ro.build.*`, `ro.boot.*`, `ro.hardware*`, `ro.kernel.*`, `ro.debuggable`
  and every other name are refused. A list of forbidden names would miss the next one that hides the emulator.
- Files cannot replace `build.prop`, `etc/selinux`, `etc/init`, `etc/vintf`, the APEX folders or the board's own files. A
  declared feature `com.google.*` is refused: apps use it to recognise Google's phones.
- Google's apps (`com.google.android.*`, Play Store) are refused with a hint to `layers add`, which takes a package the user has
  (ADR 0012). The example recipe and the one `init` writes hold no apps and no names of real phones.
- `android_id` and the like are refused among the settings: every device would have the same one.

## Consequences

- With images before `luz28`, `apps` (as system apps), `files` and `remove` work. The rest needs an image with the agent's part
  (`rom/packages/luzarix-agent`, `setup.rs`).
- A `ro.config.*` property the image sets itself keeps its value, because Android sets a `ro.*` property once; the check warns.
- What the device could not do is in its log only, not yet in `vm.health`.
- The signature of an APK is looked for, not verified: Android verifies it when it reads the app.
- An app that the image has too, signed with another key, can keep a device from starting. The check warns about
  `com.android.*`; it does not know the image's keys.
- Removing an app frees no space: it stays in the image and is only hidden.
- Building the same recipe often leaves many layers; `luzctl layers rm` deletes those no device uses.
