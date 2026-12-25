const $ = (s, r = document) => r.querySelector(s);
const esc = (s) => String(s ?? "").replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const EDGES = ["left", "right", "top", "bottom"], CORNERS = ["tl", "tr", "bl", "br"];
const CONTROLS = ["volume", "app_volume", "mic_volume", "brightness", "window_opacity", "scroll_v", "scroll_h", "zoom", "seek", "tabs", "desktops", "undo", "tracks", "custom", "none"];
const BUILTIN = {
  g_media: ["mute", "mic_mute", "play_pause", "next", "previous"],
  g_windows: ["task_view", "show_desktop", "snap_left", "snap_right", "maximize", "minimize", "close_window", "always_on_top", "desktop_new", "desktop_close", "desktop_left", "desktop_right"],
  g_edit: ["middle_click", "back", "forward", "new_tab", "close_tab", "reopen_tab", "next_tab", "previous_tab", "copy", "paste", "undo", "redo"],
  g_system: ["screenshot", "clipboard", "emoji", "search", "explorer", "settings", "quick_settings", "notifications", "lock", "display_off", "sleep", "toggle_app"],
};
const MODS = ["", "ctrl", "alt", "shift", "ctrl+alt", "ctrl+shift"];
const modName = (m) => m.split("+").map((x) => x[0].toUpperCase() + x.slice(1)).join(" + ");

let S, cfg, tab = "gestures", sel = "edge.right", profile = -1, layer = "";
const key = () => sel + (layer ? `+${layer}` : "");
const own = () => (profile < 0 ? cfg.bindings : cfg.profiles[profile].bindings);
const get = (k) => own()[k] ?? cfg.bindings[k];
const isEdge = (k) => k.startsWith("edge.");

let saving;
function save() {
  clearTimeout(saving);
  saving = setTimeout(() => backend.call("set_config", { config: cfg }).catch((e) => toast(t("failed") + e)), 150);
}
function put(b) {
  if (b) own()[key()] = b; else delete own()[key()];
  save(); render();
}
let toastTimer;
function toast(m) { const e = $("#toast"); e.textContent = m; e.classList.add("on"); clearTimeout(toastTimer); toastTimer = setTimeout(() => e.classList.remove("on"), 3200); }

const prettyKeys = (k) => k.split("+").map((x) => x[0]?.toUpperCase() + x.slice(1)).join(" + ");
function actionName(a) {
  if (!a || a.do === "none") return "";
  if (a.do === "system") return t("s_" + a.name);
  if (a.do === "keys") return a.keys ? prettyKeys(a.keys) : "";
  if (a.do === "open") return a.target.split(/[\\/]/).filter(Boolean).pop() || t("a_open");
  if (a.do === "text") return a.text.slice(0, 18) || t("a_text");
  return t("a_" + a.do);
}
function bindingName(b) {
  if (!b || b.type === "off") return "";
  if (b.type === "slide") return t("c_" + b.control);
  if (b.type === "slide_actions") return [...new Set([actionName(b.forward), actionName(b.backward)])].filter(Boolean).join(" / ") || t("c_custom");
  return actionName(b.action);
}
const withLayer = (k) => k + (layer ? `+${layer}` : "");

