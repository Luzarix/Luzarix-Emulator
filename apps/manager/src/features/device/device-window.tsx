// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { Mic, Video } from "lucide-react";
import { cn } from "@/shared/lib/cn";
import { api, events } from "@/shared/lib/ipc";
import { plain } from "@/shared/lib/words";
import { Alert } from "@/shared/ui/alert";
import { Logo } from "@/shared/ui/logo";
import { Status } from "@/shared/ui/status";
import { TitleBar } from "@/shared/ui/title-bar";
import { ToastTarget } from "@/shared/ui/toaster";
import { Working } from "@/shared/ui/working";
import { BootScreen } from "./boot-screen";
import { webcamInUse } from "./camera";
import { CameraStrip } from "./camera-strip";
import { ScreenHost } from "./screen-host";
import { SIDE_BAR_WIDTH, SideBar, type Strip } from "./side-bar";
import { SoundStrip } from "./sound-strip";
import { TransferBar } from "./transfer-bar";
import { useDevice } from "./use-device";
import { useDrop } from "./use-drop";
import { useGamepad } from "./use-gamepad";
import { useDeviceHas } from "./use-device-has";
import { usePanel } from "./use-panel";
import { useTransfers } from "./use-transfers";
import { TitleMenu } from "./title-menu";
import { useSleep } from "../saved/use-sleep";
import { DiagnosisDialog } from "../diagnosis/diagnosis-dialog";
import { KeymapEditor } from "../keymap/keymap-editor";
import { KeymapStrip } from "../keymap/keymap-strip";
import { useKeymapPanel } from "../keymap/use-keymap-panel";

/** Height of the device window's title bar, CSS pixels. */
const TITLE_HEIGHT = 36;

/**
 * The window of one device, laid out as on the popular emulators: the title bar on top, the screen
 * filling the rest edge to edge, the side bar with the device's buttons on the right. The window keeps the
 * device's proportions while resized; it closes by itself when the device stops.
 */
