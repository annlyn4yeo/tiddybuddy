// tiddybuddy hero: "the desk" (DESIGN.md section 9.1).
//
// A pile of real file cards you can pick up, throw and drop into folders, plus a
// "Tidy this mess" button that files them all and an "Undo" that puts every card back
// exactly where it was. Only transform and opacity ever move. One animation loop runs,
// and only while something is moving.

/* ---------- Curves (DESIGN.md section 7) ---------- */

// Turns a CSS cubic-bezier into a function of time (0..1), so JS motion uses the
// exact same curves as the stylesheet.
function cubicBezier(x1, y1, x2, y2) {
  const cx = 3 * x1, bx = 3 * (x2 - x1) - cx, ax = 1 - cx - bx;
  const cy = 3 * y1, by = 3 * (y2 - y1) - cy, ay = 1 - cy - by;
  const sx = (t) => ((ax * t + bx) * t + cx) * t;
  const sy = (t) => ((ay * t + by) * t + cy) * t;
  const dx = (t) => (3 * ax * t + 2 * bx) * t + cx;
  return (x) => {
    if (x <= 0) return 0;
    if (x >= 1) return 1;
    let t = x;
    for (let i = 0; i < 8; i++) {
      const err = sx(t) - x;
      if (Math.abs(err) < 1e-5) return sy(t);
      const d = dx(t);
      if (Math.abs(d) < 1e-6) break;
      t -= err / d;
    }
    let lo = 0, hi = 1; // fallback: bisection
    t = x;
    for (let i = 0; i < 20; i++) {
      if (sx(t) < x) lo = t; else hi = t;
      t = (lo + hi) / 2;
    }
    return sy(t);
  };
}
const GLIDE_CSS = "cubic-bezier(0.32, 0.72, 0, 1)";
const SNAP_CSS = "cubic-bezier(0.34, 1.56, 0.64, 1)";
const glide = cubicBezier(0.32, 0.72, 0, 1);

/* ---------- Hero physics (DESIGN.md 9.1) ---------- */
const FRICTION = 0.995;      // share of speed kept per millisecond while sliding
const BOUNCE = 0.4;          // share of speed kept when hitting the desk's edge
const TILT_K = 300;          // tilt spring stiffness
const TILT_D = 22;           // tilt spring damping (a little under "critical": it swings like paper)
const TILT_MAX = 18;         // degrees
const TILT_PER_SPEED = 9;    // degrees of tilt per px/ms of sideways speed
const MAX_THROW = 3.2;       // px/ms

/* ---------- What's on the desk ---------- */
const FOLDERS = [
  { type: "images", label: "Images", color: "#FF9ECF" },
  { type: "documents", label: "Documents", color: "#8FB4FF" },
  { type: "installers", label: "Installers", color: "#C98B6B" },
  { type: "videos", label: "Videos", color: "#FF6A2B" },
  { type: "audio", label: "Audio", color: "#D4FF3A" },
];

