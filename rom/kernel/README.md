# Guest kernel

The image's kernel and all its modules, built from source (ADR 0009: no limits on the kernel). The sources are the
revisions of the source image's own kernel build, so the build reproduces that kernel; only the configuration
differs (`luzarix.fragment`).

| File | What |
|---|---|
| `sources.json` | pinned revisions: `kernel/common`, `common-modules/virtual-device`, `external/virtio-media`, one clang, one Rust, `clang-tools` (bindgen), kernel `build-tools` (pahole) |
| `fetch_sources.py` | downloads them as gitiles archives (~1.5 GB) where the network is |
| `luzarix.fragment` | what differs from GKI: `CONFIG_HYPERV=y` (Hyper-V enlightenments on WHPX), signed modules, release suffix `-luzarix` |
| `patches/` | our changes to the source (GPL-2.0-only), applied once by the build: `virt_wifi` takes its network name as a module parameter `ssid`; `virtio_gpu` waits up to 60 s, not 5, for a host that starts its renderer; `virtio_snd` reports an xrun when the whole buffer was played between two looks, instead of waiting for ever |
| `build_kernel.sh` | builds `bzImage` and every module in WSL; configuration = the source kernel's IKCONFIG + the virtual device fragments + `luzarix.fragment` |

No Kleaf: the build is plain Kbuild with the pinned toolchains (Kleaf's checkout is tens of GB). The WSL distribution
needs `libelf-dev libdw-dev zlib1g-dev libssl-dev libzstd-dev` for the kernel's host tools.

```
python rom/kernel/fetch_sources.py ARCHIVES
bash rom/kernel/build_kernel.sh ARCHIVES SOURCE_IMAGE/kernel OUT [WORK]
python3 rom/pipeline/build_image.py ... --kernel OUT
```

`build_image.py --kernel` (`pipeline/luzrom/kernel.py`) puts the kernel and each module into the image in place of the
same-name module of the source: in the vendor ramdisk, `system_dlkm` and `vendor_dlkm`. The image keeps its module
lists; the step checks that the build has every listed module with the same dependencies first. Modules are signed
with the build's own key, so the image must be signed with an own AVB key too (the dlkm vbmeta images change).
