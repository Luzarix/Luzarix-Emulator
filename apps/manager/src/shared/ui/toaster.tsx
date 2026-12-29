// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { CircleAlert, CircleCheck } from "lucide-react";
import { plain } from "@/shared/lib/words";
import { cn } from "@/shared/lib/cn";

interface Toast {
  id: number;
  tone: "info" | "error";
  message: string;
  action?: ToastAction;
}

/** Something a message offers to do. */
export interface ToastAction {
  label: string;
  run: () => void;
}

const ToastContext = React.createContext<(message: string, tone?: Toast["tone"], action?: ToastAction) => void>(() => {});

/** Short messages in the corner of the window; they leave by themselves, one with an action later. */
export function Toaster({ children }: { children: React.ReactNode }) {
  const [toasts, setToasts] = React.useState<Toast[]>([]);
  const next = React.useRef(1);
  const show = React.useCallback((message: string, tone: Toast["tone"] = "info", action?: ToastAction) => {
    const id = next.current++;
    setToasts((list) => [...list.slice(-3), { id, tone, message: plain(message), action }]);
    window.setTimeout(() => setToasts((list) => list.filter((toast) => toast.id !== id)), action ? 15000 : tone === "error" ? 6000 : 3500);
  }, []);
  return (
    <ToastContext.Provider value={show}>
      {children}
      <div className="pointer-events-none fixed right-4 bottom-[calc(1rem+var(--lx-lift,0px))] z-[60] flex w-[min(380px,90vw)] flex-col gap-2" aria-live="polite">
        {toasts.map((toast) => (
          <div
            key={toast.id}
            className={cn(
              "lx-float pointer-events-auto flex animate-rise items-start gap-3 rounded-[16px] px-4 py-3 text-[13px] leading-snug",
              toast.tone === "error" && "border-danger/45",
            )}
          >
            {toast.tone === "error" ? (
              <CircleAlert className="mt-px size-4 shrink-0 text-danger" />
            ) : (
              <CircleCheck className="mt-px size-4 shrink-0 text-success" />
            )}
            <span className="min-w-0 break-words whitespace-pre-line">
              {toast.message}
              {toast.action && (
                <button
                  type="button"
                  className="-mb-1 block min-h-8 cursor-pointer rounded-[8px] font-medium text-brand-300 hover:text-brand-200 focus-visible:shadow-glow focus-visible:outline-none"
                  onClick={() => {
                    setToasts((list) => list.filter((item) => item.id !== toast.id));
                    toast.action?.run();
                  }}
                >
                  {toast.action.label}
                </button>
              )}
            </span>
          </div>
        ))}
      </div>
    </ToastContext.Provider>
  );
}

/** A window with its own place for messages (the device window) takes them there instead of the corner. */
export const ToastTarget = ToastContext.Provider;

export function useToast() {
  return React.useContext(ToastContext);
}
