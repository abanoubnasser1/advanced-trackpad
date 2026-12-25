// The setup window, in every state it can be in. In a plain browser it runs on made-up data (?remove, ?update, ?fail).
const q = new URLSearchParams(location.search), $ = (s) => document.querySelector(s);
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const call = window.__TAURI__ ? window.__TAURI__.core.invoke : async (n) => {
  if (n === "setup_info") return { remove: q.has("remove"), version: "1.1.0", installed: q.has("update") ? "1.0.0" : null, desktop: true, startup: true };
  if (q.has("blocked") && n === "setup_install") throw "An Application Control policy has blocked this file. (os error 4551)";
  if (q.has("fail") && /install|remove/.test(n)) throw "Access is denied. (os error 5)";
};
Object.assign(STRINGS, {
  s_ask: ["Put your edges<br>to work", "شغّل حواف<br>التاتش باد"], s_ask_t: ["Volume, brightness, seeking and tracks, on the sides of your touchpad.", "الصوت والإضاءة والتقديم والأغاني، على جوانب التاتش باد."],
  s_new: ["Update to {v}", "حدّث لـ {v}"], s_new_t: ["You have {o}. Your settings stay as they are.", "معاك {o}. إعداداتك هتفضل زي ما هي."],
  s_same: ["Install it again?", "تثبّته تاني؟"], s_same_t: ["{v} is already on this PC. Your settings stay as they are.", "{v} موجود على الجهاز. إعداداتك هتفضل زي ما هي."],
  s_desktop: ["Icon on the desktop", "أيقونة على سطح المكتب"], s_startup: ["Start with Windows", "يشتغل مع ويندوز"],
  s_install: ["Install", "ثبّت"], s_update: ["Update", "حدّث"], s_admin: ["Only for you, no administrator rights needed.", "ليك إنت بس، ومش محتاج صلاحيات أدمن."],
  s_busy: ["Installing", "بيثبّت"], s_removing: ["Removing", "بيشيله"],
  s_done: ["It's on.<br>Try an edge", "اشتغل.<br>جرّب أي حافة"], s_done_t: ["You can change every edge, corner and finger in the settings.", "تقدر تغيّر كل حافة وركن وصباع من الإعدادات."], s_open: ["Open settings", "افتح الإعدادات"], s_close: ["Close", "اقفل"],
  s_me: ["I'm Abanoub Nasser, and I made this.", "أنا أبانوب ناصر، وأنا اللي عملته."], s_site: ["More on my website", "الباقي على موقعي"],
  s_remove: ["Remove Advanced Trackpad?", "تشيل Advanced Trackpad؟"], s_remove_t: ["Your touchpad goes back to how Windows sets it.", "التاتش باد هيرجع زي ما ويندوز مظبّطه."], s_settings: ["Delete my settings too", "امسح إعداداتي كمان"], s_yes: ["Remove", "شيله"], s_keep: ["Keep it", "سيبه"],
  s_gone: ["It's gone", "اتشال"], s_gone_t: ["Everything it added to this PC was removed.", "كل حاجة ضافها على الجهاز اتشالت."], s_gone_k: ["Your settings were kept, in case you come back.", "إعداداتك لسه محفوظة، يمكن ترجعله."],
  s_fail: ["That didn't work", "ماظبطتش"], s_again: ["Try again", "جرّب تاني"],
});
let info, state = "ask", error = "", removed = false;
const picks = { desktop: true, startup: true, settings: false };
const box = (k) => `<label><span id="l-${k}">${t("s_" + k)}</span><button class="switch" role="switch" aria-labelledby="l-${k}" aria-checked="${picks[k]}" data-pick="${k}"></button></label>`;
const act = (k, a, main) => `<button class="${main ? "main" : ""}" data-act="${a}">${t(k)}</button>`;
function view() {
  const old = info.installed, v = { v: info.version, o: old }, fresh = old ? (old === info.version ? "s_same" : "s_new") : "s_ask";
  if (state === "ask") return info.remove ? ["s_remove", t("s_remove_t"), box("settings"), act("s_keep", "close") + act("s_yes", "remove", 1)] : [fresh, t(fresh + "_t", v), box("desktop") + box("startup"), act(old ? "s_update" : "s_install", "install", 1), t("s_admin")];
  if (state === "busy") return [info.remove ? "s_removing" : "s_busy", ""];
  if (state === "done") return ["s_done", t("s_done_t"), "", act("s_close", "close") + act("s_open", "open", 1), `${t("s_me")} <button data-act="site">${t("s_site")}</button>`];
  if (state === "gone") return ["s_gone", t(picks.settings ? "s_gone_t" : "s_gone_k"), "", act("s_close", "close", 1)];
  return ["s_fail", "", "", act("s_close", "close") + act("s_again", info.remove ? "remove" : "install", 1)];
}
function render(focus) {
  const [title, text, opts = "", acts = "", foot = ""] = view();
  document.body.dataset.s = state;
  $("#title").innerHTML = t(title, { v: info.version }); $("#text").innerHTML = text; $("#text").className = state === "fail" ? "err" : ""; if (state === "fail") $("#text").textContent = /4551/.test(error) ? t("blocked") : error;
  $("#opts").innerHTML = opts; $("#acts").innerHTML = acts; $("#foot").innerHTML = foot;
  $("#lang").textContent = LANG === "ar" ? "English" : "العربية"; $("#lang").lang = LANG === "ar" ? "en" : "ar"; $("#x").setAttribute("aria-label", t("s_close"));
  for (const [s, k] of [["t", "seek"], ["r", "volume"], ["b", "tracks"], ["l", "brightness"]]) $(".names ." + s).textContent = t("c_" + k);
  if (focus) ($("#acts .main") || $("#title")).focus();
}
async function work(name, args, next) {
  state = "busy"; render(true);
  try { await Promise.all([call(name, args), wait(1500)]); removed = next === "gone"; state = next; } // one lap of the light at least, so it can be seen
  catch (e) { error = String(e); state = "fail"; }
  render(true);
}
const close = (open) => { if (state !== "busy") call("setup_close", { open, removed }); };
const acts = {
  install: () => work("setup_install", { desktop: picks.desktop, startup: picks.startup }, "done"), remove: () => work("setup_remove", { settings: picks.settings }, "gone"),
  close: () => close(false), open: () => close(true), site: () => call("open_link", { which: "me" }),
};
document.addEventListener("click", (e) => {
  const b = e.target.closest("button");
  if (!b) return;
  if (b.id === "x") return close(false);
  if (b.id === "lang") { setLang(LANG === "ar" ? "en" : "ar"); return render(); }
  if (b.dataset.pick) { const k = b.dataset.pick; picks[k] = !picks[k]; b.setAttribute("aria-checked", picks[k]); return; }
  acts[b.dataset.act]?.();
});
addEventListener("keydown", (e) => { document.body.classList.add("keys"); if (e.key === "Escape") close(false); });