export function DeviceWindow({ id }: { id: string }) {
  const { device, error, stats, agent } = useDevice(id);
  const loaded = device !== null;
  const transfers = useTransfers(id, device?.status.state === "running", agent);
  const hovering = useDrop(transfers.add);
  const { turns, sound, camera } = usePanel(id, device?.status.state === "running");
  const [strip, setStrip] = React.useState<Strip | null>(null);
  const closeStrip = React.useCallback(() => setStrip(null), []);
  const [covered, setCovered] = React.useState(false);
  // The title's menu and its dialog need the room of the native screen too.
  const [menu, setMenu] = React.useState(false);
  const [diagnosing, setDiagnosing] = React.useState(false);
  const [hint, setHint] = React.useState<string | null>(null);
  const { note } = transfers;
  const running = device?.status.state === "running";
  const hasGamepad = useDeviceHas(id, "gamepad", running) === true;
  const mapped = React.useRef<readonly string[]>([]);
  const recorded = sound.state?.input === "microphone" && sound.state.recording;
  const filmed = webcamInUse(camera.state);
  const [width, height] = device ? [device.profile.width, device.profile.height] : [1, 1];
  const aspect = turns % 2 ? height / width : width / height;
  const failed = React.useCallback((message: string) => note(message, "error"), [note]);
  const keys = useKeymapPanel({ id, running, open: strip === "keys", aspect, mapped, onError: failed });
  const gamepad = useGamepad(id, hasGamepad, mapped, keys.buttons);
  const sleep = useSleep(id, note);

  React.useEffect(() => {
    if (loaded) void api.deviceFrame(id, { top: TITLE_HEIGHT, right: SIDE_BAR_WIDTH });
  }, [id, loaded, turns]);

  // Notices of the device go into the strip: the screen surface would cover a message in the corner.
  React.useEffect(() => {
    const listening = events.deviceNotice((notice) => notice.id === id && note(notice.message, notice.tone ?? "error"));
    return () => void listening.then((stop) => stop());
  }, [id, note]);

  return (
    <div className="flex h-full flex-col bg-ink">
      <TitleBar maximizable={false} height={TITLE_HEIGHT} className="border-b border-white/[0.09] bg-[linear-gradient(180deg,var(--lx-surface-3),var(--lx-surface-2))]">
        <Logo className="size-[18px] rounded-[5px]" />
        {hint ? (
          <span className="truncate text-[12px] text-text-2">{plain(hint)}</span>
        ) : (
          <>
            {device ? (
              <TitleMenu name={device.name} onOpen={setMenu} onDiagnose={() => setDiagnosing(true)} sleep={running ? sleep : undefined} />
            ) : (
              <span className="truncate text-[13px] font-medium">Device</span>
            )}
            {/* What uses the person's microphone or camera matters more than that the device runs. */}
            {device && !(running && (recorded || filmed)) && <Status state={device.status.state} />}
          </>
        )}
        {recorded && (
          <span title="Microphone in use" aria-label="Microphone in use" className="inline-flex min-w-0 items-center gap-1 text-[12px] font-medium text-danger-text">
            <Mic className="size-3.5 shrink-0" />
            {/* Both at once: the bar has no room for more than the two names. */}
            <span className="truncate">{filmed ? "Microphone" : "Microphone in use"}</span>
          </span>
        )}
        {filmed && (
          <span title="Webcam in use" aria-label="Webcam in use" className="inline-flex min-w-0 items-center gap-1 text-[12px] font-medium text-danger-text">
            <Video className="size-3.5 shrink-0" />
            <span className="truncate">{recorded ? "Webcam" : "Webcam in use"}</span>
          </span>
        )}
      </TitleBar>
      {device ? (
        <main className="flex min-h-0 flex-1">
          <h1 className="sr-only">{device.name}</h1>
          <div className="relative flex min-h-0 min-w-0 flex-1 flex-col">
            {/* While files hang over the window the screen steps back and leaves a frame around it. */}
            <div className={cn("flex min-h-0 flex-1", hovering && "bg-brand-400 p-[5px]")}>
              <ScreenHost device={device} live={Boolean(stats?.live)} turns={turns} covered={covered || menu || diagnosing || keys.editing !== null}>
                <BootScreen device={device} />
              </ScreenHost>
            </div>
            {strip === "sound" && <SoundStrip device={id} sound={sound} onClose={closeStrip} onError={failed} />}
            {strip === "camera" && <CameraStrip device={id} camera={camera} onClose={closeStrip} onError={failed} />}
            {strip === "keys" && (
              <KeymapStrip
                app={keys.front.app}
                unknown={keys.front.problem}
                map={keys.kept.map}
                broken={keys.kept.problem}
                on={keys.on}
                noGamepad={!hasGamepad}
                onSwitch={keys.setOn}
                onEdit={keys.edit}
                onClose={closeStrip}
              />
            )}
            <TransferBar hovering={hovering} active={transfers.active} notes={transfers.notes} onCancel={transfers.cancel} />
            {keys.editing && (
              <KeymapEditor device={id} app={keys.editing} map={keys.kept.map} broken={keys.kept.problem} aspect={aspect} onClose={keys.closeEditor} />
            )}
          </div>
          {/* The side bar's messages go into the strip under the screen, as the transfers' ones. */}
          <ToastTarget value={note}>
            <SideBar
              device={device}
              agent={agent}
              onInstall={transfers.pick}
              sound={sound}
              camera={camera}
              gamepad={gamepad}
              keymapOn={keys.on}
              strip={strip}
              onStrip={(next) => setStrip((open) => (open === next ? null : next))}
              onCover={setCovered}
              onNote={note}
              onHint={setHint}
            />
          </ToastTarget>
        </main>
      ) : (
        <div className="m-auto max-w-[80%]">{error ? <Alert tone="danger">{error}</Alert> : <Working>Loading…</Working>}</div>
      )}
      {device && diagnosing && <DiagnosisDialog device={{ id, name: device.name, running }} onClose={() => setDiagnosing(false)} />}
    </div>
  );
}
