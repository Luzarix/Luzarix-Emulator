# 0050 — The service outlives its clients, a device may go with one of them (lea/1 1.9)

- Status: accepted
- Date: 2026-12-25

## Context

`luzd` is started by the first program that needs it: the Manager, `luzctl`, or an application with one of the client
libraries (ADR 0010). It was a child process of that program. On Windows a
program that wants to leave nothing behind ends its whole process tree (`taskkill /T`, a job object). Then the service
and all devices went with the program that happened to come first, the devices of other programs too, and Android lost
its power in the middle of its work.

An application whose devices are not to outlive it could only stop them itself, before its own end. Often it gets no
chance: it is ended by the program around it, or it crashes.

## Decision

- **`luzd --background`** starts the service as a program of its own, outside of the caller's job where the job allows
  that, and ends at once. The service then has no living parent, and nobody's tree contains it. All our clients start it
  this way. `luzd` without the word serves in the process that was started, for whoever watches it: a console, a test,
  a program that manages services.
- **`devices.start` gains `stop_with_client`** (absent = false). When the last connection of a client with that client's name
  has been gone for 15 s, the service shuts Android down as `devices.stop` does (90 s, then the virtual machine is ended);
  `device.state` names the client in `by`.
  - The name counts, not the connection: a client may have several, one of them may break, and an application that is
    started again within the time finds its devices running.
  - It counts for the running instance, also after a restart by the service (ADR 0046). The next `devices.start` decides
    anew; a device started without the member goes with nobody.
  - The service keeps it in memory. After a restart of the service itself such a device goes on until somebody stops it:
    a device that runs too long is better than one that is switched off by mistake.
- The default stays: a device goes on without its client. The Manager and `luzctl` do not ask for the member.

## Consequences

- A program is ended in any way it likes; no device of another program notices.
- A client that ends its children with a job object must not put the service or a device's processes into it: they belong to
  the service. It asks for `stop_with_client` instead.
- A service older than this one refuses `--background` as an unknown word. Client library and service come from one release,
  and none was made before.
- When the user signs out, Windows ends every program; the devices lose their power as before.