/* ---------- Gestures ---------- */
function gestures() {
  const edge = (e) => {
    const b = get(withLayer("edge." + e)), n = bindingName(b);
    return `<button class="edge ${e} ${n ? "" : "none"}" data-sel="edge.${e}" aria-pressed="${sel === "edge." + e}" aria-label="${t(e)}: ${esc(n || t("c_none"))}">${n ? icon(b.type === "slide" ? b.control : "custom") : ""}<span>${esc(n || t("c_none"))}</span></button>`;
  };
  const corner = (c) => {
    const set = ["tap", "double", "hold"].map((k) => bindingName(get(withLayer(`corner.${c}.${k}`)))).filter(Boolean);
    return `<button class="corner ${c} ${set.length ? "" : "none"}" data-sel="corner.${c}" aria-pressed="${sel.startsWith("corner." + c)}" aria-label="${t(c)}: ${esc(set.join(", ") || t("c_none"))}"><span>${set.map(esc).join("<br>")}</span></button>`;
  };
  const multi = (n) => `<div class="mg"><h3>${t("fingers" + n)}</h3><div>${["tap", "left", "right", "up", "down"].map((d) => {
    const k = d === "tap" ? `tap.${n}` : `swipe.${n}.${d}`, name = bindingName(get(withLayer(k))), what = t(d === "tap" ? "tap" : "swipe_" + d);
    return `<button data-sel="${k}" class="${name ? "set" : ""}" aria-pressed="${sel === k}" aria-label="${t("fingers" + n)}, ${what}${name ? ": " + esc(name) : ""}" title="${what}${name ? ": " + esc(name) : ""}">${icon(d)}</button>`;
  }).join("")}</div></div>`;
  const paused = profile >= 0 && cfg.profiles[profile].paused;
  return `<div class="gest"><section class="stage">
    <div class="bar"><button class="chip" data-prof="-1" aria-pressed="${profile < 0}">${t("all_apps")}</button>
      ${cfg.profiles.map((p, i) => `<button class="chip" data-prof="${i}" aria-pressed="${profile === i}">${esc(p.name)}</button>`).join("")}
      <button class="chip" data-go="addapp">+ ${t("add_app")}</button>${profile >= 0 ? `<button class="chip" data-go="editapp">${t("edit_app")}</button>` : ""}
      <span class="spring"></span><span class="held"><span class="dim">${t("held")}</span><span class="seg" dir="ltr">${MODS.map((m) => `<button data-layer="${m}" aria-pressed="${layer === m}">${m ? modName(m) : t("nothing_held")}</button>`).join("")}</span></span></div>
    <div class="padwrap"><div class="pad" id="pad" style="--ar:${S.pad.found ? S.pad.w / S.pad.h : 1.67}">${EDGES.map(edge).join("")}${CORNERS.map(corner).join("")}<div class="hint" dir="auto">${t(S.pad.found ? "hint" : "nopad_why")}</div></div></div>
    <div class="multi">${[3, 4, 5].map(multi).join("")}</div></section>
    <aside class="insp" data-glass="34,70,9">${paused ? `<p>${t("prof_paused")}</p>` : inspector()}</aside></div>`;
}
function inspector() {
  const parts = sel.split("."), k = key(), b = get(k), v = ["edge.left", "edge.right"].includes(sel);
  let title, sub = "";
  if (isEdge(sel)) { title = t(parts[1]); sub = t(v ? "slide_hint_v" : "slide_hint_h"); }
  else if (parts[0] === "corner") title = t(parts[1]);
  else { title = t("fingers" + parts[1]); sub = t(parts[0] === "tap" ? "tap" : "swipe_" + parts[2]); }
  let h = `<header><div><h2>${title}</h2><small>${sub}</small></div></header>`;
  if (parts[0] === "corner") h += `<div class="seg">${["tap", "double", "hold"].map((x) => `<button data-sel="corner.${parts[1]}.${x}" aria-pressed="${parts[2] === x}">${t(x)}</button>`).join("")}</div>`;
  if (layer) h += `<p class="note">${t("layer_note", { k: modName(layer) })}${layer === "shift" && isEdge(sel) ? " " + t("shift_note") : ""}</p>`;
  if (profile >= 0) h += own()[k] ? `<button class="btn" data-go="inherit">${t("reset_inherit")}</button>` : `<p class="note">${t("inherited")}</p>`;
  if (isEdge(sel)) {
    const cur = !b || b.type === "off" ? "none" : b.type === "slide_actions" ? "custom" : b.control;
    h += `<div class="grid">${CONTROLS.map((c) => `<button class="opt" data-control="${c}" aria-pressed="${c === cur}">${icon(c)}${t("c_" + c)}</button>`).join("")}</div>`;
    if (cur === "custom") h += `<div class="field"><h3>${t(v ? "fwd_v" : "fwd_h")}</h3>${action(b.forward, "forward")}</div><div class="field"><h3>${t(v ? "back_v" : "back_h")}</h3>${action(b.backward, "backward")}</div>
      ${range("step", b.step_mm, 3, 60, 1, "step_mm", (x) => x + " mm")}${toggle("once", b.once, "once")}`;
    else if (cur !== "none") h += range("speed", b.speed, 0.25, 4, 0.25, "speed", (x) => x + "×") + toggle("invert", b.invert, "invert");
  } else {
    if (/^(tap|swipe)\.[34]/.test(sel)) h += `<div class="note">${t("win_conflict")}<br><button class="btn" style="margin-top:8px" data-link="touchpad">${t("open_win")}</button></div>`;
    h += `<div class="field"><h3>${t("does")}</h3>${action(b?.type === "tap" ? b.action : { do: "none" }, "action")}</div>`;
    if (b?.type === "tap" && b.action.do !== "none") h += `<button class="btn" data-go="try">${t("try")}</button>`;
  }
  return h;
}
const range = (label, v, min, max, step, path, f) => `<label class="field"><span class="row"><span>${t(label)}</span><output class="dim">${f(v)}</output></span><input type="range" min="${min}" max="${max}" step="${step}" value="${v}" data-bind="${path}" data-unit="${f("#")}"></label>`;
const toggle = (label, v, path) => `<div class="row"><span>${t(label)}</span><button class="switch" role="switch" aria-checked="${!!v}" aria-label="${t(label)}" data-flip="${path}"></button></div>`;