// d: desktop spot [x share of width, y share of the free zone, tilt, zone]
//    zone "R" = between the headline's second line and the folders,
//    zone "H" = lapping onto the headline (y in heights of its second line: 0 top, 1 bottom),
//    zone "L" = under the headline, above the text (falls back to `alt` if too short).
// m: phone/tablet spot inside the desk box [x share, y share, tilt]. null = not shown.
const FILES = [
  // Spread over the whole desk, but unevenly: gaps differ, tilts run from barely to a lot, a couple
  // overlap, and cards of one colour sit apart. Three lap onto the headline (owner's
  // choice), over parts of letters only, so it still reads.
  { name: "IMG_2041.jpg", ext: ".jpg", size: "3.1 MB", type: "images", d: [0.925, 0.32, 17, "H"], m: [0.28, 0.17, -7] },
  { name: "setup (3).exe", ext: ".exe", size: "84 MB", type: "installers", d: [0.762, 0.55, -11, "H"], m: [0.72, 0.16, 8] },
  { name: "taxes_FINAL_v2.pdf", ext: ".pdf", size: "412 KB", type: "documents", d: [0.57, 0.4, -5, "R"], m: [0.5, 0.38, -3] },
  { name: "holiday_edit_REAL.mp4", ext: ".mp4", size: "1.2 GB", type: "videos", d: [0.45, 0.88, 14, "R"], m: null },
  { name: "Screenshot (14).png", ext: ".png", size: "860 KB", type: "images", d: [0.665, 0.77, 8, "R"], m: [0.27, 0.57, 10] },
  { name: "voice memo 14.m4a", ext: ".m4a", size: "5.6 MB", type: "audio", d: [0.87, 0.74, -9, "R"], m: null },
  { name: "driver_update_v2.msi", ext: ".msi", size: "31 MB", type: "installers", d: [0.09, 0.85, -14, "L"], alt: [0.66, 1], m: [0.5, 0.64, 5] },
  { name: "IMG_2042 copy.jpg", ext: ".jpg", size: "2.9 MB", type: "images", d: [0.255, 1.3, 10, "H"], m: null },
  { name: "CV new new.docx", ext: ".docx", size: "48 KB", type: "documents", d: [0.325, 0.85, -6, "L"], alt: [0.79, 0.55], m: [0.73, 0.54, -9] },
];
// Order the pile lands in on load: scattered, not left to right.
const TOSS_ORDER = [4, 0, 7, 2, 8, 5, 1, 6, 3];
// Where filed cards sit inside a folder: [x offset, tilt], so a full folder looks stuffed.
const SLOTS = [[-12, -7], [10, 6], [-3, -2], [13, 9], [-8, -5]];
const INSIDE_SCALE = 0.42;
const MOUTH_SCALE = 0.5;

/* ---------- Page pieces ---------- */
const hero = document.getElementById("hero");
const desk = document.getElementById("desk");
const foldersEl = document.getElementById("folders");
const tidyBtn = document.getElementById("tidy");
const announce = document.getElementById("announce");
const line2 = hero.querySelector(".line-2");
const foot = hero.querySelector(".hero-foot");
const stackedMQ = matchMedia("(max-width: 1023px)");
const reduceMQ = matchMedia("(prefers-reduced-motion: reduce)");

let reduce = reduceMQ.matches;
reduceMQ.addEventListener("change", (e) => { reduce = e.matches; });

let W = 0, H = 0, CW = 0, CH = 0, stacked = false;
let cards = [], folders = [], filedStack = [];
let zTop = 100, busy = false, raf = 0, last = 0, dragging = null;

const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
const transformOf = (x, y, rot, s) =>
  `translate3d(${(x - CW / 2).toFixed(2)}px, ${(y - CH / 2).toFixed(2)}px, 0) rotate(${rot.toFixed(2)}deg) scale(${s.toFixed(4)})`;

// Positions of page elements in desk coordinates.
function boxOf(el) {
  const r = el.getBoundingClientRect(), d = desk.getBoundingClientRect();
  return { x: r.left - d.left, y: r.top - d.top, w: r.width, h: r.height };
}

