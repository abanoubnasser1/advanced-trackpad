// Liquid glass: bends what is behind an element near its rim, the way the edge of a thick piece of glass does.
// Chromium (so WebView2 too) can run an SVG displacement filter on a backdrop. Elsewhere the plain blur in the CSS stays.
const glass = (() => {
  const NS = "http://www.w3.org/2000/svg", made = new Map();
  const ok = CSS.supports("backdrop-filter", "url(#a)") && /Chrome\//.test(navigator.userAgent);
  let defs;
  /** Displacement map of a rounded rectangle: red pushes sideways, green up and down, strongest at the rim. */
  function map(w, h, r, bevel) {
    const k = Math.min(1, 420 / Math.max(w, h)), W = Math.max(2, Math.round(w * k)), H = Math.max(2, Math.round(h * k));
    const c = document.createElement("canvas"), x = c.getContext("2d"), im = x.createImageData(W, H);
    c.width = W; c.height = H;
    for (let j = 0; j < H; j++) for (let i = 0; i < W; i++) {
      const px = (i + 0.5) / k - w / 2, py = (j + 0.5) / k - h / 2;
      const qx = Math.abs(px) - w / 2 + r, qy = Math.abs(py) - h / 2 + r, ax = Math.max(qx, 0), ay = Math.max(qy, 0), len = Math.hypot(ax, ay);
      const d = r - len - Math.min(Math.max(qx, qy), 0); // distance in from the rim
      let nx = 0, ny = 0;
      if (len > 0) { nx = ax / len; ny = ay / len; } else if (qx > qy) nx = 1; else ny = 1;
      const s = d < bevel ? Math.pow(1 - Math.max(d, 0) / bevel, 2.2) : 0, o = (j * W + i) * 4;
      im.data[o] = 128 - Math.sign(px) * nx * s * 127; im.data[o + 1] = 128 - Math.sign(py) * ny * s * 127; im.data[o + 2] = 128; im.data[o + 3] = 255;
    }
    x.putImageData(im, 0, 0);
    return c.toDataURL();
  }
  function filter(w, h, r, bevel, power, blur) {
    const id = `lens-${w}-${h}-${r}-${bevel}-${blur}`;
    if (made.has(id)) return id;
    if (!defs) { const s = document.createElementNS(NS, "svg"); s.setAttribute("width", 0); s.setAttribute("height", 0); s.setAttribute("aria-hidden", "true"); s.style.position = "absolute"; document.body.append(s); defs = s; }
    if (made.size > 24) { const old = made.keys().next().value; made.get(old).remove(); made.delete(old); }
    const f = document.createElementNS(NS, "filter");
    f.id = id;
    for (const [a, v] of Object.entries({ x: 0, y: 0, width: w, height: h, filterUnits: "userSpaceOnUse", primitiveUnits: "userSpaceOnUse", "color-interpolation-filters": "sRGB" })) f.setAttribute(a, v);
    f.innerHTML = `<feGaussianBlur in="SourceGraphic" stdDeviation="${blur}" result="b"/><feImage href="${map(w, h, r, bevel)}" x="0" y="0" width="${w}" height="${h}" preserveAspectRatio="none" result="m"/><feDisplacementMap in="b" in2="m" scale="${power}" xChannelSelector="R" yChannelSelector="G"/>`;
    defs.append(f); made.set(id, f);
    return id;
  }
  /** Any element with data-glass="bevel,power,blur". */
  function dress(root = document) {
    if (!ok) return;
    root.querySelectorAll("[data-glass]").forEach((el) => {
      const w = Math.round(el.offsetWidth), h = Math.round(el.offsetHeight);
      if (w < 8 || h < 8) return;
      const [bevel, power, blur] = el.dataset.glass.split(",").map(Number), r = Math.min(parseFloat(getComputedStyle(el).borderTopLeftRadius) || 0, w / 2, h / 2);
      el.style.backdropFilter = `url(#${filter(w, h, Math.round(r), Math.min(bevel, w / 2, h / 2), power, blur)}) saturate(1.35) brightness(1.08)`;
    });
  }
  addEventListener("resize", () => dress());
  return { dress };
})();
