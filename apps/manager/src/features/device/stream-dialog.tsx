// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { api, errorMessage, type CommandError, type StreamDraft } from "@/shared/lib/ipc";
import { Alert } from "@/shared/ui/alert";
import { Button } from "@/shared/ui/button";
import { Dialog } from "@/shared/ui/dialog";
import { Field, Input, Select } from "@/shared/ui/field";
import { SwitchRow } from "@/shared/ui/switch";
import { codecChoices, codecHint, usableCodec, type CodecChoice } from "./codec";
import { NO_SOUND } from "./stream-state";
import { useDeviceHas } from "./use-device-has";

/** The last address, frame rate and bitrate (never the token) are offered again next time. */
const REMEMBERED = "luzarix.stream";
const FPS = [15, 30, 60];
const BITRATES = [1500, 2500, 4000, 6000, 8000];

interface Remembered {
  url: string;
  fps: number;
  bitrate_kbps: number;
  sound: boolean;
  codec: CodecChoice;
}

function remembered(): Remembered {
  const fallback = { url: "", fps: 30, bitrate_kbps: 4000, sound: false, codec: "h264" as CodecChoice };
  try {
    return { ...fallback, ...JSON.parse(window.localStorage.getItem(REMEMBERED) ?? "{}") };
  } catch {
    return fallback;
  }
}

function remember(value: Remembered) {
  try {
    window.localStorage.setItem(REMEMBERED, JSON.stringify(value));
  } catch {
    // A convenience only.
  }
}

/** What this computer can send a screen as (`host.check`), asked while the dialog is open. */
function useEncodable(open: boolean): string[] | null {
  const [encodable, setEncodable] = React.useState<string[] | null>(null);
  React.useEffect(() => {
    if (open) api.hostCheck().then((check) => setEncodable(check.encoders?.map((item) => item.codec) ?? null), () => setEncodable(null));
  }, [open]);
  return encodable;
}

/** Asks where to send the device's screen (a WHIP server) and starts the stream. */
export function StreamDialog({ device, open, onClose }: { device: string; open: boolean; onClose: () => void }) {
  const [draft, setDraft] = React.useState<Remembered>(remembered);
  const [token, setToken] = React.useState("");
  const [error, setError] = React.useState<string | null>(null);
  const [busy, setBusy] = React.useState(false);
  // What the service said when it refused the sound.
  const [refused, setRefused] = React.useState<string | null>(null);
  // And about the video format.
  const [unencodable, setUnencodable] = React.useState<string | null>(null);
  const has = useDeviceHas(device, "sound", open);
  const soundless = has === false ? NO_SOUND : refused;
  const encodable = useEncodable(open);
  const codec = usableCodec(draft.codec, encodable);

  React.useEffect(() => {
    if (!open) return;
    setDraft(remembered());
    setToken("");
    setError(null);
    setRefused(null);
    setUnencodable(null);
  }, [open]);

  const start = async () => {
    const request: StreamDraft = { url: draft.url.trim(), fps: draft.fps, bitrate_kbps: draft.bitrate_kbps };
    if (token.trim()) request.token = token.trim();
    if (draft.sound && !soundless) request.sound = true;
    // H.264 is what a service takes without a word, also an older one.
    if (codec !== "h264") request.codec = codec;
    setBusy(true);
    try {
      await api.startStream(device, request);
      remember({ ...draft, url: request.url });
      onClose();
    } catch (cause) {
      const detail = (cause as CommandError | null)?.detail;
      if (detail === "sound") setRefused(errorMessage(cause));
      else if (detail === "codec") setUnencodable(errorMessage(cause));
      else setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(value) => !value && onClose()}
      title="Stream the screen"
      description="Sends the device's screen as video to a WHIP server (MediaMTX, Janus, a cloud ingest); any WebRTC player then shows it. The stream ends when you stop it, when the device stops or when the manager closes."
      className="w-[min(480px,92vw)]"
      notice={error && <Alert tone="danger">{error}</Alert>}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button onClick={start} disabled={busy || !/^https?:\/\/.+/.test(draft.url.trim())}>
            Start stream
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-4">
        <Field label="WHIP address" hint="For example http://127.0.0.1:8889/phone1/whip">
          <Input
            value={draft.url}
            autoFocus
            placeholder="http://…/whip"
            onChange={(event) => setDraft({ ...draft, url: event.target.value })}
            onKeyDown={(event) => event.key === "Enter" && start()}
          />
        </Field>
        <Field label="Token" hint="Only if the server asks for one; it is not saved">
          <Input type="password" value={token} autoComplete="off" onChange={(event) => setToken(event.target.value)} />
        </Field>
        <div className="grid grid-cols-2 gap-3">
          <Field label="Frames per second">
            <Select value={draft.fps} onChange={(event) => setDraft({ ...draft, fps: Number(event.target.value) })}>
              {FPS.map((fps) => (
                <option key={fps} value={fps}>
                  {fps}
                </option>
              ))}
            </Select>
          </Field>
          <Field label="Bitrate">
            <Select value={draft.bitrate_kbps} onChange={(event) => setDraft({ ...draft, bitrate_kbps: Number(event.target.value) })}>
              {BITRATES.map((kbps) => (
                <option key={kbps} value={kbps}>
                  {(kbps / 1000).toLocaleString("en-US")} Mbit/s
                </option>
              ))}
            </Select>
          </Field>
        </div>
        <Field label="Video format" hint={unencodable ?? codecHint(codec)}>
          <Select
            value={codec}
            onChange={(event) => {
              setUnencodable(null);
              setDraft({ ...draft, codec: event.target.value as CodecChoice });
            }}
          >
            {codecChoices(encodable).map((item) => (
              <option key={item.value} value={item.value} disabled={item.disabled}>
                {item.label}
              </option>
            ))}
          </Select>
        </Field>
        <SwitchRow
          label="With sound"
          hint={soundless ?? "What the device plays goes with the picture."}
          checked={draft.sound && !soundless}
          disabled={soundless !== null}
          onChange={(sound) => setDraft({ ...draft, sound })}
        />
      </div>
    </Dialog>
  );
}
