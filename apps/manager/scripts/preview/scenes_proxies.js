// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
// Scenes of the list of proxies (ADR 0049) over the parts of `scenes.js`: the page with any number of them, its dialogs,
// and devices that connect through one. The addresses are those kept for examples (RFC 5737).
(() => {
  const { IMAGE, answers, overview, states, device, on, stays } = window.__parts;
  const more = (name, make) => (window.__scenes[name] = make);

  const MINUTE = 60_000;
  let count = 0;
  const idOf = (number) => `10000000-0000-4000-8000-${String(number).padStart(12, "0")}`;
  const proxy = (extra = {}) => {
    const number = ++count;
    return { id: idOf(number), kind: "socks5", host: `203.0.113.${number % 250}`, port: 1080, username: "customer", has_password: true, can_rotate: false, devices: [], ...extra };
  };
  const seen = (country, latency_ms, minutes, extra = {}) => ({ ok: true, checked_at_ms: Date.now() - minutes * MINUTE, latency_ms, exit_ip: `198.51.100.${latency_ms % 250}`, country, udp: true, ...extra });
  const HOME = { network: "AS64500 Example Networks", system: "linux" };
  const down = (error, minutes) => ({ ok: false, checked_at_ms: Date.now() - minutes * MINUTE, udp: false, error });

  const twelve = () => {
    count = 0;
    return [
      proxy({ name: "Berlin", last_check: seen("DE", 84, 4, { ...HOME, city: "Berlin", time_zone: "Europe/Berlin" }) }),
      proxy({ name: "Mobile Warsaw", can_rotate: true, last_check: seen("PL", 212, 12, { ...HOME, city: "Warsaw", time_zone: "Europe/Warsaw", network: "AS64501 Example Mobile", exit_lasts_s: 600 }) }),
      proxy({ kind: "http", port: 8080, last_check: seen("US", 146, 90, { ...HOME, city: "Ashburn", time_zone: "America/New_York", network: "AS64502 Example Hosting", system: "windows", udp: false }) }),
      proxy({ name: "Backup of the regression run for the long release name", last_check: down("wrong user or password", 3) }),
      proxy({ host: "gateway.proxy.example", port: 20001, last_check: seen("GB", 61, 1500, { ...HOME, city: "Manchester", time_zone: "Europe/London" }) }),
      proxy({ name: "From the old computer", problem: "Its password was sealed on another computer: enter it again.", last_check: seen("FR", 90, 9000) }),
      proxy({ kind: "socks4", username: undefined, has_password: false }),
      proxy({ name: "Netherlands 2", last_check: seen("NL", 39, 4, { ...HOME, city: "Amsterdam", time_zone: "Europe/Amsterdam", system: "windows" }) }),
      proxy({ kind: "http", port: 3128, last_check: down("no answer in 8 seconds", 45) }),
      proxy({ name: "Tokyo", last_check: seen("JP", 318, 200, { ...HOME, city: "Tokyo", time_zone: "Asia/Tokyo", network: "AS64503 Example Residential Networks of Eastern Asia", exit_lasts_s: 0 }) }),
      proxy({ host: "resi.proxy.example", port: 9000, last_check: seen(undefined, 175, 8, { exit_ip: undefined }) }),
      proxy({ name: "Spare" }),
    ];
  };
  const thousand = () => {
    count = 0;
    const countries = ["DE", "US", "GB", "PL", "NL", "FR", "JP", "BR"];
    return Array.from({ length: 1000 }, (_, index) => proxy({ host: `10.20.${index >> 8}.${index & 255}`, last_check: index % 9 === 0 ? down("no answer in 8 seconds", 5) : index % 7 === 0 ? undefined : seen(countries[index % 8], 30 + ((index * 37) % 400), 5, { ...HOME, system: index % 3 ? "linux" : "windows" }) }));
  };

  /** The first devices of the usual scene, some of them behind a proxy. */
  const behind = (list) => {
    const devices = states();
    const give = (index, number) => (devices[index].network = { ...devices[index].network, proxy_id: list[number]?.id });
    if (list.length === 1) give(0, 0);
    if (list.length >= 12) {
      give(0, 0);
      give(1, 0);
      give(2, 0);
      give(3, 3);
      give(4, 1);
      devices[5].network = { mode: "wifi", proxy: "socks5://192.0.2.44:1080" };
    }
    return devices;
  };

  /** The service with this list: it can be added to, checked, changed and emptied. */
  const scene = (make, extra = {}) => {
    const all = make();
    const view = overview(behind(all), [IMAGE]);
    const find = (id) => all.find((item) => item.id === id);
    const soon = (value) => new Promise((done) => window.setTimeout(() => done(value), 250));
    const answersOf = {
      proxies_list: () => structuredClone(all),
      proxies_import: ({ lines }) => {
        const result = { added: [], skipped: [] };
        lines.text.split("\n").forEach((text, index) => {
          const line = text.trim();
          if (!line || line.startsWith("#")) return;
          const parts = /^(?:(http|socks5|socks4):\/\/)?(?:([^:@]+):([^@]+)@)?([^:@\s]+):(\d+)(?::([^:]+):(.+))?$/.exec(line);
          if (!parts) return void result.skipped.push({ line: index + 1, reason: line.startsWith("https:") ? "a proxy sold as HTTPS is written http://" : "a port is missing: write host:port" });
          const old = all.find((item) => item.host === parts[4] && item.port === Number(parts[5]));
          if (old) return void result.skipped.push({ line: index + 1, reason: "it is in the list already", listed: old.id });
          const user = parts[2] ?? parts[6];
          const made = proxy({ kind: parts[1] ?? lines.kind, host: parts[4], port: Number(parts[5]), username: user, has_password: user !== undefined });
          all.push(made);
          result.added.push(structuredClone(made));
        });
        return result;
      },
      proxies_check: ({ proxy: id }) => {
        const item = find(id);
        const result = item.last_check?.ok === false ? { ...item.last_check, checked_at_ms: Date.now() } : seen("DE", 97, 0, { ...HOME, city: "Hamburg", time_zone: "Europe/Berlin", udp: item.kind === "socks5" });
        item.last_check = result;
        return soon(result);
      },
      proxies_check_url: ({ url }) => soon(url.includes("192.0.2.66") ? down("wrong user or password", 0) : seen("FI", 97, 0, { ...HOME, city: "Helsinki", time_zone: "Europe/Helsinki", udp: url.startsWith("socks5"), system: url.startsWith("http:") ? "windows" : "linux" })),
      proxies_rotate: ({ proxy: id }) => soon((find(id).last_check = seen("PL", 230, 0))),
      proxies_update: ({ change }) => soon(Object.assign(find(change.proxy), change.name === undefined ? {} : { name: change.name || undefined })),
      proxies_delete: ({ proxy: id }) => soon(void all.splice(all.indexOf(find(id)), 1)),
      update_device_config: () => soon(null),
    };
    return { answers: answers(view, { ...answersOf, ...extra }) };
  };

  more("proxies_none", () => scene(() => []));
  more("proxies_one", () => scene(() => twelve().slice(0, 1)));
  more("proxies", () => scene(twelve));
  more("proxies_thousand", () => scene(thousand));
  // Checks that do not end: how far a run of them is.
  let answered = 0;
  more("proxies_checking", () => scene(twelve, { proxies_check: () => (++answered > 4 ? stays() : { ok: true, checked_at_ms: Date.now(), latency_ms: 91, exit_ip: "198.51.100.91", country: "DE", udp: true }) }));
  const OWN = { luz_config: "1.1", name: "Phone 1", profile: "testing", image: { id: IMAGE.id }, network: { mode: "wifi", proxy: "socks5://customer:secret@192.0.2.44:1080" } };
  more("proxies_own", () => scene(twelve, { get_device_config: { state: "stopped", creator: "luzarix-manager", config: OWN }, device_video: null }));
  more("proxies_listed", () => scene(twelve, { get_device_config: { state: "running", creator: "luzarix-manager", config: { ...OWN, luz_config: "1.4", network: { mode: "wifi", proxy_id: idOf(1) } } }, device_video: null }));
  more("proxies_refused", () => {
    const made = scene(twelve, { start_device: () => Promise.reject({ kind: "not_found", message: "No such proxy", detail: "config.network.proxy_id" }) });
    made.answers.overview().devices.unshift(device("Phone 7", "stopped", { network: { mode: "wifi", proxy_id: idOf(99) } }), on("Phone 8", { network: { mode: "mobile", country: "US", operator: "310260", generation: "5g", proxy_id: idOf(3) } }));
    return made;
  });
})();