/* One action. `path` says where it sits in the binding: action, forward, action.steps.2 … */
function action(a, path, inMacro) {
  const kinds = ["none", "system", "keys", "open", "text", "command", ...(inMacro ? ["wait"] : ["macro"])];
  let h = `<div class="act"><select data-kind="${path}" aria-label="${t("does")}">${kinds.map((k) => `<option value="${k}" ${a.do === k ? "selected" : ""}>${t("a_" + k)}</option>`).join("")}</select>`;
  const inp = (f, ph) => `<input type="text" dir="ltr" data-text="${path}.${f}" value="${esc(a[f])}" placeholder="${ph}" aria-label="${ph}">`;
  if (a.do === "system") h += `<select data-text="${path}.name" aria-label="${t("a_system")}">${Object.entries(BUILTIN).map(([g, l]) => `<optgroup label="${t(g)}">${l.map((n) => `<option value="${n}" ${a.name === n ? "selected" : ""}>${t("s_" + n)}</option>`).join("")}</optgroup>`).join("")}</select>`;
  if (a.do === "keys") h += `<button class="rec" data-rec="${path}.keys">${a.keys ? prettyKeys(a.keys) : t("rec")}</button><div class="row"><span>${t("add_win")}</span><button class="switch" role="switch" aria-label="${t("add_win")}" aria-checked="${/(^|\+)win(\+|$)/.test(a.keys)}" data-win="${path}.keys"></button></div>`;
  if (a.do === "open") h += `<div class="inline">${inp("target", t("target"))}<button class="btn" data-pick="${path}.target">${t("browse")}</button></div>${inp("args", t("args"))}`;
  if (a.do === "command") h += `<textarea spellcheck="false" data-text="${path}.line" aria-label="${t("a_command")}">${esc(a.line)}</textarea>`;
  if (a.do === "text") h += `<textarea dir="auto" style="direction:unset" data-text="${path}.text" placeholder="${t("text_ph")}" aria-label="${t("text_ph")}">${esc(a.text)}</textarea>`;
  if (a.do === "wait") h += `<input type="text" inputmode="numeric" data-num="${path}.ms" value="${a.ms}" aria-label="${t("ms")}">`;
  if (a.do === "macro") h += a.steps.map((s, i) => `<div class="step"><div class="row"><small>${i + 1}</small><button class="btn x" data-del="${path}.steps.${i}">${t("remove")}</button></div>${action(s, `${path}.steps.${i}`, true)}</div>`).join("") + `<button class="btn" data-addstep="${path}">+ ${t("add_step")}</button>`;
  return h + "</div>";
}
const BLANK = { none: {}, system: { name: "play_pause" }, keys: { keys: "" }, open: { target: "", args: "" }, command: { line: "" }, text: { text: "" }, wait: { ms: 200 }, macro: { steps: [] } };

/** A copy of the selected binding to change; in an app profile the global one is copied on first change. */
const draft = () => structuredClone(get(key()) ?? { type: "tap", action: { do: "none" } });
function setPath(o, path, v) { const p = path.split("."), last = p.pop(); const at = p.reduce((x, k) => x[k], o); if (v === undefined) at.splice(+last, 1); else at[last] = v; return o; }
const getPath = (o, path) => path.split(".").reduce((x, k) => x[k], o);