/* ---------- Building the desk ---------- */
function build() {
  stacked = stackedMQ.matches;
  for (const c of cards) c.el.remove();
  foldersEl.textContent = "";
  cards = []; folders = []; filedStack = []; dragging = null; busy = false;
  setState("mess");

  const cs = getComputedStyle(desk);
  CW = parseFloat(cs.getPropertyValue("--cw"));
  CH = parseFloat(cs.getPropertyValue("--ch"));
  W = desk.clientWidth; H = desk.clientHeight;

  const shown = FILES.filter((f) => (stacked ? f.m : f.d));
  const types = new Set(shown.map((f) => f.type));
  for (const f of FOLDERS) {
    if (!types.has(f.type)) continue;
    const el = document.createElement("div");
    el.className = "folder";
    el.style.setProperty("--c", f.color);
    el.innerHTML = `<div class="f-back"></div><div class="f-front"><span class="f-label">${f.label}</span><span class="f-count">0</span></div>`;
    foldersEl.append(el);
    folders.push({ ...f, el, back: el.querySelector(".f-back"), front: el.querySelector(".f-front"), count: el.querySelector(".f-count"), n: 0 });
  }

  const spots = stacked ? null : desktopZones();
  for (const f of shown) {
    const folder = folders.find((g) => g.type === f.type);
    const el = document.createElement("div");
    el.className = "card";
    el.style.setProperty("--c", folder.color);
    // <wbr> lets long file names break at _ and spaces instead of mid-word.
    const name = f.name.replace(/([_ ])/g, "$1<wbr>");
    el.innerHTML = `<span class="card-shadow"></span><span class="ext">${f.ext}</span><span class="meta"><span class="fname">${name}</span><span class="size">${f.size}</span></span>`;
    desk.append(el);

    const [x, y, rot] = stacked ? [f.m[0] * W, f.m[1] * H, f.m[2]] : spots(f);
    const c = { el, folder, x, y, rot, rest: rot, vr: 0, vx: 0, vy: 0, s: 1, ts: 1, z: ++zTop, zr: 0,
      state: "mess", home: null, slot: 0, samples: [], dvx: 0, dvy: 0, lastMove: 0, tween: null, anim: null };
    el.addEventListener("pointerdown", (e) => grab(c, e));
    el.addEventListener("pointermove", (e) => move(c, e));
    el.addEventListener("pointerup", (e) => release(c, e));
    el.addEventListener("pointercancel", (e) => release(c, e, true));
    cards.push(c);
    render(c);
  }
}

// Desktop spots depend on where the headline, the text and the folders actually are,
// so the pile only touches the headline where we want it to, and never the text or buttons.
function desktopZones() {
  const l2 = boxOf(line2), ft = boxOf(foot), fo = boxOf(foldersEl), txt = boxOf(foot.querySelector(".lede"));
  const rTop = l2.y + l2.h * 0.45, rBot = fo.y - CH * 0.42;
  const lTop = l2.y + l2.h + CH * 0.1, lBot = ft.y - CH * 0.68; // 0.68: room for a tilted corner
  const lRoom = lBot - lTop > CH * 0.15;
  return (f) => {
    let [fx, fy, rot, zone] = f.d;
    if (zone === "L" && !lRoom) { [fx, fy] = f.alt; zone = "R"; }
    const [top, bot] = { H: [l2.y, l2.y + l2.h], L: [lTop, lBot], R: [rTop, rBot] }[zone];
    const b = bounds();
    const y = clamp(top + fy * Math.max(0, bot - top), b.minY, b.maxY);
    const besideText = zone === "R" && y > ft.y - CH * 0.68; // low enough to cover the text: stay right of it
    return [clamp(fx * W, besideText ? txt.x + txt.w + CW * 0.6 : b.minX, b.maxX), y, rot];
  };
}

function bounds() {
  const top = stacked ? CH / 2 + 8 : 92 + CH / 2;
  return { minX: CW / 2 + 8, maxX: W - CW / 2 - 8, minY: top, maxY: H - CH / 2 - 8 };
}

/* ---------- Drawing and the loop ---------- */
function render(c) {
  c.el.style.transform = transformOf(c.x, c.y, c.rot, c.s);
  if (c.zr !== c.z) { c.el.style.zIndex = c.z; c.zr = c.z; }
}

function kick() {
  if (!raf) { last = performance.now(); raf = requestAnimationFrame(step); }
}

function step(now) {
  const dt = clamp(now - last, 1, 34);
  last = now;
  let moving = false;
  for (const c of cards) {
    if (advance(c, dt, now)) moving = true;
    render(c);
  }
  raf = moving ? requestAnimationFrame(step) : 0;
}

// Tilt as a spring: it overshoots a touch and settles, like a sheet of paper.
function springTilt(c, target, dt) {
  const sec = dt / 1000;
  c.vr += (TILT_K * (target - c.rot) - TILT_D * c.vr) * sec;
  c.rot += c.vr * sec;
}