/* The dot grid wakes up under the pointer, like the pad in the app. */
(() => {
  const c = $("#dots"), g = c.getContext("2d");
  let mx = -999, my = -999, raf = 0;
  const draw = () => {
    raf = 0;
    const r = devicePixelRatio || 1, W = innerWidth, H = innerHeight;
    if (c.width !== Math.round(W * r)) { c.width = Math.round(W * r); c.height = Math.round(H * r); }
    g.setTransform(r, 0, 0, r, 0, 0); g.clearRect(0, 0, W, H); g.fillStyle = "#dfe4ff";
    for (let y = 8; y < H; y += 11) for (let x = 8; x < W; x += 11) {
      const rim = Math.max(0, Math.hypot((x / W - 0.5) * 2, (y / H - 0.4) * 1.7) - 0.75), k = Math.max(0, 1 - Math.hypot(mx - x, my - y) / 110), a = rim * 0.3 + k * 0.75;
      if (a < 0.03) continue;
      g.globalAlpha = Math.min(1, a); g.beginPath(); g.arc(x, y, 0.8 + k * k * 2.2, 0, 7); g.fill();
    }
  };
  const wake = () => { raf ||= requestAnimationFrame(draw); };
  addEventListener("pointermove", (e) => { mx = e.clientX; my = e.clientY; wake(); });
  document.addEventListener("pointerleave", () => { mx = -999; wake(); });
  addEventListener("resize", wake); wake();
})();

call("setup_info").then((i) => { info = i; picks.desktop = i.desktop; picks.startup = i.startup; setLang(q.get("lang") || ""); render(true); document.fonts.ready.then(() => { render(true); call("setup_ready"); }); });