/* ---------- The other tabs ---------- */
const MM = (x) => x + " mm", MS = (x) => x + " ms", PC = (x) => (x === "#" ? "%" : Math.round(x * 100) + "%");
const slider = (label, v, min, max, step, path, unit, desc) => `<label class="row"><span>${t(label)}${desc ? `<small>${t(desc)}</small>` : ""}</span><span class="ctl"><input type="range" min="${min}" max="${max}" step="${step}" value="${v}" data-cfg="${path}" data-unit="${unit}"><output>${fmt(v, unit)}</output></span></label>`;
const fmt = (v, u) => (u === "%" ? Math.round(v * 100) + "%" : `${v} ${u}`);
const flip = (label, v, path, desc) => `<div class="row"><span>${t(label)}${desc ? `<small>${t(desc)}</small>` : ""}</span><button class="switch" role="switch" aria-checked="${v}" aria-label="${t(label)}" data-cfgflip="${path}"></button></div>`;
const line = (label, ctl, desc) => `<div class="row"><span>${t(label)}${desc ? `<small>${t(desc)}</small>` : ""}</span><span class="ctl">${ctl}</span></div>`;
const upText = () => { const u = S.update; return u.state === "failed" ? (/4551/.test(u.error) ? t("blocked") : t("up_failed") + esc(u.error)) : u.state ? t("up_" + u.state, { v: esc(u.version) }) : ""; };
const views = {
  gestures,
  feel: () => { const f = cfg.tuning; return `<div class="sheet"><h2>${t("f_edges")}</h2><p class="dim" style="margin:-8px 4px 0">${t("f_edges_d")}</p><div class="card">${EDGES.map((e) => slider(e, f.edge_mm[e], 2, 25, 0.5, "tuning.edge_mm." + e, "mm")).join("")}</div>
    <h2>${t("f_touch")}</h2><div class="card">${slider("corner", f.corner_mm, 5, 35, 1, "tuning.corner_mm", "mm")}${slider("activate", f.activate_mm, 1, 10, 0.5, "tuning.activate_mm", "mm", "activate_d")}
    ${slider("dtap", f.double_tap_ms, 150, 800, 10, "tuning.double_tap_ms", "ms")}${slider("holdt", f.hold_ms, 300, 2000, 50, "tuning.hold_ms", "ms")}${flip("freeze", f.freeze_pointer, "tuning.freeze_pointer", "freeze_d")}</div></div>`; },
  overlay: () => { const h = cfg.hud; return `<div class="sheet"><div class="card">${flip("h_show", h.show, "hud.show")}
    ${line("h_pos", `<select data-cfg="hud.position" aria-label="${t("h_pos")}">${["bottom", "top", "center", "left", "right"].map((p) => `<option value="${p}" ${h.position === p ? "selected" : ""}>${t("p_" + p)}</option>`).join("")}</select>`)}
    ${slider("h_size", h.scale, 0.6, 2, 0.1, "hud.scale", "%")}${slider("h_clear", h.transparency, 0, 0.8, 0.05, "hud.transparency", "%")}${line("h_accent", `<input type="color" value="${esc(h.accent)}" data-cfg="hud.accent" aria-label="${t("h_accent")}">`)}${slider("h_tick", h.tick, 0, 1, 0.05, "hud.tick", "%", "h_tick_d")}</div></div>`; },
  general: () => `<div class="sheet"><div class="card">${line("lang", `<select id="lang" aria-label="${t("lang")}"><option value="en" ${LANG === "en" ? "selected" : ""}>English</option><option value="ar" ${LANG === "ar" ? "selected" : ""}>العربية</option></select>`)}
    <div class="row"><span>${t("startup")}</span><button class="switch" role="switch" aria-checked="${S.autostart}" aria-label="${t("startup")}" data-go="autostart"></button></div>
    ${line("touchset", `<button class="btn" data-link="touchpad">${t("open")}</button>`)}</div>
    <div class="card">${line("backup", `<button class="btn" data-go="export">${t("exp")}</button><button class="btn" data-go="import">${t("imp")}</button>`, "backup_d")}${line("reset", `<button class="btn" data-go="reset">${t("reset_b")}</button>`, "reset_d")}</div>
    <div class="card">${flip("up_auto", cfg.auto_update, "auto_update", "up_auto_d")}<div class="row"><span>${t("up")}<small id="upstate" role="status">${upText()}</small></span><span class="ctl">${S.update.state === "ready" ? `<button class="btn main" data-go="upinstall">${t("up_install")}</button>` : `<button class="btn" data-go="upcheck" ${["checking", "installing"].includes(S.update.state) ? "disabled" : ""}>${t("up_check")}</button>`}</span></div></div>
    <div class="card">${line("about", `<span class="dim">${esc(S.version)}</span><button class="btn" data-link="source">${t("source")}</button>`)}</div></div>`,
};

