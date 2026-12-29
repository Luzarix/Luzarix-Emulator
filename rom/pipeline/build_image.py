# Copyright 2026 The Luzarix Authors
# SPDX-License-Identifier: Apache-2.0
"""Builds a Luzarix image folder from a Cuttlefish image folder (stage A3; WSL `LuzarixBuild`, root).

    python3 build_image.py --source DIR --out DIR --key PEM --agent BIN [--ui-jar JAR] [--digitalis DIR --binfmt BIN]
        [--wallpapers DIR] [--overlays DIR] [--apps DIR] [--look DIR] [--kernel DIR] [--guest-vulkan DIR]
        [--camera DIR] [--video DIR] [--composer DIR] [--work DIR]

`--source` is a runtime image folder (`kernel`, ramdisks, `bootconfig.txt`, `cmdline.txt`, `img/*.img`).
Steps: super → logical partitions; each changed partition (system: Digitalis; product: the files of
`rom/overlay/product`, `luzarix-agentd` (`--agent`), the board's health HAL (`luzrom/health.py`, from
the vendor APEX), the policy lines of `rom/overlay/product-append`, the brand wallpapers of `--wallpapers`
(`rom/packages/luzarix-wallpapers`, `luzrom/wallpaper.py`; their catalog also goes to `<out>/wallpapers.json`), the
framework resource overlays of `--overlays` (`rom/packages/luzarix-overlays`, `luzrom/rro.py`, enabled per device by
boot properties))
is extracted, overlaid, rebuilt with labels from the merged `file_contexts` and checked against the
original (labels, capabilities, owners, modes); the split SELinux policy is compiled as init does;
hashtree + FEC footer like the original; `vbmeta_system` signed again with `--key`; super rebuilt by
`lpmake`; unchanged files linked. Writes `IMAGE.json`.

`--apps` is the board's app set (`rom/packages/luzarix-ime/build_ime.py`: the input method): `/product/priv-app`.

`--look` is the output of `rom/packages/luzarix-look/build_look.py`: the apps of a device and the first arrangement of its
home screen (`luzrom/app_set.py`, ADR 0051): `/product/app`. AOSP's samples leave (`rom/overlay/cleanup.json`).

`--kernel` is the output of `rom/kernel/build_kernel.sh`: the image gets that kernel and its modules in place of
the source's (`luzrom/kernel.py`: `kernel`, `vendor_ramdisk`, system_dlkm and vendor_dlkm rebuilt; own key only).

`--guest-vulkan` is the output of `rom/packages/luzarix-gfxstream-vk/build_driver.sh`: the board's guest Vulkan driver
goes to the vendor partition and serves the GPU mode (`luzrom/vulkan.py`, ADR 0020; vendor rebuilt, own key only).

`--camera` is the output of `rom/packages/luzarix-camera/build_camera.sh`: the cameras show the pictures of the host
(`luzrom/camera.py`, ADR 0038; vendor rebuilt, own key only).

`--video` is the output of `rom/packages/luzarix-video/build_video.sh`: the codec service that has the videos of apps decoded
by the host goes to the vendor partition with copies of Android's codec libraries (`luzrom/video.py`, ADR 0041; own key only).

`--composer` is the output of `rom/packages/luzarix-composer/build_composer.sh`: the frame signal rests while nothing is drawn
(`luzrom/composer.py`, ADR 0054; vendor rebuilt, own key only).

`--key` is the key the source's vbmeta chains to (the AOSP test key), or an own key (the project's for official
images, e.g. `<dev root>/keys/luzarix/avb_rsa4096.pem`): then the whole chain is signed again —
boot / init_boot hash footers, `vbmeta_system_dlkm`, `vbmeta_vendor_dlkm` and the main `vbmeta`, which
keeps every descriptor of the source's (checked) with chain descriptors to our public key.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from luzrom import (app_set, apps, avb, bootconfig, camera, chain, cleanup, composer, health, kernel, lp, overlay,  # noqa: E402
                    partition, rro, sepolicy, video, vulkan, wallpaper)
from luzrom.partition import Overlay  # noqa: E402

LPMAKE = Path(os.environ.get("LUZ_LPMAKE", "/opt/cvd-host/bin/lpmake"))
OVERLAY = Path(__file__).resolve().parents[1] / "overlay"
PRODUCT_APPEND_CONTEXTS = OVERLAY / "product-append" / "etc" / "selinux" / "product_file_contexts"
SYSTEM_CHAIN = ("product_a", "system_a", "system_ext_a")
HEALTH_HAL = "android.hardware.health-service.luzarix"   # rom/overlay/product/etc/init/luzarix-health.rc
# The product's identity: ro.product.* of the product partition come first in
# ro.product.property_source_order, so Build.BRAND / MODEL and the device name say Luzarix; the build
# fingerprints stay the source's (changing them needs vendor rebuilt too, or Android reports an
# inconsistent build).
BRAND_PROPS = {"ro.product.product.brand": "Luzarix", "ro.product.product.manufacturer": "Luzarix",
               "ro.product.product.model": "Luzarix Phone", "ro.product.product.name": "luzarix_phone",
               "ro.product.product.device": "luzarix_x86_64"}   # descriptors of vbmeta_system, in its order
# adbd asks every client for the key of the computer's user (etc/init/luzarix-adb.rc, ADR 0051).
ADB_PROPS = {"ro.adb.secure": "1"}

def log(message: str) -> None:
    print(f"[{time.strftime('%H:%M:%S')}] {message}", flush=True)


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as src:
        for block in iter(lambda: src.read(4 * 1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def run(*args: str) -> None:
    result = subprocess.run(list(args), capture_output=True, text=True)
    if result.returncode != 0:
        raise RuntimeError(f"{Path(args[0]).name} failed: {(result.stderr or result.stdout).strip()[-2000:]}")


def unpack_super(source: Path, work: Path) -> tuple[lp.Metadata, dict[str, Path]]:
    raw = work / "super.raw"
    run("simg2img", str(source), str(raw))
    parts = work / "parts"
    parts.mkdir(exist_ok=True)
    images: dict[str, Path] = {}
    with raw.open("rb") as src:
        metadata = lp.read_metadata(src)
        for logical in metadata.partitions:
            if logical.extents:
                images[logical.name] = parts / f"{logical.name}.img"
                with images[logical.name].open("wb") as dst:
                    lp.extract(src, logical, dst)
    raw.unlink()
    return metadata, images


def product_overlay(tree: Path, args: argparse.Namespace, health_hal: Path) -> list[str]:
    """Board init fragments, the agent and its SELinux domain, the health HAL, the UI-tree server
    (`rom/packages/luzarix-ui`), the brand wallpapers, the framework resource overlays, the board's apps (the
    input method), the apps of a device (`rom/packages/luzarix-look`); the policy hash file follows the policy."""
    added = overlay.add_tree(OVERLAY / "product", tree, "etc")
    added.append(overlay.add_file(args.agent, tree, "bin/luzarix-agentd"))
    if args.ui_jar:
        if not (tree / "framework").is_dir():
            added.append(overlay.add_dir(tree, "framework"))
        added.append(overlay.add_file(args.ui_jar, tree, "framework/luzarix-ui.jar"))
    added.append(overlay.add_dir(tree, "bin/hw"))
    added.append(overlay.add_file(health_hal, tree, f"bin/hw/{HEALTH_HAL}"))
    for add, folder in ((wallpaper.add, args.wallpapers), (rro.add, args.overlays), (apps.add, args.apps),
                        (app_set.add, args.look)):
        if folder:
            added += add(tree, folder)
    overlay.append_tree(OVERLAY / "product-append", tree)
    overlay.set_props(tree / "etc" / "build.prop", BRAND_PROPS | ADB_PROPS)
    selinux = tree / "etc" / "selinux"
    digest_file = selinux / "product_sepolicy_and_mapping.sha256"
    digest_file.write_text(sepolicy.mapping_sha256(selinux, "product_sepolicy.cil"), encoding="utf-8")
    return added


def overlays(args: argparse.Namespace, health_hal: Path, modules: kernel.TreeModules | None,
             vendor: list[Overlay]) -> dict[str, Overlay]:
    """What changes in each partition: the options of the command line, and what was made ready from them."""
    result: dict[str, Overlay] = {"product_a": lambda tree: product_overlay(tree, args, health_hal)}
    if vendor:
        result["vendor_a"] = lambda tree: [path for add in vendor for path in add(tree)]
    if args.digitalis:
        if args.binfmt is None:
            raise ValueError("--digitalis needs --binfmt (rom/packages/luzarix-binfmt)")
        result["system_a"] = lambda tree: overlay.digitalis(tree, args.digitalis, args.binfmt)
    if modules is not None:
        for name in kernel.PARTITIONS:
            result[name] = lambda tree, name=name: modules.apply(tree, name)
    # What the board leaves out (rom/overlay/cleanup.json), after the partition's own overlay.
    for name in cleanup.PARTITIONS.values():
        if cleanup.listed(name):
            earlier = result.get(name)
            result[name] = lambda tree, name=name, earlier=earlier: [*(earlier(tree) if earlier else []),
                                                                     *cleanup.remove(tree, name)]
    return result


def vendor_overlays(args: argparse.Namespace, images: dict[str, Path]) -> list[Overlay]:
    """What the options put into the vendor partition, made ready from the source's partitions."""
    parts: list[Overlay] = []
    if args.guest_vulkan:
        parts.append(lambda tree: vulkan.add(tree, args.guest_vulkan))
    for module, folder, source in ((camera, args.camera, "vendor_a"), (video, args.video, "system_a"),
                                   (composer, args.composer, "vendor_a")):
        if folder:
            prepared = module.prepare(images[source], folder, args.work)
            parts.append(lambda tree, module=module, prepared=prepared: module.add(tree, prepared))
    return parts


