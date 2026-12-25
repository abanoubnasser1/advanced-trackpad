const $ = (s) => document.querySelector(s);
let hud = { accent: "#ffffff", tick: 0 }, audio, lastStep, lastTick;
const use = (c) => { hud = c.hud; $("#h").style.setProperty("--o", 1 - (hud.transparency || 0)); setLang(c.language); const own = hud.accent !== "#ffffff"; $("#h").style.setProperty("--a", hud.accent); $("#h").style.setProperty("--bar", own ? hud.accent : ""); };
function tick() {
  if (!hud.tick) return;
  audio ||= new AudioContext();
  const o = audio.createOscillator(), g = audio.createGain(), n = audio.currentTime;
  o.type = "triangle"; o.frequency.setValueAtTime(1900, n); o.frequency.exponentialRampToValueAtTime(500, n + 0.018);
  g.gain.setValueAtTime(hud.tick * 0.25, n); g.gain.exponentialRampToValueAtTime(0.0001, n + 0.025);
  o.connect(g).connect(audio.destination); o.start(n); o.stop(n + 0.03);
}
function show(h) {
  let ic, name, val = "", bar = null;
  if (h.kind === "level") {
    ic = h.control === "volume" && h.value < 0.005 ? "muted" : h.control; name = h.control === "app_volume" ? h.app.replace(/\.exe$/i, "") : t("c_" + h.control);
    val = Math.round(h.value * 100) + "%"; bar = h.value;
    const s = h.control + Math.round(h.value * 25); if (s !== lastStep) { lastStep = s; tick(); }
  } else if (h.kind === "step") {
    // Scrolling shows its own result; an overlay on every notch would only be in the way.
    ic = h.control; name = t(h.control === "tracks" ? (h.dir > 0 ? "s_next" : "s_previous") : h.control === "undo" ? (h.dir > 0 ? "s_redo" : "s_undo") : "c_" + h.control); val = h.control === "undo" || h.control === "tracks" ? "" : h.dir > 0 ? "+" : "−"; tick();
  } else if (h.kind === "toggle") { ic = { sound: h.on ? "volume" : "muted", mic: "mic_volume", pin: "pin" }[h.name]; name = t("t_" + h.name); val = t(h.on ? "on" : "off"); tick(); }
  else if (h.kind === "preview") { ic = "volume"; name = t("tab_overlay"); bar = 0.6; if (lastTick !== hud.tick) tick(); lastTick = hud.tick; }
  else { ic = "alert"; name = h.text; }
  $("#h").className = h.kind === "error" ? "err" : "";
  $("#i").innerHTML = icon(ic); $("#n span").textContent = name; $("#n b").textContent = val;
  $("#b").style.display = bar === null ? "none" : ""; if (bar !== null) $("#b i").style.transform = `scaleX(${bar})`;
}
backend.on("hud", show);
backend.on("config", use);
backend.call("snapshot").then((s) => { use(s.config); lastTick = hud.tick; });