function render() {
  const keep = $(".insp")?.scrollTop ?? 0;
  $("#tabs").innerHTML = Object.keys(views).map((v) => `<button role="tab" data-tab="${v}" aria-selected="${tab === v}">${t("tab_" + v)}</button>`).join("");
  $("#tabs").setAttribute("role", "tablist");
  $("#view").innerHTML = views[tab]();
  if ($(".insp")) $(".insp").scrollTop = keep;
  document.querySelectorAll('input[type=range]').forEach(fill);
  glass.dress();
  status();
}
/** How much of a slider's track is lit. */
const fill = (r) => r.style.setProperty("--p", ((r.value - r.min) / (r.max - r.min)) * 100 + "%");
function status() {
  const s = $("#status"), bad = !S.pad.found;
  s.className = bad ? "bad" : cfg.enabled ? "" : "off";
  s.textContent = t(bad ? "nopad" : cfg.enabled ? "ready" : "paused");
  $("#enabled").setAttribute("aria-checked", cfg.enabled);
  $("#enabled").setAttribute("aria-label", t("enable"));
  for (const b of document.querySelectorAll("[data-window]")) b.setAttribute("aria-label", t("win_" + b.dataset.window));
}

/* ---------- Dialogs ---------- */
const dlg = $("#dlg");
function ask(title, body, yes) {
  dlg.innerHTML = `<form method="dialog"><h2>${title}</h2><div>${body}</div><div class="end"><button class="btn" value="no">${t("cancel")}</button><button class="btn main" value="yes">${yes}</button></div></form>`;
  dlg.returnValue = "";
  dlg.showModal();
  return new Promise((r) => dlg.addEventListener("close", () => r(dlg.returnValue === "yes"), { once: true }));
}
async function editProfile(i) {
  const p = i < 0 ? { name: "", apps: [], paused: false, bindings: {} } : structuredClone(cfg.profiles[i]);
  const running = await backend.call("open_apps");
  const listed = [...new Set([...p.apps, ...running])], low = p.apps.map((a) => a.toLowerCase());
  dlg.innerHTML = `<form method="dialog"><h2>${t("prof_new")}</h2><label class="field">${t("prof_name")}<input type="text" name="name" dir="auto" value="${esc(p.name)}"></label>
    <div class="field">${t("prof_apps")}<div class="apps" dir="ltr">${listed.map((a) => `<label><input type="checkbox" name="app" value="${esc(a)}" ${low.includes(a.toLowerCase()) ? "checked" : ""}>${esc(a)}</label>`).join("")}</div></div>
    <label class="field">${t("prof_more")}<input type="text" name="more" dir="ltr" placeholder="game.exe, player.exe"></label>
    <label class="row"><span>${t("prof_pause")}</span><input type="checkbox" name="paused" ${p.paused ? "checked" : ""}></label>
    <div class="end">${i >= 0 ? `<button class="btn" type="button" id="del" style="margin-inline-end:auto">${t("del")}</button>` : ""}<button class="btn" type="button" id="no">${t("cancel")}</button><button class="btn main" type="submit">${t("save")}</button></div></form>`;
  dlg.showModal();
  $("#no").onclick = () => dlg.close();
  if (i >= 0) $("#del").onclick = () => { cfg.profiles.splice(i, 1); profile = -1; dlg.close(); save(); render(); };
  $("form", dlg).onsubmit = (e) => {
    const f = new FormData(e.target);
    p.apps = [...new Set([...f.getAll("app"), ...f.get("more").split(",").map((s) => s.trim()).filter(Boolean)])];
    if (!p.apps.length) { e.preventDefault(); return toast(t("need_app")); }
    p.name = f.get("name").trim() || p.apps[0].replace(/\.exe$/i, "");
    p.paused = !!f.get("paused");
    if (i < 0) profile = cfg.profiles.push(p) - 1; else cfg.profiles[i] = p;
    save(); render();
  };
}
/** What an imported file could run on this PC, so it can be shown before it's accepted. */
function runnable(c) {
  const out = [], walk = (o) => { if (o && typeof o === "object") { if (o.do === "command") out.push(o.line); if (o.do === "open") out.push(`${o.target} ${o.args || ""}`); if (o.do === "keys" || o.do === "text") out.push(o.keys || o.text); Object.values(o).forEach(walk); } };
  walk(c);
  return [...new Set(out)];
}
const go = {
  addapp: () => editProfile(-1), editapp: () => editProfile(profile), inherit: () => put(null),
  upcheck: async () => { S.update = { state: "checking" }; render(); S.update = await backend.call("check_update"); render(); },
  upinstall: async () => { try { await backend.call("install_update"); } catch (e) { toast(t("failed") + e); } },
  try: () => { backend.call("try_action", { action: get(key()).action }); toast(t("try_toast")); },
  autostart: async () => { try { await backend.call("set_autostart", { on: !S.autostart }); S.autostart = !S.autostart; render(); } catch (e) { toast(t("failed") + e); } },
  export: async () => { try { if (await backend.call("export_config")) toast(t("exported")); } catch (e) { toast(t("failed") + e); } },
  import: async () => {
    try {
      const c = await backend.call("read_import");
      if (!c) return;
      const r = runnable(c);
      if (await ask(t("imp_q"), `<p>${t("imp_q2")}</p>${r.length ? `<p style="margin-top:10px">${t("imp_cmd")}</p><div class="apps note" dir="ltr" style="margin-top:8px;user-select:text">${r.map((x) => `<div>${esc(x)}</div>`).join("")}</div>` : ""}`, t("imp"))) { cfg = c; profile = -1; setLang(cfg.language); save(); render(); }
    } catch (e) { toast(t("failed") + e); }
  },
  reset: async () => { if (await ask(t("reset_q"), t("reset_q2"), t("reset_b"))) { cfg = structuredClone(S.defaults); cfg.language = LANG; profile = -1; save(); render(); } },
};

