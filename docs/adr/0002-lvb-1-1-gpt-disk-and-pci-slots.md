# 0002 — lvb 1.1: GPT OS disk and fixed PCI slots

- Status: accepted
- Date: 2026-11-30

## Context

lvb 1.0 described one virtio-blk disk per role. The A1 boot spike of the Cuttlefish image (build 16968706) showed
that first-stage init finds partitions only by GPT name under `/dev/block/by-name/`, through `androidboot.boot_devices`
(the PCI path of the disk), that `vbmeta*` and `frp` partitions are required, and that the vendor sepolicy pins the
virtio-gpu PCI slot (2).

## Decision

Additive minor version **lvb 1.1**:

- disk entries get `gpt_disk` (group into one GPT disk, list order) and `slotted` (`_a` suffix);
- new roles `vbmeta_system`, `vbmeta_vendor_dlkm`, `vbmeta_system_dlkm`, `boot`, `init_boot`, `vendor_boot`, `frp`;
- devices get an optional `pci_slot` (1–31);
- `androidboot.boot_devices` is derived from the first GPT disk's PCI address (rule outside the schema).

Example boards move to `lvb: "1.1"`, data `revision: 2`. The reference implementation of the disk layout is
`rom/pipeline/luzrom/cuttlefish_disk.py` (used by the spike); `luz-disk` builds the same layout as a composite disk.

## Consequences

- Images declare `lvb.minor_min = 1` in their pack manifest.
- `luz-board` computes PCI addresses with the fixed slots first, then the rest in board order.
