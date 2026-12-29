# Code rules of the Emulator Manager

Desktop manager of Luzarix Emulator devices (Tauri 2 + React + Tailwind). Read `README.md` first; the repository's
rules are in [`../../docs/code-rules.md`](../../docs/code-rules.md).

- The Manager is a client of the `luzd` service (API `lea/1`, `../../docs/api.md`, ADR 0010 / 0011): never add a
  device library, launcher or supervisor here — a device feature goes into the service's API first, then here.
  Contracts used, never changed from this app: `../../docs/api.md`, `../../docs/lvmp.md` (input on the endpoint
  `device.endpoint` names), `../../docs/frames.md`.
- Public (Apache-2.0): no personal data, machine paths or links to private documents (ADR 0025). The brand files
  (icons, wallpaper previews) are `LicenseRef-Luzarix-Brand` (`../../TRADEMARKS.md`).
- Code, comments and UI strings in English; plain names (never `fix`, `universal`, `fast`, `super`, `new`, `v2`,
  `temp`); one concern per file, about 300 lines per file at most.
- Rust: `unsafe` only in `src-tauri/src/screen/windows/` (Win32 / D3D11), each block with a `// SAFETY:` comment.
- Web views must never be created from a synchronous command (the UI thread): on Windows they never load.
  Commands that create windows are `async`.
- A command that calls the service is `#[tauri::command(async)]`: a synchronous one runs on the UI thread, and the window
  stands still until the answer. Synchronous are only those of the screen (`screen.rs`, `keys.rs`) and of input, whose
  order counts. Calls of several threads share one connection and do not wait for each other (`ServiceLink`).
- Style: the design tokens of the Luzarix website (`src/shared/styles/app.css`), dark only.
- Checks: `npm run typecheck`; in `src-tauri`: `cargo test`, `cargo clippy --all-targets`. Build output: see
  `../../docs/building.md`.