function advance(c, dt, now) {
  if (c.tween) return runTween(c, now);
  c.s += (c.ts - c.s) * (1 - Math.exp(-dt / 60));
  let moving = Math.abs(c.ts - c.s) > 0.001;

  if (c.state === "drag") {
    if (now - c.lastMove > 50) { c.dvx *= 0.85; c.dvy *= 0.85; } // pointer held still: relax
    const target = reduce ? c.rest : c.rest * 0.4 + clamp(c.dvx * TILT_PER_SPEED, -TILT_MAX, TILT_MAX);
    if (reduce) c.rot = target; else springTilt(c, target, dt);
    return true;
  }

  if (c.state === "throw") {
    c.x += c.vx * dt; c.y += c.vy * dt;
    const k = Math.pow(FRICTION, dt);
    c.vx *= k; c.vy *= k;
    const b = bounds();
    if (c.x < b.minX) { c.x = b.minX; c.vx = Math.abs(c.vx) * BOUNCE; }
    if (c.x > b.maxX) { c.x = b.maxX; c.vx = -Math.abs(c.vx) * BOUNCE; }
    if (c.y < b.minY) { c.y = b.minY; c.vy = Math.abs(c.vy) * BOUNCE; }
    if (c.y > b.maxY) { c.y = b.maxY; c.vy = -Math.abs(c.vy) * BOUNCE; }
    springTilt(c, c.rest + clamp(c.vx * TILT_PER_SPEED * 0.6, -TILT_MAX, TILT_MAX), dt);
    if (Math.hypot(c.vx, c.vy) < 0.015) { c.vx = c.vy = 0; c.state = "mess"; }
    return true;
  }

  if (c.state === "mess" && (Math.abs(c.rot - c.rest) > 0.05 || Math.abs(c.vr) > 0.05)) {
    springTilt(c, c.rest, dt);
    moving = true;
  }
  return moving;
}

// A move from A to B along a curved path (quadratic curve through a point above both),
// on the glide curve, with an optional mid-air spin.
function tween(c, o) {
  const x0 = c.x, y0 = c.y, x1 = o.to.x, y1 = o.to.y;
  const arc = o.arc || 0;
  c.tween = {
    t0: performance.now() + (o.delay || 0), dur: o.dur, ease: o.ease || glide,
    x0, y0, x1, y1, cx: (x0 + x1) / 2, cy: arc ? Math.min(y0, y1) - arc : (y0 + y1) / 2,
    r0: c.rot, r1: o.rot, s0: c.s, s1: o.s, spin: o.spin || 0, done: o.done,
  };
  kick();
}

function runTween(c, now) {
  const t = c.tween;
  if (now < t.t0) return true;
  const p = Math.min(1, (now - t.t0) / t.dur);
  const e = t.ease(p), u = 1 - e;
  c.x = u * u * t.x0 + 2 * u * e * t.cx + e * e * t.x1;
  c.y = u * u * t.y0 + 2 * u * e * t.cy + e * e * t.y1;
  c.rot = t.r0 + (t.r1 - t.r0) * e + Math.sin(Math.PI * e) * t.spin;
  c.s = t.s0 + (t.s1 - t.s0) * e;
  if (p >= 1) {
    c.tween = null; c.vr = 0; c.ts = c.s;
    if (t.done) t.done();
  }
  return true;
}

/* ---------- Picking up, dragging, throwing ---------- */
function deskPoint(e) {
  const d = desk.getBoundingClientRect();
  return { x: e.clientX - d.left, y: e.clientY - d.top };
}

function grab(c, e) {
  if (busy || dragging || c.state === "flying" || c.state === "filed") return; // one card, one finger
  if (e.button !== undefined && e.button !== 0) return;
  e.preventDefault();
  if (c.anim) { c.anim.cancel(); c.anim = null; }
  c.el.setPointerCapture(e.pointerId);
  dragging = c;
  const p = deskPoint(e);
  c.state = "drag";
  c.grabHome = { x: c.x, y: c.y, rot: c.rot };
  c.off = { x: p.x - c.x, y: p.y - c.y };
  c.samples = [{ t: e.timeStamp, x: p.x, y: p.y }];
  c.dvx = c.dvy = 0; c.lastMove = performance.now();
  c.vx = c.vy = 0;
  c.z = ++zTop;
  c.ts = reduce ? 1 : 1.05;
  c.el.classList.add("lifted");
  kick();
}