def compile_policy(images: dict[str, Path], work: Path) -> tuple[Path, dict[str, str], str]:
    """The policy of the new images, compiled as init does; the hashes that go beside it; the partition it belongs to."""
    roots: dict[str, Path] = {}
    mounted: list[Path] = []
    compiled = work / sepolicy.COMPILED
    try:
        for name in ("system_a", "system_ext_a", "product_a", "vendor_a", "odm_a"):
            if name not in images:
                continue
            point = work / f"policy-{name}"
            point.mkdir(exist_ok=True)
            run("mount", "-t", "erofs", "-o", "loop,ro", str(images[name]), str(point))
            mounted.append(point)
            roots[name] = point
        sepolicy.compile_parts(roots, compiled)
        return compiled, sepolicy.hashes(roots), sepolicy.home(roots)
    finally:
        for point in mounted:
            subprocess.run(["umount", str(point)])


def link_or_copy(source: Path, target: Path) -> None:
    target.parent.mkdir(parents=True, exist_ok=True)
    target.unlink(missing_ok=True)
    try:
        os.link(source, target)
    except OSError:
        shutil.copyfile(source, target)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--key", type=Path, required=True)
    parser.add_argument("--agent", type=Path, required=True)
    parser.add_argument("--ui-jar", type=Path, help="luzarix-ui.jar (rom/packages/luzarix-ui/build_ui.py)")
    parser.add_argument("--digitalis", type=Path)
    parser.add_argument("--binfmt", type=Path)
    parser.add_argument("--wallpapers", type=Path, help="wallpaper set (rom/packages/luzarix-wallpapers)")
    parser.add_argument("--overlays", type=Path, help="resource overlays (rom/packages/luzarix-overlays)")
    parser.add_argument("--kernel", type=Path, help="kernel build (rom/kernel/build_kernel.sh)")
    parser.add_argument("--apps", type=Path, help="the board's apps (rom/packages/luzarix-ime/build_ime.py)")
    parser.add_argument("--look", type=Path, help="the apps of a device (rom/packages/luzarix-look/build_look.py)")
    parser.add_argument("--guest-vulkan", type=Path,
                        help="guest Vulkan driver (rom/packages/luzarix-gfxstream-vk/build_driver.sh output)")
    parser.add_argument("--camera", type=Path, help="camera library (rom/packages/luzarix-camera/build_camera.sh output)")
    parser.add_argument("--video", type=Path, help="codec service (rom/packages/luzarix-video/build_video.sh output)")
    parser.add_argument("--composer", type=Path,
                        help="composer library (rom/packages/luzarix-composer/build_composer.sh output)")
    parser.add_argument("--work", type=Path, default=Path("/work/build"))
    args = parser.parse_args()
    started = time.time()
    shutil.rmtree(args.work, ignore_errors=True)
    args.work.mkdir(parents=True)
    report: dict = {"source": str(args.source), "built": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
                    "digitalis": str(args.digitalis) if args.digitalis else None,
                    # The product overlay's agent mounts a device's layers (ADR 0012, luzarix-agent.rc), applies what their
                    # recipes ask for (ADR 0033) and closes root when the device asks for it (ADR 0030, luzarix-root.rc).
                    "features": ["agent", "layers", "layer_setup", "root_switch"]}

    vbmeta_system = avb.info(args.source / "img" / "vbmeta_system.img")
    key_sha1 = avb.public_key_sha1(args.key, args.work / "key.pub")
    own_key = key_sha1 != vbmeta_system.public_key_sha1
    report["key_sha1"] = key_sha1
    report["own_key"] = own_key
    log(f"key {key_sha1}: " + ("own key, the whole chain is signed again" if own_key else "the source's chain key"))
    modules = None
    if args.kernel:
        if not own_key:
            raise ValueError("--kernel needs an own --key: vbmeta_system_dlkm and vbmeta_vendor_dlkm are signed again")
        build = kernel.load(args.kernel)
        log(f"kernel {build.release}: {len(build.modules)} modules built; kernel and vendor ramdisk")
        report["kernel"], modules = kernel.install(build, args.source, args.out)
    if args.guest_vulkan:
        if not own_key:
            raise ValueError("--guest-vulkan needs an own --key: the main vbmeta covers the vendor partition")
        report["guest_vulkan"] = vulkan.catalog(args.guest_vulkan)     # fail before any partition is rebuilt
        report["features"].append("guest_vulkan")
    if args.camera:
        if not own_key:
            raise ValueError("--camera needs an own --key: the main vbmeta covers the vendor partition")
        report["camera"] = camera.catalog(args.camera)
        report["features"].append("camera_source")
    if args.video:
        if not own_key:
            raise ValueError("--video needs an own --key: the main vbmeta covers the vendor partition")
        report["video"] = video.catalog(args.video)
        report["features"].append("video_decoding")
    if args.composer:
        if not own_key:
            raise ValueError("--composer needs an own --key: the main vbmeta covers the vendor partition")
        report["composer"] = composer.catalog(args.composer)
        report["features"].append("resting_frame_signal")

    log("super: unpacking")
    metadata, images = unpack_super(args.source / "img" / "super.img", args.work)
    log(f"super: {len(images)} partitions")

    contexts = partition.merged_file_contexts(images, args.work, [PRODUCT_APPEND_CONTEXTS])
    log("health HAL: patching Cuttlefish's")
    health_hal = args.work / HEALTH_HAL
    patched, report["health_hal"] = health.patch(health.extract(images["vendor_a"], args.work).read_bytes())
    health_hal.write_bytes(patched)
    vendor = vendor_overlays(args, images)
    sizes: dict[str, int] = {}
    report["partitions"] = {}
    if args.wallpapers:
        wallpaper.catalog(args.wallpapers)                  # fail before any partition is rebuilt
    if args.overlays:
        report["overlays"] = rro.catalog(args.overlays)["files"]
        rro.check_targets(args.overlays, images, args.work)
    if args.apps:
        report["apps"] = apps.catalog(args.apps)["files"]
    if args.look:
        report["look"] = app_set.catalog(args.look)
        report["features"] += app_set.features(report["look"])
    report["removed_apps"] = sorted(e["package"] for name in cleanup.PARTITIONS.values() for e in cleanup.listed(name)
                                    if "package" in e)
    for name, apply in overlays(args, health_hal, modules, vendor).items():
        log(f"{name}: rebuilding")
        images[name], report["partitions"][name] = partition.rebuild(name, images[name], args.work, apply, contexts)
        log(f"{name}: {report['partitions'][name]['added']} paths added")
        sizes[name] = images[name].stat().st_size
    log("sepolicy: compiling as init does")
    compiled, beside, name = compile_policy(images, args.work)
    if own_key:                                             # the main vbmeta covers the partition it goes to
        log(f"{name}: rebuilding with the compiled policy")
        images[name], report["policy"] = partition.rebuild(
            name, images[name], args.work, lambda tree: sepolicy.put(tree, compiled, beside), contexts)
        report["policy"] |= {"partition": name, "sha256": sha256(compiled)}
        sizes[name] = images[name].stat().st_size
    report["agent"] = {"path": str(args.agent), "sha256": sha256(args.agent)}
    if args.ui_jar:
        report["ui_jar"] = {"path": str(args.ui_jar), "sha256": sha256(args.ui_jar)}

    out_img = args.out / "img"
    out_img.mkdir(parents=True, exist_ok=True)
    log("vbmeta_system: signing")
    avb.make_vbmeta(out_img / "vbmeta_system.img", args.key, vbmeta_system, [images[name] for name in SYSTEM_CHAIN])
    written = ["super.img", "vbmeta_system.img"]
    if own_key:
        log("own key: boot, init_boot, chained vbmeta images, main vbmeta")
        written += chain.sign(args.source / "img", out_img, args.key, images, args.work)

    log("super: lpmake")
    run(str(LPMAKE), *lp.lpmake_args(metadata, images, sizes, out_img / "super.img", sparse=True))

    own_files = {f"img/{name}" for name in written} | {"IMAGE.json", "bootconfig.txt", wallpaper.CATALOG}
    if modules is not None:
        own_files |= {"kernel", "vendor_ramdisk"}
    for path in sorted(args.source.rglob("*")):
        rel = path.relative_to(args.source)
        if path.is_file() and rel.as_posix() not in own_files:
            link_or_copy(path, args.out / rel)
    log("bootconfig: vbmeta digest of the chain")
    params = bootconfig.parse((args.source / "bootconfig.txt").read_text(encoding="utf-8"))
    report["vbmeta_boot"] = chain.boot_params(args.source / "img", out_img, args.work)
    params.update(report["vbmeta_boot"])
    (args.out / "bootconfig.txt").unlink(missing_ok=True)       # a link to the source's file otherwise
    (args.out / "bootconfig.txt").write_bytes(bootconfig.render(params))
    if args.wallpapers:
        report["wallpapers"] = wallpaper.publish_catalog(args.wallpapers, args.out)
    report["files"] = {name: sha256(out_img / name) for name in written}
    if modules is not None:
        report["kernel"]["modules"].update(modules.replaced)
    report["seconds"] = round(time.time() - started)
    (args.out / "IMAGE.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    shutil.rmtree(args.work, ignore_errors=True)
    log(f"done in {report['seconds']} s: {args.out}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
