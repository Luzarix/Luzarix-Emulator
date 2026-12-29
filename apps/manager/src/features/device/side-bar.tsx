// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { ArrowLeft, Camera, Check, Circle, Gamepad2, Keyboard, PackagePlus, Power, Radio, RotateCw, Speaker, Square, Video, Volume1, Volume2, VolumeX } from "lucide-react";
import { api, errorMessage, type Device, type DeviceButton } from "@/shared/lib/ipc";
import { cn } from "@/shared/lib/cn";
import { useToast } from "@/shared/ui/toaster";
import { cameraLabel, webcamWaits } from "./camera";
import { panel } from "./panel-ipc";
import { StreamDialog } from "./stream-dialog";
import { streamLabel } from "./stream-state";
import { NO_AGENT } from "./transfer-reasons";
import type { CameraLink, Sound } from "./use-panel";
import { useStream } from "./use-stream";

type Icon = React.ComponentType<{ className?: string }>;

/**
 * Where the label of the button under the pointer goes. A tooltip would open over the screen, whose native surface
 * lies above the web view and hides it; the device window shows the label in its title bar.
 */
const Hint = React.createContext<(label: string | null) => void>(() => {});

export type Strip = "sound" | "camera" | "keys";

/** Width of the side bar, CSS pixels (the window keeps the device's proportions beside it). */
export const SIDE_BAR_WIDTH = 52;

const BUTTONS: { button: DeviceButton; icon: Icon; label: string }[][] = [
  [
    { button: "volume_up", icon: Volume2, label: "Volume up" },
    { button: "volume_down", icon: Volume1, label: "Volume down" },
  ],
  [
    { button: "back", icon: ArrowLeft, label: "Back · Esc, right click" },
    { button: "home", icon: Circle, label: "Home · middle click" },
    { button: "recents", icon: Square, label: "Recent apps" },
  ],
];

/**
 * The device's buttons along the right edge of its window, full height, as on the popular emulators.
 * No power key: the screen of a device in a window is kept on (the device runtime wakes it).
 */
export function SideBar({
  device,
  agent,
  onInstall,
  sound,
  camera,
  gamepad,
  keymapOn,
  strip,
  onStrip,
  onCover,
  onNote,
  onHint,
}: {
  device: Device;
  /** `false`: the image has no Luzarix agent (ADR 0047). */
  agent: boolean;
  onInstall: () => void;
  sound: Sound;
  camera: CameraLink;
  /** A gamepad of the computer is passed to the device. */
  gamepad: boolean;
  /** A key map is switched on. */
  keymapOn: boolean;
  /** The strip open below the screen, one at a time. */
  strip: Strip | null;
  onStrip: (strip: Strip) => void;
  /** A dialog is open over the window: the screen surface has to make room. */
  onCover: (covered: boolean) => void;
  onNote: (message: string) => void;
  onHint: (label: string | null) => void;
}) {
  const toast = useToast();
  const state = device.status.state;
  const running = state === "running";
  const [saved, setSaved] = React.useState(false);
  const stream = useStream(device.id);
  const [streamOpen, setStreamOpen] = React.useState(false);
  React.useEffect(() => onCover(streamOpen), [streamOpen, onCover]);
  // Hidden once the device said it cannot turn, until it starts again.
  const [rotates, setRotates] = React.useState(true);
  React.useEffect(() => {
    if (!running) setRotates(true);
  }, [running]);
  const rotate = () =>
    panel
      .rotate(device.id)
      .then((rotated) => {
        if (rotated === "unsupported") setRotates(false);
        if (rotated === "kept") onNote("This app does not turn");
      })
      .catch((cause) => toast(errorMessage(cause), "error"));
  const run = (action: () => Promise<unknown>, done?: () => void) =>
    action()
      .then(done)
      .catch((cause) => toast(errorMessage(cause), "error"));
  // A screenshot needs no message: the button answers with a check for a moment.
  const screenshot = () =>
    run(
      () => api.screenshot(device.id),
      () => {
        setSaved(true);
        window.setTimeout(() => setSaved(false), 1200);
      },
    );

  return (
    <Hint.Provider value={onHint}>
      <nav
        style={{ width: SIDE_BAR_WIDTH }}
        className="flex shrink-0 flex-col items-center gap-1 border-l border-white/[0.09] bg-[linear-gradient(180deg,var(--lx-surface-2),var(--lx-surface-1)_40%,var(--lx-canvas))] py-2 [@media(max-height:640px)]:gap-0"
      >
        {BUTTONS.map((group, index) => (
          <React.Fragment key={index}>
            {index > 0 && <Divider />}
            {group.map(({ button, icon, label }) => (
              <SideButton key={button} icon={icon} label={label} disabled={!running} onClick={() => run(() => api.pressButton(device.id, button))} />
            ))}
          </React.Fragment>
        ))}
        <Divider />
        {rotates && <SideButton icon={RotateCw} label="Rotate" disabled={!running} onClick={rotate} />}
        <SideButton
          icon={sound.state?.muted ? VolumeX : Speaker}
          label={sound.problem ?? (sound.state?.input === "microphone" ? "Sound · apps record the microphone" : "Sound")}
          pressed={strip === "sound"}
          marked={sound.state?.input === "microphone"}
          disabled={!running || !sound.state}
          onClick={() => onStrip("sound")}
        />
        <SideButton
          icon={Video}
          label={cameraLabel(camera.state, camera.unsupported)}
          pressed={strip === "camera"}
          marked={webcamWaits(camera.state)}
          disabled={!running || !camera.state}
          onClick={() => onStrip("camera")}
        />
        <SideButton
          icon={saved ? Check : Camera}
          label="Screenshot · Pictures / Luzarix Emulator"
          done={saved}
          disabled={!running}
          onClick={screenshot}
        />
        <SideButton
          icon={Keyboard}
          label={!agent ? NO_AGENT : keymapOn ? "Key map · on" : "Key map"}
          pressed={strip === "keys"}
          marked={keymapOn}
          disabled={!running || !agent}
          onClick={() => onStrip("keys")}
        />
        <SideButton icon={PackagePlus} label={agent ? "Install app… · or drop an APK or a file here" : NO_AGENT} disabled={!running || !agent} onClick={onInstall} />
        <SideButton
          icon={Radio}
          label={streamLabel(stream)}
          active={stream ? (stream.state === "live" ? "live" : "pending") : undefined}
          disabled={!running && !stream}
          onClick={() => (stream ? run(() => api.stopStream(stream.id)) : setStreamOpen(true))}
        />
        <StreamDialog device={device.id} open={streamOpen} onClose={() => setStreamOpen(false)} />
        <div className="mt-auto flex flex-col items-center gap-1">
          {gamepad && <Sign icon={Gamepad2} label="Gamepad connected: it plays in this window" />}
          <SideButton icon={Power} label="Turn off" danger disabled={state === "stopping" || state === "stopped"} onClick={() => run(() => api.stopDevice(device.id))} />
        </div>
      </nav>
    </Hint.Provider>
  );
}