/* ---------- Input ---------- */
document.addEventListener("click", async (ev) => {
  const el = ev.target.closest("button");
  if (!el || dlg.contains(el)) return;
  const d = el.dataset;
  if (el.dataset.window) return window.__TAURI__?.window.getCurrentWindow()[el.dataset.window]();
  if (el.id === "enabled") { cfg.enabled = !cfg.enabled; save(); return status(); }
  if (d.tab) { tab = d.tab; render(); return $(`[data-tab=${tab}]`).focus(); }
  if (d.sel) { sel = /^corner\.\w+$/.test(d.sel) ? `${d.sel}.${["double", "tap", "hold"].find((k) => bindingName(get(withLayer(`${d.sel}.${k}`)))) || "double"}` : d.sel; return render(); }
  if (d.prof) { profile = +d.prof; return render(); }
  if (d.layer !== undefined) { layer = d.layer; return render(); }
  if (d.go) return go[d.go]();
  if (d.link) return backend.call("open_link", { which: d.link });
  if (d.control) {
    const c = d.control, old = get(key());
    if (c === "none") return put(profile >= 0 ? { type: "off" } : null);
    if (c === "custom") return put(old?.type === "slide_actions" ? old : { type: "slide_actions", forward: { do: "none" }, backward: { do: "none" }, once: false, step_mm: 10 });
    return put({ type: "slide", control: c, speed: old?.speed ?? 1, invert: old?.invert ?? false });
  }
  if (d.flip) { const b = draft(); b[d.flip] = !b[d.flip]; return put(b); }
  if (d.addstep) { const b = draft(); getPath(b, d.addstep).steps.push({ do: "system", name: "play_pause" }); return put(b); }
  if (d.del) return put(setPath(draft(), d.del));
  if (d.win) { const b = draft(), on = getPath(b, d.win).split("+").filter((x) => x && x !== "win"); if (el.getAttribute("aria-checked") !== "true") on.unshift("win"); return put(setPath(b, d.win, on.join("+"))); }
  if (d.pick) { const f = await backend.call("pick_program"); if (f) put(setPath(draft(), d.pick, f)); return; }
  if (d.rec) return record(el, d.rec);
  if (d.cfgflip) { setPath(cfg, d.cfgflip, !getPath(cfg, d.cfgflip)); save(); return render(); }
});
document.addEventListener("input", (ev) => {
  const el = ev.target, d = el.dataset;
  if (el.type === "range") fill(el);
  if (d.bind) { const b = draft(); b[d.bind] = +el.value; own()[key()] = b; el.closest("label").querySelector("output").textContent = d.unit.replace("#", el.value); return save(); }
  if (d.cfg) { const num = el.type === "range"; setPath(cfg, d.cfg, num ? +el.value : el.value); if (num) el.parentNode.querySelector("output").textContent = fmt(+el.value, d.unit); return save(); }
  if (d.text && el.tagName !== "SELECT") { own()[key()] = setPath(draft(), d.text, el.value); return save(); }
  if (d.num) { own()[key()] = setPath(draft(), d.num, Math.min(10000, Math.max(0, parseInt(el.value) || 0))); return save(); }
});
document.addEventListener("change", (ev) => {
  const el = ev.target, d = el.dataset;
  if (el.id === "lang") { cfg.language = el.value; setLang(el.value); save(); return render(); }
  if (d.kind) return put(setPath(draft(), d.kind, { do: el.value, ...structuredClone(BLANK[el.value]) }));
  if (d.text && el.tagName === "SELECT") return put(setPath(draft(), d.text, el.value));
  if (d.text && !el.closest(".step")) $(`[data-sel="${sel}"]`) && refreshPad();
});
function refreshPad() { const tmp = document.createElement("div"); tmp.innerHTML = gestures(); $("#pad").innerHTML = $("#pad", tmp).innerHTML; }

