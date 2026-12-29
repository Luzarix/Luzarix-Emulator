# Fuzz targets

`cargo-fuzz` package (own workspace, nightly toolchain): one target per virtio device parser and per LVMP method
group — every byte that comes from the guest or over LVMP is untrusted.

| Target | What |
|---|---|
| `lvmp_request` | Any bytes on an LVMP connection: `decode_request` never panics, both outcomes encode back to JSON |

Build all targets: `powershell -NoProfile -File ci/check.ps1 -Fuzz`. CI (`check.yml`, job `fuzz`) runs every
target for 60 s on Linux.

Local run on Windows: the AddressSanitizer runtime `clang_rt.asan_dynamic-x86_64.dll` of the MSVC tools must be
on `PATH`, and the corpus goes to `C:` (M: is FAT32):

```
$env:PATH = "C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Tools\MSVC\<version>\bin\Hostx64\x64;$env:PATH"
cd vmm/fuzz
cargo +nightly fuzz run lvmp_request $devRoot/fuzz/lvmp_request -- -max_total_time=60
```