function move(c, e) {
  if (dragging !== c || c.state !== "drag") return;
  const p = deskPoint(e);
  const b = bounds();
  let x = p.x - c.off.x, y = p.y - c.off.y;
  // Past the desk's edge the card follows less and less (friction, not a wall).
  const damp = (v, lo, hi) => (v < lo ? lo + (v - lo) * 0.3 : v > hi ? hi + (v - hi) * 0.3 : v);
  c.x = damp(x, b.minX, b.maxX);
  c.y = damp(y, b.minY, b.maxY);

  c.samples.push({ t: e.timeStamp, x: p.x, y: p.y });
  while (c.samples.length > 2 && e.timeStamp - c.samples[0].t > 90) c.samples.shift();
  const s0 = c.samples[0], s1 = c.samples[c.samples.length - 1];
  const dt = s1.t - s0.t;
  if (dt > 8) { c.dvx = (s1.x - s0.x) / dt; c.dvy = (s1.y - s0.y) / dt; }
  c.lastMove = performance.now();

  const over = folderUnder(p);
  for (const f of folders) f.el.classList.toggle("open", f === over);
}

function release(c, e, cancelled = false) {
  if (dragging !== c) return;
  dragging = null;
  if (c.el.hasPointerCapture(e.pointerId)) c.el.releasePointerCapture(e.pointerId);
  c.el.classList.remove("lifted");
  c.ts = 1;
  const over = cancelled ? null : folderUnder(deskPoint(e));
  for (const f of folders) f.el.classList.remove("open");

  if (over && over === c.folder) {
    fileCard(c, over, { home: c.grabHome }).then(afterChange);
    return;
  }
  if (over) { refuse(c, over); return; }

  const still = performance.now() - c.lastMove > 60;
  const speed = Math.hypot(c.dvx, c.dvy);
  const k = speed > MAX_THROW ? MAX_THROW / speed : 1;
  c.vx = still || reduce ? 0 : c.dvx * k;
  c.vy = still || reduce ? 0 : c.dvy * k;
  c.rest = clamp(c.rot * 0.45 + (Math.random() * 8 - 4), -10, 10);
  c.state = c.vx || c.vy ? "throw" : "mess";
  kick();
}

function folderUnder(p) {
  for (const f of folders) {
    const b = boxOf(f.el);
    if (p.x > b.x - 16 && p.x < b.x + b.w + 16 && p.y > b.y - 56 && p.y < b.y + b.h + 16) return f;
  }
  return null;
}

// Wrong folder: it shakes its head and pops the card back onto the desk.
function refuse(c, f) {
  const b = boxOf(f.el);
  const away = c.x < b.x + b.w / 2 ? -1 : 1;
  for (const el of [f.back, f.front]) {
    el.animate(
      [{ transform: "translateX(0)" }, { transform: "translateX(-8px)" }, { transform: "translateX(7px)" },
       { transform: "translateX(-4px)" }, { transform: "translateX(2px)" }, { transform: "translateX(0)" }],
      { duration: reduce ? 1 : 420, easing: GLIDE_CSS },
    );
  }
  c.state = reduce ? "mess" : "throw";
  c.vx = reduce ? 0 : away * 0.7;
  c.vy = reduce ? 0 : -1.25;
  if (reduce) { c.x = clamp(c.x + away * CW, bounds().minX, bounds().maxX); c.y = clamp(c.y - CH, bounds().minY, bounds().maxY); }
  kick();
}