/** Something that is on, without an action of its own. */
function Sign({ icon: Icon, label }: { icon: Icon; label: string }) {
  const hint = React.useContext(Hint);
  return (
    <span role="img" aria-label={label} onPointerEnter={() => hint(label)} onPointerLeave={() => hint(null)} className="grid size-9 place-items-center text-brand-300 [@media(max-height:640px)]:size-8 [@media(max-height:560px)]:size-7! [@media(max-height:460px)]:size-6!">
      <Icon className="size-[18px]" />
    </span>
  );
}

function Divider() {
  return <span className="my-1.5 h-px w-6 shrink-0 bg-white/[0.12] [@media(max-height:640px)]:my-0.5" />;
}

function SideButton({
  icon: Icon,
  label,
  onClick,
  disabled,
  danger,
  done,
  active,
  pressed,
  marked,
}: {
  icon: Icon;
  label: string;
  onClick: () => void;
  disabled?: boolean;
  danger?: boolean;
  /** The action just succeeded: a short green state instead of a message. */
  done?: boolean;
  /** Something the button started runs: `pending` while it sets up, `live` once it works. */
  active?: "pending" | "live";
  /** The strip the button opens is open. */
  pressed?: boolean;
  /** A dot: something the user switched on stays on. */
  marked?: boolean;
}) {
  const hint = React.useContext(Hint);
  // By the pointer or the keyboard; a label that changes while it is there is told again.
  const [over, setOver] = React.useState(false);
  React.useEffect(() => {
    if (!over) return;
    hint(label);
    return () => hint(null);
  }, [over, label, hint]);
  return (
    <button
      type="button"
      aria-label={label}
      // Not `disabled`: its label, shown on hover, says why.
      aria-disabled={disabled}
      onClick={disabled ? undefined : onClick}
      onPointerEnter={() => setOver(true)}
      onPointerLeave={() => setOver(false)}
      onFocus={(event) => setOver(event.currentTarget.matches(":focus-visible"))}
      onBlur={() => setOver(false)}
      className={cn(
        "relative grid size-9 shrink-0 cursor-pointer place-items-center [@media(max-height:640px)]:size-8 [@media(max-height:560px)]:size-7! [@media(max-height:460px)]:size-6! rounded-[11px] text-text-2 transition-[background,color,scale,box-shadow] duration-150 ease-lx focus-visible:shadow-glow focus-visible:outline-none",
        "hover:bg-white/[0.08] hover:text-foreground hover:shadow-[0_0_18px_-6px_rgba(91,140,255,.7)] active:scale-90 aria-disabled:cursor-default aria-disabled:opacity-35 aria-disabled:hover:bg-transparent aria-disabled:hover:shadow-none",
        pressed && "bg-brand-500/35 text-white shadow-[inset_0_0_0_1px_rgba(143,176,255,.6)] hover:bg-brand-500/45 hover:text-white",
        danger && "hover:bg-danger/15 hover:text-danger-text hover:shadow-[0_0_18px_-6px_rgba(255,92,107,.7)]",
        done && "bg-success/15 text-success shadow-[0_0_18px_-6px_rgba(46,216,167,.8)] hover:bg-success/15 hover:text-success",
        active === "pending" && "animate-pulse-soft bg-brand-500/15 text-brand-300",
        active === "live" && "bg-danger/15 text-danger shadow-[0_0_18px_-6px_rgba(255,92,107,.8)] hover:bg-danger/20 hover:text-danger",
      )}
    >
      <Icon className="size-[18px]" />
      {marked && <span className="absolute top-1 right-1 size-2 rounded-full bg-danger ring-2 ring-surface-1" />}
    </button>
  );
}
