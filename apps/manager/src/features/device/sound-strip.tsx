// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { Volume2, VolumeX } from "lucide-react";
import { errorMessage } from "@/shared/lib/ipc";
import { CheckBox } from "@/shared/ui/choice-cards";
import { Select } from "@/shared/ui/field";
import { panel, type SoundSource, type SoundState } from "./panel-ipc";
import { CloseStrip, Slider, StripButton, StripFrame } from "./strip";
import { throttled } from "./throttle";
import type { Sound } from "./use-panel";

/** The slider sends at most ten times a second. */
const SEND_EVERY_MS = 100;

/**
 * The device's volume on this computer and what its apps record. A strip below the screen, as the transfers' one:
 * the screen surface lies above the web view and would cover a floating panel.
 */
export function SoundStrip({ device, sound, onClose, onError }: { device: string; sound: Sound; onClose: () => void; onError: (message: string) => void }) {
  if (!sound.state) return null;
  return <Controls device={device} state={sound.state} update={sound.update} onClose={onClose} onError={onError} />;
}

function Controls({ device, state, update, onClose, onError }: { device: string; state: SoundState; update: (state: SoundState) => void; onClose: () => void; onError: (message: string) => void }) {
  // While the slider moves, it shows its own value, not the one on its way back from the device.
  const [dragged, setDragged] = React.useState<number | null>(null);
  // The chosen file's path, for "Repeat"; the device only tells its name.
  const [file, setFile] = React.useState<{ path: string; repeat: boolean } | null>(null);
  const apply = React.useCallback(
    (change: Promise<SoundState>) => change.then(update).catch((cause) => onError(errorMessage(cause))),
    [update, onError],
  );
  const applied = React.useRef(apply);
  applied.current = apply;
  const send = React.useMemo(() => throttled((volume: number) => void applied.current(panel.soundOutput(device, { volume })), SEND_EVERY_MS), [device]);

  const record = async (path: string, repeat: boolean) => {
    setFile({ path, repeat });
    await apply(panel.soundInput(device, "file", path, repeat));
  };
  // "choose": another file while one is set.
  const choose = async (source: SoundSource | "choose") => {
    if (source === "silence" || source === "microphone") return apply(panel.soundInput(device, source));
    const path = await panel.pickWav();
    if (path) await record(path, file?.repeat ?? false);
  };

  return (
    <StripFrame>
      <div className="flex items-center gap-2">
        <StripButton label={state.muted ? "Unmute" : "Mute"} className="-ml-2" onClick={() => void apply(panel.soundOutput(device, { muted: !state.muted }))}>
          {state.muted ? <VolumeX /> : <Volume2 />}
        </StripButton>
        <Slider
          aria-label="Volume"
          title="Volume on this computer"
          min={0}
          max={100}
          value={dragged ?? state.volume}
          onChange={(event) => {
            const volume = Number(event.target.value);
            setDragged(volume);
            send(volume);
          }}
          onPointerUp={() => window.setTimeout(() => setDragged(null), 4 * SEND_EVERY_MS)}
          onKeyUp={() => window.setTimeout(() => setDragged(null), 4 * SEND_EVERY_MS)}
        />
        <span className="w-7 text-right text-text-2 tabular-nums">{dragged ?? state.volume}</span>
        <CloseStrip onClose={onClose} />
      </div>
      <div className="flex items-center gap-2 pr-2 pb-1">
        <span className="shrink-0 text-text-2">Apps record</span>
        <span className="min-w-0 flex-1">
          <Select aria-label="Apps record" className="h-9 text-[13px]" value={state.input} onChange={(event) => void choose(event.target.value as SoundSource | "choose")}>
            <option value="silence">Silence</option>
            <option value="microphone">This computer&apos;s microphone</option>
            {state.input === "file" && <option value="file">{state.input_file ?? "A WAV file"}</option>}
            <option value={state.input === "file" ? "choose" : "file"}>{state.input === "file" ? "Another WAV file…" : "A WAV file…"}</option>
          </Select>
        </span>
        {state.input === "file" && file && (
          <label className="flex min-h-8 shrink-0 cursor-pointer items-center gap-2 pr-2">
            <CheckBox checked={file.repeat} onChange={(event) => void record(file.path, event.target.checked)} />
            Repeat
          </label>
        )}
      </div>
    </StripFrame>
  );
}