/* ---------- Filing and un-filing ---------- */
function folderGeometry(f, slot) {
  const b = boxOf(f.el);
  const frontTop = b.y + b.h * 0.26;
  const [dx, rot] = SLOTS[slot % SLOTS.length];
  const k = b.w / 128;
  return {
    mouth: { x: b.x + b.w / 2, y: frontTop - (CH * MOUTH_SCALE) / 2 - 28 },
    spot: { x: b.x + b.w / 2 + dx * k, y: frontTop + (CH * INSIDE_SCALE) / 2 - 16 - Math.min(slot, 4) * 3 },
    rot,
  };
}

function updateFolder(f, popped) {
  f.count.textContent = String(f.n);
  f.el.classList.toggle("has", f.n > 0);
  if (popped && !reduce) f.count.animate([{ transform: "scale(1.3)" }, { transform: "scale(1)" }], { duration: 320, easing: SNAP_CSS });
}

// The folder swallows: its front plate squashes and springs back.
function gulp(f) {
  if (reduce) return;
  f.front.animate(
    [{ transform: "perspective(420px) rotateX(-26deg)" }, { transform: "scaleY(0.88) scaleX(1.05)", offset: 0.45 }, { transform: "none" }],
    { duration: 420, easing: GLIDE_CSS },
  );
}

function fade(el) {
  el.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 150 });
}

function fileCard(c, f, { home, delay = 0 } = {}) {
  c.state = "flying";
  c.home = home || { x: c.x, y: c.y, rot: c.rot };
  c.slot = f.n++;
  filedStack.push(c);
  c.el.classList.remove("lifted");
  const g = folderGeometry(f, c.slot);

  return new Promise((done) => {
    const settle = () => {
      c.state = "filed"; c.el.classList.add("filed");
      updateFolder(f, true);
      done();
    };
    if (reduce) {
      setTimeout(() => {
        Object.assign(c, { x: g.spot.x, y: g.spot.y, rot: g.rot, s: INSIDE_SCALE, ts: INSIDE_SCALE, z: 2 + c.slot });
        render(c); fade(c.el); settle();
      }, delay ? delay / 4 : 0);
      return;
    }
    const dist = Math.hypot(g.mouth.x - c.x, g.mouth.y - c.y);
    const dur = clamp(460 + dist * 0.32, 520, 860);
    const dir = g.mouth.x >= c.x ? 1 : -1;
    c.z = ++zTop;
    setTimeout(() => f.el.classList.add("open"), delay + dur * 0.62);
    tween(c, {
      to: g.mouth, rot: g.rot * 0.5, s: MOUTH_SCALE, dur, delay,
      arc: clamp(dist * 0.28, 70, 220), spin: 16 * dir,
      done: () => {
        c.z = 2 + c.slot; // now between the folder's back and front plates
        tween(c, {
          to: g.spot, rot: g.rot, s: INSIDE_SCALE, dur: 220,
          done: () => { f.el.classList.remove("open"); gulp(f); settle(); },
        });
      },
    });
  });
}

function unfileCard(c, delay) {
  const f = c.folder;
  const g = folderGeometry(f, c.slot);
  const home = c.home;
  c.state = "flying";
  c.el.classList.remove("filed");

  return new Promise((done) => {
    const land = () => { c.state = "mess"; c.rest = home.rot; c.vr = 0; done(); };
    if (reduce) {
      setTimeout(() => {
        f.n--; updateFolder(f, false);
        Object.assign(c, { x: home.x, y: home.y, rot: home.rot, s: 1, ts: 1, z: ++zTop });
        render(c); fade(c.el); land();
      }, delay / 4);
      return;
    }
    setTimeout(() => f.el.classList.add("open"), delay);
    tween(c, {
      to: g.mouth, rot: c.rot, s: MOUTH_SCALE, dur: 200, delay,
      done: () => {
        f.el.classList.remove("open");
        f.n--; updateFolder(f, false);
        c.z = ++zTop;
        const dist = Math.hypot(home.x - c.x, home.y - c.y);
        tween(c, {
          to: home, rot: home.rot, s: 1, dur: clamp(480 + dist * 0.3, 540, 840),
          arc: clamp(dist * 0.25, 60, 200), spin: home.x < c.x ? -14 : 14,
          done: land,
        });
      },
    });
  });
}

