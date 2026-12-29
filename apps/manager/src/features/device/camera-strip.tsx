// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { errorMessage } from "@/shared/lib/ipc";
import { plain } from "@/shared/lib/words";
import { CheckBox } from "@/shared/ui/choice-cards";
import { Select } from "@/shared/ui/field";
import { selectedSource } from "./camera";
import { cameraIpc, type CameraChoice, type CameraSource, type CameraState, type Webcam } from "./camera-ipc";
import { CloseStrip, StripFrame } from "./strip";
import type { CameraLink } from "./use-panel";

interface StripProps {
  device: string;
  onClose: () => void;
  onError: (message: string) => void;
}

/** What the device's cameras show. A strip below the screen, as the sound's one. */
export function CameraStrip({ camera, ...props }: StripProps & { camera: CameraLink }) {
  if (!camera.state) return null;
  return <Controls {...props} state={camera.state} update={camera.update} />;
}

/** The webcams of the computer, asked when the strip opens; `null` while asked. */
function useWebcams(device: string, onError: (message: string) => void): Webcam[] | null {
  const [webcams, setWebcams] = React.useState<Webcam[] | null>(null);
  React.useEffect(() => {
    let stopped = false;
    cameraIpc
      .webcams(device)
      .then((answer) => !stopped && setWebcams(answer.webcams))
      .catch((cause) => {
        if (stopped) return;
        setWebcams([]);
        onError(errorMessage(cause));
      });
    return () => {
      stopped = true;
    };
  }, [device, onError]);
  return webcams;
}

function Controls({ device, state, update, onClose, onError }: StripProps & { state: CameraState; update: (state: CameraState) => void }) {
  const webcams = useWebcams(device, onError);
  const [picked, setPicked] = React.useState<string | null>(null);
  // The chosen video's path, for "Repeat"; the device only tells its name.
  const [video, setVideo] = React.useState<{ path: string; repeat: boolean } | null>(null);
  const apply = (source: CameraSource, choice?: CameraChoice) =>
    cameraIpc.setSource(device, source, choice).then(update).catch((cause) => onError(errorMessage(cause)));
  const showVideo = (path: string, repeat: boolean) => {
    setVideo({ path, repeat });
    void apply("video", { path, repeat });
  };
  const choose = async (value: string) => {
    if (value === "test_picture") return apply("test_picture");
    if (value.startsWith("webcam:")) {
      const id = value.slice("webcam:".length);
      setPicked(id);
      return apply("webcam", { webcam: id });
    }
    const isVideo = value.endsWith("video");
    const path = await cameraIpc.pickFile(isVideo);
    if (!path) return;
    if (isVideo) return showVideo(path, video?.repeat ?? true);
    await apply("image", { path });
  };

  return (
    <StripFrame>
      <div className="flex items-center gap-2">
        <span className="shrink-0 text-text-2">Cameras show</span>
        <span className="min-w-0 flex-1">
          <Select aria-label="Cameras show" className="h-9 text-[13px]" value={selectedSource(state, webcams ?? [], picked)} onChange={(event) => void choose(event.target.value)}>
            <Sources state={state} webcams={webcams} />
          </Select>
        </span>
        {state.source === "video" && video && (
          <label className="flex min-h-8 shrink-0 cursor-pointer items-center gap-2">
            <CheckBox checked={video.repeat} onChange={(event) => showVideo(video.path, event.target.checked)} />
            Repeat
          </label>
        )}
        <CloseStrip onClose={onClose} />
      </div>
      {state.name && <p title={state.name} className="truncate text-[12px] text-text-2">{state.name}</p>}
      {state.problem && <p className="pr-2 pb-0.5 text-[12px] text-warning first-letter:uppercase">{plain(state.problem)}</p>}
    </StripFrame>
  );
}

/** A file source that is set shows the file; choosing another one has an entry of its own. */
function Sources({ state, webcams }: { state: CameraState; webcams: Webcam[] | null }) {
  const listed = webcams?.some((webcam) => webcam.name === state.name);
  return (
    <>
      <option value="test_picture">Test picture</option>
      {state.source === "webcam" && !listed && <option value="webcam">Webcam: {state.name}</option>}
      {webcams?.map((webcam) => (
        <option key={webcam.id} value={`webcam:${webcam.id}`}>
          Webcam: {webcam.name}
        </option>
      ))}
      {!webcams && <option disabled>Looking for webcams…</option>}
      {webcams?.length === 0 && <option disabled>No webcam found</option>}
      {state.source === "image" && <option value="image">Picture</option>}
      <option value={state.source === "image" ? "another image" : "image"}>{state.source === "image" ? "Another picture…" : "Picture…"}</option>
      {state.source === "video" && <option value="video">Video</option>}
      <option value={state.source === "video" ? "another video" : "video"}>{state.source === "video" ? "Another video…" : "Video…"}</option>
    </>
  );
}
