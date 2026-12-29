# 0051 — An Android of our own look, with closed ADB (luz-config 1.4)

- Status: accepted
- Date: 2026-12-27

## Context

The image showed AOSP as it comes: square icons, an empty home screen, sample apps that Google keeps as examples for makers
of phones, three buttons at the bottom. Nobody wants to use such a phone, and it had no browser.

A check of the running image also found that its `adbd` listened on TCP port 5555 inside the device and asked for no key. The
build is made for test farms. An app with no rights at all could connect to `127.0.0.1:5555`, be the shell user and, with
root on, root. "USB debugging" was on, which every app can read.

## Decision

**Look.** Only what Android offers to makers of phones; the system stays Google's build, no part of it is compiled again.

- `rom/packages/luzarix-overlays`: round icons, the dark theme, gestures instead of the three buttons (Settings can bring
  them back), the default apps, the screen of a call.
- `rom/packages/luzarix-look`: the first arrangement of the home screen, which Launcher3 asks a system app for, and a clock
  widget of Android's own classes. It runs no code of ours.
- **The home screen has no empty place, whatever apps a device has.** A phone shows a clock and two full rows of four icons.
  Launcher3 takes four or five columns by the size of the screen, so one arrangement could not fit every phone; the overlay
  `home-screen` gives all of them its grid of 4 by 4. An app that may be missing has no place of its own: the optional apps
  share a folder with "Files", which Launcher3 replaces by its only app when nothing was picked, and Play Store takes
  the place of the contacts, which the phone app shows too. Tablets have six columns and an arrangement of their own.
- That overlay replaces an XML file of Launcher3 and names its attributes, which are numbers of one build of Launcher3
  (`target.txt`, `target_names.py`). The image is not built with another one, and then the numbers have to be renewed.
- The apps are builds of open projects as their authors sign them, pinned by version and SHA-256 (`apps.json`): Fossify for
  phone, messages, contacts, gallery and files, GrapheneOS Camera, and Chromium of the same build as the WebView. AOSP's
  samples leave the image. Chromium alone gets our signature: its open builds carry a test key that everybody has, and with it
  anybody could make an update of the browser that Android takes. The sources of the apps under the GPL are published with a release, as those of the system are.
- A new device gets one of the wallpapers that stay behind the icons (`calm` in `wallpapers.json`); the others are there to
  be picked.
- Google services stay the user's own package (ADR 0009, 0012).

**Optional apps.** Clock, calendar, calculator, notes, music and recorder are in the image, and a new device has none of
them: Android's own rules for preinstalled packages keep them off. `apps` of the configuration (luz-config 1.4) names those the
owner wants; the image says which it has (features `app_<name>`). For a new device the agent takes the rules of the picked ones
away before Android reads them, so the home screen is laid out with them. Later changes are applied after a boot.

**ADB.** The way in stays, for the user of the computer alone:

- In the device `adbd` listens on the virtual socket only (`service.adb.listen_addrs`), which apps may not open.
- `ro.adb.secure=1`: it asks for a key. The runtime gives Android the key of the computer's user through the agent as soon as that
  answers, before the boot is over.
- "USB debugging" is off, and Android's own `adbd` does not run. The emulator's ADB is an init service of its own
  (`luzarix-adbd`) with the same program: Android stops `adbd` whenever it sets up USB, twice at the end of every boot, and
  every connection ended with it (found on 2026-12-28: a command sent in that second was lost).

**Lowest version.** Images and system images older than Android 17 are refused at the import: they no longer get every fix.

## What this is not

The device is private and consistent: its own identity, its own names, no open doors. It does not pretend to be a phone of
another maker, its build stays `userdebug` and says so, and Play Integrity does not certify it (ADR 0009, 0030).

## Consequences

- A tool that connects to a device needs the ADB key of the user who runs the service. `adb` uses it by itself; another client
  has to read `~/.android/adbkey`. A computer where ADB never ran has no key: `adb start-server` makes one, and the device
  gets it at its next start.
- An imported image keeps its own `adbd` settings and its own look.
- The image grows by the browser. The apps of `product` are therefore compressed (erofs, lz4hc), as phones have them; the
  other files stay plain, because the computer reads some of them without mounting the image.
- The apps have to be kept up to date with each release.
- Chromium of the open project has no H.264 and AAC: pages that offer only these play no video.