/* ---------- Tidy this mess / Undo ---------- */
function setState(state) {
  hero.dataset.state = state;
  tidyBtn.setAttribute("aria-label", state === "clean" ? "Undo" : "Tidy this mess");
}

function setBusy(on) {
  busy = on;
  tidyBtn.setAttribute("aria-disabled", on ? "true" : "false");
}

function afterChange() {
  if (cards.length && cards.every((c) => c.state === "filed")) setState("clean");
}

async function tidyAll() {
  const queue = [];
  for (const f of folders) {
    cards.filter((c) => c.folder === f && (c.state === "mess" || c.state === "throw"))
      .sort((a, b) => a.x - b.x)
      .forEach((c) => { c.vx = c.vy = 0; c.state = "mess"; queue.push(c); });
  }
  if (!queue.length) return;
  setBusy(true);
  await Promise.all(queue.map((c, i) => fileCard(c, c.folder, { delay: i * 70 })));
  setBusy(false);
  afterChange();
  const n = cards.length, fCount = new Set(cards.map((c) => c.folder)).size;
  announce.textContent = `Tidied ${n} files into ${fCount} folders.`;
}

async function undoAll() {
  const order = [...filedStack].reverse(); // newest first, like the app's real undo
  filedStack = [];
  if (!order.length) return;
  setBusy(true);
  setState("mess");
  await Promise.all(order.map((c, i) => unfileCard(c, i * 60)));
  setBusy(false);
  announce.textContent = `Put ${order.length} files back where they were.`;
}

tidyBtn.addEventListener("click", () => {
  if (busy) return;
  if (hero.dataset.state === "clean") undoAll(); else tidyAll();
});

/* ---------- The mess lands (once, on load) ---------- */
function tossIn() {
  if (reduce) return;
  TOSS_ORDER.filter((i) => i < cards.length).forEach((i, n) => {
    const c = cards[i];
    const flip = n % 2 ? 1 : -1;
    c.anim = c.el.animate(
      [
        { transform: transformOf(c.x + flip * 18, c.y - 70, c.rot + flip * 14, 1.06), opacity: 0 },
        { transform: transformOf(c.x, c.y, c.rot, 1), opacity: 1 },
      ],
      { duration: 560, delay: 160 + n * 55, easing: SNAP_CSS, fill: "backwards" },
    );
    c.anim.onfinish = () => { c.anim = null; };
  });
}

/* ---------- Resizing ---------- */
const resizer = new ResizeObserver(() => {
  if (!cards.length) return;
  if (stackedMQ.matches !== stacked) { build(); return; }
  const nw = desk.clientWidth, nh = desk.clientHeight;
  const cs = getComputedStyle(desk);
  const ncw = parseFloat(cs.getPropertyValue("--cw")), nch = parseFloat(cs.getPropertyValue("--ch"));
  if (nw === W && nh === H && ncw === CW && nch === CH) return;
  const sx = nw / W, sy = nh / H;
  W = nw; H = nh; CW = ncw; CH = nch;
  const b = bounds();
  for (const c of cards) {
    if (c.home) { c.home.x *= sx; c.home.y *= sy; }
    if (c.state === "filed") {
      const g = folderGeometry(c.folder, c.slot);
      c.x = g.spot.x; c.y = g.spot.y;
    } else if (!c.tween) {
      c.x = clamp(c.x * sx, b.minX, b.maxX); c.y = clamp(c.y * sy, b.minY, b.maxY);
    }
    render(c);
  }
});

/* ---------- Start once the fonts are in (so every measurement is final) ---------- */
// fonts.ready alone can be "ready" before the headline font was even asked for, so ask for it by name.
const fontsIn = Promise.all([document.fonts.load('600 100px "Clash Display"'), document.fonts.ready]).catch(() => {});
Promise.race([fontsIn, new Promise((r) => setTimeout(r, 900))]).then(() => {
  build();
  tossIn();
  resizer.observe(desk);
  stackedMQ.addEventListener("change", build);
});
