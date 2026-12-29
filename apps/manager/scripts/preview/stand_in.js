// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Development only: answers the interface in Tauri's place (`take_pictures.py` puts it into the page before the
// program's own code). The scene (`scenes*.js`; `__sceneName` names it) gives the data; a command without an answer is written to the console.
(() => {
  // As newer web views do; what takes the answer for something else fails here too.
  for (const name of ["scrollIntoView", "scrollTo", "scrollBy"]) {
    const scroll = Element.prototype[name];
    Element.prototype[name] = function (...where) {
      scroll.apply(this, where);
      return Promise.resolve();
    };
  }

  const callbacks = new Map();
  const listeners = new Map();
  let next = 1;

  const transformCallback = (callback, once) => {
    const id = next++;
    callbacks.set(id, (data) => {
      if (once) callbacks.delete(id);
      callback?.(data);
    });
    return id;
  };
  const emit = (event, payload) => {
    for (const [id, listener] of listeners) if (listener.event === event) callbacks.get(listener.handler)?.({ event, id, payload });
  };

  const plugins = {
    "plugin:event|listen": ({ event, handler }) => {
      const id = next++;
      listeners.set(id, { event, handler });
      return id;
    },
    "plugin:event|unlisten": ({ eventId }) => void listeners.delete(eventId),
  };

  const invoke = async (command, args = {}) => {
    if (command in plugins) return plugins[command](args);
    if (command.startsWith("plugin:")) return null;
    const answer = window.__scene.answers[command];
    if (answer === undefined) {
      console.warn(`stand-in: no answer to ${command}`);
      return null;
    }
    return typeof answer === "function" ? answer(args, { emit, scene: window.__scene }) : structuredClone(answer);
  };

  window.__scene = window.__scenes[window.__sceneName ?? "states"]();
  const label = window.__scene.window ?? "main";
  window.__TAURI_INTERNALS__ = {
    metadata: { currentWindow: { label }, currentWebview: { windowLabel: label, label } },
    plugins: { path: { sep: "\\", delimiter: ";" } },
    transformCallback,
    unregisterCallback: (id) => callbacks.delete(id),
    convertFileSrc: (path) => path,
    invoke,
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: (_event, id) => listeners.delete(id) };
  /** For the driver: a device's state changes as the service would tell it. */
  window.__emit = emit;
})();
