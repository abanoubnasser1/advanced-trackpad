// Talks to the Rust side. Opened in a plain browser (the website's demo, UI tests), it runs on made-up data instead.
const backend = (() => {
  const T = window.__TAURI__;
  if (T) return { call: T.core.invoke, on: (n, f) => T.event.listen(n, (e) => f(e.payload)), real: true };
  const slide = (control) => ({ type: "slide", control, speed: 1, invert: false });
  const defaults = {
    enabled: true, auto_update: true, language: "", tuning: { edge_mm: { left: 7, right: 7, top: 7, bottom: 7 }, corner_mm: 14, activate_mm: 2.5, double_tap_ms: 300, hold_ms: 550, freeze_pointer: true },
    hud: { show: true, position: "bottom", scale: 1, accent: "#ffffff", tick: 0, transparency: 0 }, profiles: [],
    bindings: { "edge.right": slide("volume"), "edge.left": slide("brightness"), "edge.top": slide("seek"), "edge.bottom": slide("tracks"), "edge.right+ctrl": slide("app_volume"),
      "corner.tr.double": { type: "tap", action: { do: "system", name: "mute" } } },
  };
  const config = structuredClone(defaults);
  config.language = "en";
  config.profiles.push({ name: "Photoshop", apps: ["Photoshop.exe"], paused: false, bindings: { "edge.right": slide("zoom"), "edge.left": slide("undo") } });
  const calls = { snapshot: () => ({ config, defaults, pad: { found: true, w: 151, h: 90 }, autostart: true, version: "1.0.0", update: { state: "current", version: "" } }), open_apps: () => ["chrome.exe", "Photoshop.exe", "Spotify.exe", "Code.exe"], pick_program: () => null, read_import: () => null, export_config: () => false, check_update: () => ({ state: "current", version: "" }) };
  const heard = {};
  return { call: async (n, a) => calls[n]?.(a), on: (n, f) => { (heard[n] ||= []).push(f); }, fire: (n, p) => (heard[n] || []).forEach((f) => f(p)), real: false };
})();