const CODES = { ArrowLeft: "left", ArrowRight: "right", ArrowUp: "up", ArrowDown: "down", Enter: "enter", Tab: "tab", Escape: "esc", Space: "space", Backspace: "backspace", Delete: "delete", Insert: "insert", Home: "home", End: "end", PageUp: "pageup", PageDown: "pagedown", PrintScreen: "printscreen",
  Semicolon: ";", Equal: "=", Comma: ",", Minus: "-", Period: ".", Slash: "/", Backquote: "`", BracketLeft: "[", Backslash: "\\", BracketRight: "]", Quote: "'" };
const codeName = (c) => CODES[c] || (/^Key([A-Z])$/.exec(c) || /^Digit(\d)$/.exec(c) || /^(F\d{1,2})$/.exec(c) || [])[1]?.toLowerCase();
function record(el, path) {
  el.classList.add("on"); el.textContent = t("rec_on");
  const done = () => { removeEventListener("keydown", down, true); el.removeEventListener("blur", stop); };
  const stop = () => { done(); render(); };
  const down = (e) => {
    e.preventDefault(); e.stopPropagation();
    const k = codeName(e.code);
    if (!k) return;
    done();
    put(setPath(draft(), path, [e.metaKey && "win", e.ctrlKey && "ctrl", e.altKey && "alt", e.shiftKey && "shift", k].filter(Boolean).join("+")));
  };
  addEventListener("keydown", down, true);
  el.addEventListener("blur", stop);
  el.focus();
}

/* ---------- Live touches ---------- */
backend.on("touch", (fs) => {
  const pad = $("#pad");
  if (!pad) return;
  pad.querySelectorAll(".finger").forEach((e) => e.remove());
  $(".hint").style.visibility = fs.length ? "hidden" : "";
  pad.classList.toggle("touched", !!fs.length);
  if (fs[0]) { pad.style.setProperty("--fx", fs[0].x * 100 + "%"); pad.style.setProperty("--fy", fs[0].y * 100 + "%"); }
  for (const f of fs) { const e = document.createElement("div"); e.className = "finger"; e.style.left = f.x * 100 + "%"; e.style.top = f.y * 100 + "%"; pad.append(e); }
});
backend.on("gesture", (k) => { const p = k.split("."), el = $(`.pad [data-sel="${p.slice(0, 2).join(".")}"]`) || $(`[data-sel="${k}"]`); if (el) { el.classList.add("fired"); setTimeout(() => el.classList.remove("fired"), 450); } });
backend.on("pad", (p) => { S.pad = p; if (tab === "gestures") render(); else status(); });
backend.on("update", (u) => { S.update = u; if (tab === "general") render(); });
backend.on("config", (c) => { if (c.enabled !== cfg.enabled) { cfg.enabled = c.enabled; status(); } });

addEventListener("blur", () => document.body.classList.add("idle"));
addEventListener("focus", () => document.body.classList.remove("idle"));

backend.call("snapshot").then((s) => { S = s; cfg = structuredClone(s.config); setLang(cfg.language); render(); });
// On the website the window has no buttons of its own: there is nothing there to close.
document.documentElement.classList.toggle("embedded", self !== top);
