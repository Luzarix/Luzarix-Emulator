# Image pipeline

Download → verify SHA-256 → re-sign (`sign_target_files_apks`, `avbtool`) → overlay → `lpmake` / `img_from_target_files`
→ conformance check against `lvb/1`. Stage A3; runs in WSL2 Ubuntu on `C:`. Signing keys never live in this repository (`<dev root>/keys/`, ADR 0025).

## After the build: stability (step 6)

An image is released only after the stability check on Windows (ADR 0014): 30 minutes idle and 30 minutes
of the reference scenario on a throwaway device, no ANR, no framework or init service restart loop, no crash of a
system process:

```
python tests/stability/stability_check.py --image <image id> [--layer google-services] --report <image>/stability.json
```
