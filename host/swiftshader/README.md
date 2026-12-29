# SwiftShader — the Vulkan library of the `host-cpu` graphics mode

In the `host-cpu` mode gfxstream renders with [SwiftShader](https://swiftshader.googlesource.com/SwiftShader)'s Vulkan
on the host's processor (ADR 0018); the runtime pack carries it in `lib64/vulkan/`. ADR 0019 replaces the library of a
Chrome for Testing download by this build.

- Source: SwiftShader master commit `8c473a111d30c193683b93600b6f571940800d08` (2026-12-17, pinned in `build.ps1`),
  Apache-2.0. Its JIT is the LLVM 10 of its own `third_party/llvm-10.0` (the CMake default on x86_64; LLVM 16 is
  chosen there only for loongarch64), so no git submodule is fetched.
- Build: `./build.ps1 -Source <checkout> -Build <build folder> -Out <output>` — MSVC, CMake and Ninja of the Visual
  Studio build tools, target `vk_swiftshader` only (no tests, benchmarks, examples or debugger). The checkout is 1.4 GB,
  the build folder several GB; tens of minutes on 3 cores.
- Device memory is page aligned (`SWIFTSHADER_DEVICE_MEMORY_ALLOCATION_ALIGNMENT=4096`, `page-aligned.cmake`, only on
  SwiftShader's own libraries): gfxstream maps device memory into the VM by pages, and with SwiftShader's default of
  256 bytes every mapping failed ("vkMapMemory failed, cannot map memory to a page-size aligned host virtual
  address", black screen; 2026-12-19). AOSP's host build sets the same define (`src/Android.bp`).
- File names inside the library are relative to the checkout (`/d1trimfile`): no folder of the building computer.
- Output: `vk_swiftshader.dll`, `vk_swiftshader_icd.json`, `licenses/` (SwiftShader, LLVM 10: Apache-2.0 WITH
  LLVM-exception, marl: Apache-2.0, SPIRV-Tools: Apache-2.0, SPIRV-Headers: MIT, astc-encoder: Apache-2.0) and
  `swiftshader.json` (commit, CMake options, defines, compiler, SHA-256 of the files) — `build_pack.py --swiftshader <output>`
  requires that stamp.
