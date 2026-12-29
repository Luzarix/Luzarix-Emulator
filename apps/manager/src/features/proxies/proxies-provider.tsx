// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
import * as React from "react";
import { errorMessage, events, type CommandError } from "@/shared/lib/ipc";
import { useToast } from "@/shared/ui/toaster";
import { keepService, keptService } from "./check-service";
import { CheckQueue, NO_CHECKS, type CheckProgress } from "./check-queue";
import { onProxiesChanged, proxiesIpc, type Proxy, type ProxyCheck } from "./proxies-ipc";
import { keepSame } from "./proxy-list";
import { rotatedText, titleOf } from "./proxy-view";

export interface Proxies {
  /** The service has the list (ADR 0049); `false` with an older one and until it answered. */
  supported: boolean;
  list: readonly Proxy[];
  error: string | null;
  find: (id: string | undefined) => Proxy | undefined;
  reload: () => Promise<void>;
  checks: CheckProgress;
  check: (ids: readonly string[]) => void;
  stopChecks: () => void;
  /** Those whose exit address is being changed. */
  rotating: ReadonlySet<string>;
  rotate: (proxy: Proxy) => void;
  /** Tells the exit address in every check (`check-service.ts`). */
  service: string;
  chooseService: (service: string) => void;
  /** Asks for the page "Proxies", with this in its search. */
  open: (search?: string) => void;
  asked: { search: string } | null;
}

const Context = React.createContext<Proxies | null>(null);

export function useProxies(): Proxies {
  const proxies = React.useContext(Context);
  if (!proxies) throw new Error("No ProxiesProvider");
  return proxies;
}

/** Many changes in a row ask for the list this seldom. */
const PAUSE_MS = 400;

/** The list as the service has it, asked for again when it says that something changed. */
function useList() {
  const [list, setList] = React.useState<Proxy[] | null>(null);
  const [error, setError] = React.useState<string | null>(null);
  const running = React.useRef<Promise<void> | null>(null);
  const again = React.useRef(false);

  const reload = React.useCallback((): Promise<void> => {
    if (running.current) {
      again.current = true;
      return running.current;
    }
    const work = async () => {
      do {
        if (again.current) await new Promise((done) => window.setTimeout(done, PAUSE_MS));
        again.current = false;
        try {
          const next = await proxiesIpc.list();
          setList((current) => next && keepSame(current ?? [], next));
          setError(null);
        } catch (cause) {
          setError(errorMessage(cause));
        }
      } while (again.current);
    };
    running.current = work().finally(() => (running.current = null));
    return running.current;
  }, []);

  React.useEffect(() => {
    void reload();
    const unlisten = [onProxiesChanged(() => void reload()), events.serviceConnected(() => void reload())];
    return () => unlisten.forEach((promise) => void promise.then((stop) => stop()));
  }, [reload]);

  /** What a check found is shown at once, before the list comes again. */
  const checked = React.useCallback((id: string, last_check: ProxyCheck) => {
    setList((current) => current && current.map((proxy) => (proxy.id === id ? { ...proxy, last_check } : proxy)));
  }, []);
  return { list, error, reload, checked };
}

/** The service of the checks. Work under way reads it from `current`, so that a choice holds from the next check on. */
function useService() {
  const [service, setService] = React.useState(() => keptService(window.localStorage));
  const current = React.useRef(service);
  const chooseService = React.useCallback((chosen: string) => {
    current.current = chosen;
    setService(chosen);
    keepService(window.localStorage, chosen);
  }, []);
  return { service, current, chooseService };
}

/** Checks that go on whatever page is open. */
function useChecks(service: React.RefObject<string>, checked: (id: string, result: ProxyCheck) => void) {
  const toast = useToast();
  const [checks, setChecks] = React.useState<CheckProgress>(NO_CHECKS);
  const queue = React.useMemo(() => {
    const made: CheckQueue = new CheckQueue(async (id) => {
      try {
        checked(id, await proxiesIpc.check(id, service.current));
      } catch (cause) {
        // Deleted meanwhile. Anything else is no answer about this proxy, and the next one would meet it too.
        if ((cause as CommandError | null)?.kind === "not_found") return;
        made.stop();
        toast(errorMessage(cause), "error");
      }
    }, setChecks);
    return made;
  }, [service, checked, toast]);
  return { checks, queue };
}

function useRotation(service: React.RefObject<string>, checked: (id: string, result: ProxyCheck) => void) {
  const toast = useToast();
  const [rotating, setRotating] = React.useState<ReadonlySet<string>>(new Set());
  const rotate = React.useCallback(
    async (proxy: Proxy) => {
      setRotating((all) => new Set(all).add(proxy.id));
      try {
        const result = await proxiesIpc.rotate(proxy.id, service.current);
        checked(proxy.id, result);
        toast(`${titleOf(proxy)}: ${rotatedText(proxy.last_check, result)}`, result.ok ? "info" : "error");
      } catch (cause) {
        toast(`${titleOf(proxy)}: ${errorMessage(cause)}`, "error");
      } finally {
        setRotating((all) => new Set([...all].filter((id) => id !== proxy.id)));
      }
    },
    [service, checked, toast],
  );
  return { rotating, rotate };
}

const NONE: readonly Proxy[] = [];

/** The list of proxies for every page of the manager: the page of its own, the choice for a device, the cards. */
export function ProxiesProvider({ children }: { children: React.ReactNode }) {
  const { list, error, reload, checked } = useList();
  const { service, current, chooseService } = useService();
  const { checks, queue } = useChecks(current, checked);
  const { rotating, rotate } = useRotation(current, checked);
  const [asked, setAsked] = React.useState<{ search: string } | null>(null);
  const byId = React.useMemo(() => new Map(list?.map((proxy) => [proxy.id, proxy])), [list]);

  const value = React.useMemo<Proxies>(
    () => ({
      supported: list !== null,
      list: list ?? NONE,
      error,
      find: (id) => (id === undefined ? undefined : byId.get(id)),
      reload,
      checks,
      check: (ids) => queue.add(ids),
      stopChecks: () => queue.stop(),
      rotating,
      rotate: (proxy) => void rotate(proxy),
      service,
      chooseService,
      open: (search = "") => setAsked({ search }),
      asked,
    }),
    [list, error, byId, reload, checks, queue, rotating, rotate, service, chooseService, asked],
  );
  return <Context.Provider value={value}>{children}</Context.Provider>;
}
