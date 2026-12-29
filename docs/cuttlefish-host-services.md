# Cuttlefish host services

Every host-side service the Cuttlefish guest image expects, and what `luzvm` does instead (stage A1).
Sources: `cvd-host_package` of build 16968706, `device/google/cuttlefish` `android17-release`
(`host/libs/vm_manager/crosvm_manager.cpp`, `host/commands/assemble_cvd/bootconfig_args.cpp`), and the A1 boot spike
(`tests/spikes/a1-crosvm/`, `host/crosvm/README.md`).

"Blocks boot" means the spike saw `system_server` or init stop without it.

| Guest channel | Cuttlefish host service | Protocol | Blocks boot | Our plan | Stage |
|---|---|---|---|---|---|
| hvc0 kernel console | `kernel_log_monitor` | kernel log lines; boot events parsed | no | `luzvm` reads it: boot events, panic detection, `vm.boot_completed` | A4 |
| hvc1 serial console | `console_forwarder` | interactive shell (userdebug) | no | developer console through `luzctl console` | A4 |
| hvc2 serial logging | `logcat_receiver` | logcat text | no | device log file + diagnostic bundle | A4 |
| hvc3 keymaster, hvc11 keymint, hvc4 gatekeeper, hvc10 oemlock, hvc8 confirmationui | `secure_env` (+ `ms-tpm-20-ref`) | Cuttlefish transport messages | `oemlock` HAL crashes without it | phase A: guest variants `keymint.rust_nonsecure`, `gatekeeper.nonsecure`; host-backed KeyMint later (AOSP Rust `kmr` crates, Apache-2.0) — never claims hardware-backed attestation | A4 / B |
| hvc5 bluetooth | `rootcanal` / `netsim` | HCI | `com.android.bluetooth` crash loop (CPU) | phase A: the adapter is there and off on a new device, the HAL stays stopped (ADR 0014); emulated controller in phase D | A3 |
| hvc6 gnss, hvc7 location | `gnss_grpc_proxy` | NMEA / raw over console | no | `luz-hal-host/gnss` fed by `gnss.location.set` and route models | A5 |
| hvc9 uwb | `pica` | UCI | `uwb_hal` crash loop | disabled in the overlay | A3 |
| hvc12 nfc | `casimir` | NCI | no | disabled in the overlay | A3 |
| hvc13 | — (vacant in Cuttlefish) | `luzarix-agent-key` (board rev 3) | key line protocol | `luz-agent` | A3 |
| hvc14 / hvc15 MCU control / UART | MCU emulation (automotive) | — | — | sink | — |
| hvc16 Ti50 TPM | — | TPM FIFO | — | sink | — |
| hvc17 jcardsimulator | jcardsim (StrongBox) | APDU | no | `strongbox = none` | — |
| hvc18 sensors control, hvc19 sensors data | `sensors_simulator` | 8-byte header (command, response bit, size) + text (`list-sensors`, `name:v1:v2:v3\n`) | **yes** (`SystemSensorManager.nativeCreate`) | `luz-hal-host/sensors` with motion models; minimal server from A4 (spike stub: `sensors_stub.py`) | A4 / A5 |
| vsock 5555 (guest listens) | `adb_connector` / `socket_vsock_proxy` | adb | no | own ADB server port bridged to guest vsock (host-initiated vsock) | A4 |
| vsock 6600 (guest connects) | `tombstone_receiver` | tombstone stream | no | tombstones into the device folder + diagnostic bundle | A4 |
| vsock lights port (`androidboot.vsock_lights_port`) | lights server | lights events | **yes** (`ILights`, `StartLightsService`) | minimal server from A4 (spike stub: `vsock_stub.py`), LED state over LVMP later | A4 |
| vsock modem ports (`androidboot.modem_simulator_ports`) | `modem_simulator` | AT commands | `com.android.phone` ANR loop | port or reimplement (test SIM, SMS, calls, signal) — `modem.*` of LVMP | A5 |
| vsock camera / audio control ports | camera / audio servers | — | no | phase B4 | B4 |
| virtio-net + `wmediumd` / `mac80211_hwsim` | Wi-Fi medium | — | no | `androidboot.wifi_impl = virt_wifi` in phase A; hwsim later | A4 / B |
| display + input | `webRTC` / `webrtc_operator` | WebRTC | no | host 2D capture + Media Foundation → Go streamer; input over LVMP | A4 |
| — | `process_restarter`, `metrics`, `operator_proxy`, `control_env_proxy_server`, `echo_server` | — | no | not needed (`luzvm` lifecycle, LVMP) | — |
| — | `openwrt_control_server`, `vhal_proxy_server`, `automotive_vsock_proxy` | — | no | not needed (no OpenWrt AP VM, no automotive) | — |

Partitions and properties the guest also needs (found in the spike): `frp` partition (PersistentDataBlockService),
`androidboot.openthread_node_id` (threadnetwork HAL aborts without it), the vendor APEX selections
`androidboot.vendor.apex.*` (keymint, gatekeeper, secure_element, strongbox, composer, camera provider).

Licences: Cuttlefish host code and `secure_env` are Apache-2.0; `ms-tpm-20-ref` is BSD-2-Clause-like; `rootcanal`,
`netsim`, `pica`, `casimir` are Apache-2.0. Ports keep their notices.
