// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { api, type Device } from "@/shared/lib/ipc";

/**
 * The screen area of the device window: the whole space left of the side bar, the picture fitted in it
 * (the window keeps the device's proportions, so it fills it exactly). The native screen is attached once
 * Android is up and placed over this box in physical pixels; until its first frame the box shows
 * `children` (the start).
 */
export function ScreenHost({
  device,
  live,
  turns,
  covered,
  children,
}: {
  device: Device;
  live: boolean;
  /** Quarter turns of Android's picture: odd ones swap the sides of what is shown. */
  turns: number;
  /** A dialog needs the room of the native screen. */
  covered: boolean;
  children: React.ReactNode;
}) {
  const area = React.useRef<HTMLDivElement>(null);
  const box = React.useRef<HTMLDivElement>(null);
  const [size, setSize] = React.useState({ width: 0, height: 0, area: "" });
  const attached = React.useRef(false);
  const { width: panelWidth, height: panelHeight } = device.profile;
  const [deviceWidth, deviceHeight] = turns % 2 ? [panelHeight, panelWidth] : [panelWidth, panelHeight];
  const running = device.status.state === "running";

  React.useLayoutEffect(() => {
    const element = area.current;
    if (!element) return;
    const fit = () => {
      const { width, height } = element.getBoundingClientRect();
      const scale = Math.min(width / deviceWidth, height / deviceHeight);
      // `area`: the screen also moves when only the room around it changes (the transfer strip, the drop frame).
      const size = { width: Math.round(deviceWidth * scale), height: Math.round(deviceHeight * scale) };
      setSize({ ...size, area: `${width}x${height}` });
    };
    fit();
    const observer = new ResizeObserver(fit);
    observer.observe(element);
    return () => observer.disconnect();
  }, [deviceWidth, deviceHeight]);

  const bounds = React.useCallback(() => {
    const rect = box.current?.getBoundingClientRect();
    if (!rect) return null;
    const ratio = window.devicePixelRatio || 1;
    const shown = covered ? 0 : ratio;
    return {
      x: Math.round(rect.left * ratio),
      y: Math.round(rect.top * ratio),
      width: Math.round(rect.width * shown),
      height: Math.round(rect.height * shown),
    };
  }, [covered]);

  // The screen is attached while Android runs (the start shows its own progress instead of the boot
  // animation); a refused attach (control channel not up yet) is tried again.
  React.useEffect(() => {
    if (!running || size.width === 0) return;
    let cancelled = false;
    let timer = 0;
    const attach = () => {
      const rect = bounds();
      if (!rect || cancelled) return;
      api
        .screenAttach(device.id, rect)
        .then(() => {
          attached.current = true;
        })
        .catch(() => {
          timer = window.setTimeout(attach, 500);
        });
    };
    attach();
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [running, size.width, device.id, bounds]);

  React.useEffect(() => {
    if (running || !attached.current) return;
    attached.current = false;
    void api.screenDetach(device.id);
  }, [running, device.id]);

  React.useLayoutEffect(() => {
    const rect = bounds();
    if (rect && attached.current) void api.screenBounds(device.id, rect);
  }, [size, device.id, bounds]);

  React.useEffect(() => () => void api.screenDetach(device.id), [device.id]);

  return (
    <div ref={area} className="relative grid min-h-0 min-w-0 flex-1 place-items-center bg-black">
      <div ref={box} style={{ width: size.width, height: size.height }} className="relative overflow-hidden">
        {!(live && running) && children}
      </div>
    </div>
  );
}
