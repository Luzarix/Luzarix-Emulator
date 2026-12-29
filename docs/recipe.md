# Recipes: an image of your own, `luz_recipe` 1.0

A recipe is a folder with `recipe.json` and the files it names: your apps, files, default settings and start scripts. The
service makes a **layer** of it ([`api.md`](api.md), "Layers"), and devices with that layer start with everything in place.
The image itself stays as it is, so no compiler, no Python and no signing key are needed.

- Schema: [`recipe.schema.json`](recipe.schema.json) — **generated** from `vmm/crates/service/luz-layers/src/recipe/format.rs`;
  regenerate with `LUZ_WRITE_SCHEMAS=1 cargo test -p luz-layers --test schema`.
- Example: [`examples/recipe/`](examples/recipe/), the one `luzctl image recipe init` writes.
- Why it is made this way: [ADR 0033](adr/0033-image-recipes.md).

## From a folder to a device

```
luzctl image recipe init my-image
luzctl image recipe check my-image --image android-17-x86_64-luz
luzctl image recipe build my-image --image android-17-x86_64-luz
luzctl devices create Phone --image android-17-x86_64-luz --layer my-image
```

`check` writes nothing. It names every problem with its line (`recipe.json:12: files[1].to: …`) and lists what the layer
would hold. `build` prints the id of the layer, which is made from its name. A second build makes a second layer: devices
keep the one they have until their configuration names another, and `luzctl layers rm` deletes those no device uses.

## Members

```json
{
  "luz_recipe": "1.0",
  "name": "My image",
  "image": "android-17-x86_64-luz",
  "apps": [ { "file": "apps/notes.apk", "install": "user" } ],
  "files": [ { "from": "files/hello.sh", "to": "/product/bin/hello", "mode": "0755", "owner": "root:shell" } ],
  "remove": [ "/product/app/Calendar" ],
  "properties": { "debug.my_image.greeting": "hello" },
  "settings": { "system": { "screen_off_timeout": "600000" } },
  "scripts": [ { "file": "scripts/first-start.sh", "run": "first_start", "timeout_s": 60 } ]
}
```

Only `luz_recipe` and `name` are required, and a recipe needs something for a device to do. Unknown members are refused.

| Member | What |
|---|---|
| `$schema` | For editors: path or URL of the schema. The service does not read it |
| `luz_recipe` | `"1.0"` |
| `name` | Shown name of the layer, 1 to 64 characters |
| `image` | The installed image the recipe is for; the image a call names comes first. Without either, the recipe is checked for this computer's processor only. Needed for `remove` |
| `apps[]` | `file`: an APK in the folder; `splits`: more APK files of the same app; `install`: `system` (default, cannot be uninstalled), `privileged` (a system app with the privileged permissions its manifest asks for) or `user` (as if the user had installed it) |
| `files[]` | `from`: a file, or a folder with everything in it; `to`: its place under `/product/` or `/system_ext/`; `mode`: rights of the files, `0644` by default; `owner`: `root` (default), `root:shell` (programs for the ADB shell) or `system` |
| `remove[]` | Folders of the image's apps the device must not have, as `adb shell pm path <package>` prints them. The app stays in the image and is hidden, so this frees no space |
| `properties` | Android properties; see below for the names |
| `settings` | Values for the tables `system`, `secure` and `global`, as `settings put` takes them |
| `scripts[]` | `file`: a script for `/system/bin/sh`; `run`: `first_start` (default) or `every_start`; `timeout_s`: 1 to 600, 60 by default |

## What the device does itself

Apps with `system` or `privileged`, `files` and `remove` are there as soon as the device starts. The rest is done by the
device, and its image must have the feature `layer_setup` ([`packs.md`](packs.md)); `luzctl image recipe check --image …`
warns when it does not. A device of an older image refuses such a layer (`not_supported`, `config.layers`).

| What | When |
|---|---|
| `persist.*` properties | Before the first app starts, once per build of the layer: a later change made in the device stays |
| Other properties | Before the first app starts, at every start |
| `settings`, then apps with `user`, then `first_start` scripts | After Android's start, once per build of the layer |
| `every_start` scripts | After that, at every start |

- With several layers the lowest comes first, so the top one has the last word.
- Scripts run one after another, as root, in the order of the recipe. A script that takes longer than its time is ended with
  everything it started. What it leaves in the background (`program &`) goes on after a normal end.
- A `first_start` script runs at most once, also when the device was switched off meanwhile. An app Android refused, for
  example for lack of space, is tried again at the next start.
- What was done and what failed is in the device's kernel log, with the first 200 lines of each script's output:
  `adb root`, then `adb shell dmesg | grep luzarix-agentd`. A failure keeps nothing else from being done.

## What a recipe cannot do

A device made with a recipe is still an emulator that says so ([ADR 0009](adr/0009-product-boundary.md)).

- **Properties** are `persist.*`, `debug.*`, `log.tag.*`, `dalvik.vm.*` and `ro.config.*`, without the names of the board and of
  a device's identity. `ro.product.*`, `ro.build.*`, fingerprints and all other names are refused. A `ro.config.*` property
  the image sets itself, such as `ro.config.ringtone`, keeps the image's value: Android sets a `ro.*` property once.
- **Settings** every device has a value of its own for, such as `android_id`, are refused.
- **Files** go to `product` and `system_ext` only, and not to the folders of the system's own parts: `etc/init` (use `scripts`),
  `etc/selinux`, `etc/security`, `etc/vintf`, `apex`, `build.prop`, and names that begin with `luzarix`.
- **Google's apps** and features that name Google's phones are refused. A package of Google services you have goes in with
  `luzctl layers add` ([ADR 0012](adr/0012-layers.md)).
- **Apps** need a signature and native code for the image's processor, and must accept its API level. The signature is
  verified by Android, not by the check.
- **Apps a device needs** (System UI, Settings, the launcher, WebView and the like) cannot be removed.
- Names in the device have Latin letters, digits and `._+-@=,`. Two names that differ only in capital letters are refused.

| Bound | Value |
|---|---|
| `recipe.json`; a script | 1 MiB each |
| Files; one file; all together | 10 000; 2 GiB; 3 GiB |
| Apps; scripts | 200; 32 |
| Value of a property; of a setting | 91 bytes; 256 bytes |

## A recipe from somebody else

On your computer a recipe can only fill its own layer: links and paths out of its folder are refused, and nothing in it is
run. **In the device its scripts are root and its apps are part of the system**, also in a device with `root: false`. Read
the scripts `check` lists before you build, and give a device with a stranger's recipe no accounts you care about.
