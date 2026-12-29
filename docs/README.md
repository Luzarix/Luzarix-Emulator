# Documentation

## Using the emulator

| Document | What |
|---|---|
| [Command line](../luzctl/README.md) | Every command of `luzctl` |
| [Python](../clients/python/README.md) · [TypeScript](../clients/typescript/README.md) | The client libraries |
| [Device configuration](config.md) | What a device can be made of: profile, screen, graphics, network, devices |
| [Screen stream](stream.md) · [Video](video.md) | The screen and sound of a device over WebRTC; videos in apps |
| [Diagnostics](diagnostics.md) | Logs, traces and the diagnostic file of a device |
| [Performance](performance.md) | Measurements, targets and how they are taken |
| [Security](../SECURITY.md) | What is protected, and how to report a vulnerability |

## Contracts

Programs rely on these. Each has a version of its own and changes only with a written decision.

| Contract | Document | Schema |
|---|---|---|
| The service's API `lea/1` | [api.md](api.md) | [api.schema.json](api.schema.json) |
| Control protocol of a device, LVMP | [lvmp.md](lvmp.md) | [lvmp.schema.json](lvmp.schema.json) |
| Device configuration `luz-config` | [config.md](config.md) | [config.schema.json](config.schema.json) |
| Virtual board `lvb/1` | [board.md](board.md) | [lvb.schema.json](lvb.schema.json) |
| Runtime packs, images and the catalog | [packs.md](packs.md) | [pack](pack.schema.json), [catalog](catalog.schema.json) |
| Recipes of images | [recipe.md](recipe.md) | [recipe.schema.json](recipe.schema.json) |
| Snapshots | [snapshot.md](snapshot.md) | [snapshot.schema.json](snapshot.schema.json) |
| Frames in shared memory `lfr/1` | [frames.md](frames.md) | |

## Working on the emulator

| Document | What |
|---|---|
| [Building](building.md) | Tools, folders, building every part from source |
| [Contributing](../CONTRIBUTING.md) · [Code rules](code-rules.md) | How to propose a change, and what it keeps to |
| [Decisions](adr/README.md) | Why things are the way they are |
| [Conflicts](conflicts.md) | Known conflicts between parts, each with its test |
| [Host services of Cuttlefish](cuttlefish-host-services.md) | What the images expect from the computer |
| [Reports](reports) | Early measurements |
| [Third-party parts](third-party.md) | Components and their licences |
| [Releasing](releasing.md) | For maintainers: how a release is made |
