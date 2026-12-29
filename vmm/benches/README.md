# Benchmarks

`criterion` benchmarks of hot paths: vCPU exit handling, virtqueues, capture (`docs/performance.md`).
A regression above 5 % blocks the change. One file per subsystem in `cases/`.

| Bench | What |
|---|---|
| `lvmp_decode` | Server-side decoding of LVMP requests: a batch of 10 touches, `vm.status` |

```
cd vmm
cargo bench -p luz-benches
```
