// How it works: "the receipt" (DESIGN.md 9.2).
// The plan prints out of a slot; tick boxes, Tidy up and Undo behave like the app's preview.
// Printing on desktop is pure CSS (scroll-driven animation in styles.css). This file only
// handles the fallback print, fitting the receipt on short screens, and the interactions.

const GLIDE = "cubic-bezier(0.32, 0.72, 0, 1)";
const SNAP = "cubic-bezier(0.34, 1.56, 0.64, 1)";
// Must match the @media inside @supports (animation-timeline: view()) in styles.css.
const PIN_QUERY = "(min-width: 1024px) and (min-height: 600px) and (prefers-reduced-motion: no-preference)";

const how = document.getElementById("how");
if (how) setUp();

function setUp() {
  const reduce = matchMedia("(prefers-reduced-motion: reduce)");
  const pinMQ = matchMedia(PIN_QUERY);
  const canScrollPrint = CSS.supports("animation-timeline: view()");
  const isPinned = () => canScrollPrint && pinMQ.matches;

  const printer = document.getElementById("printer");
  const paper = document.getElementById("paper");
  const stamp = document.getElementById("stamp");
  const btn = document.getElementById("r-btn");
  const totals = document.getElementById("r-totals");
  const empty = document.getElementById("r-empty");
  const announce = document.getElementById("how-announce");
  const lines = [...how.querySelectorAll(".r-line")].map((li) => ({
    li,
    box: li.querySelector("input"),
    out: li.querySelector(".r-out"),
    plan: li.querySelector(".r-out").textContent,
    kind: li.dataset.kind,          // "file" | "folder" | undefined (stays)
    done: li.dataset.done,          // text after a successful move
    skip: li.dataset.skip,          // text if the app would skip it (file in use)
  }));
  const movable = lines.filter((l) => l.box);
  const staysAlways = lines.length - movable.length;

  let state = "plan"; // plan | busy | done

  // ---------- Printing fallback (phones, Firefox, short screens) ----------
  // Prints once, in steps, when the receipt comes into view. Reduced motion: already printed.
  if (!reduce.matches && !isPinned()) {
    how.dataset.print = "timed";
    const io = new IntersectionObserver((entries) => {
      if (entries.some((e) => e.isIntersecting)) {
        how.classList.add("printed");
        io.disconnect();
      }
    }, { threshold: 0.35 });
    io.observe(printer);
  }

  // ---------- Fit: on a pinned stage the whole receipt must fit under the nav ----------
  function fit() {
    if (!isPinned()) { printer.style.removeProperty("--fit"); return; }
    const natural = printer.offsetHeight;            // unscaled (transform doesn't change it)
    const room = window.innerHeight - 104 - 40;       // stage padding top and bottom
    printer.style.setProperty("--fit", Math.min(1, room / natural).toFixed(3));
  }
  fit();
  addEventListener("resize", fit);
  document.fonts?.ready.then(fit);

  // ---------- Text swap with a 2px blur crossfade ----------
  function swap(el, text, tone) {
    // A swap still fading must not finish after this one (a double-click ended on the wrong text).
    el.getAnimations().forEach((a) => a.cancel());
    const apply = () => {
      el.textContent = text;
      if (tone) el.dataset.tone = tone; else delete el.dataset.tone;
    };
    if (el.textContent === text) { apply(); return; }
    if (reduce.matches) { apply(); return; }
    const out = el.animate(
      [{ opacity: 1, filter: "blur(0px)" }, { opacity: 0, filter: "blur(2px)" }],
      { duration: 110, easing: GLIDE });
    out.onfinish = () => {
      apply();
      el.animate(
        [{ opacity: 0, filter: "blur(2px)", transform: "translateY(3px)" },
         { opacity: 1, filter: "blur(0px)", transform: "none" }],
        { duration: 220, easing: GLIDE });
    };
  }

  const plural = (n, one, many) => `${n} ${n === 1 ? one : many}`;

  // ---------- Totals ----------
  function planTotals() {
    const files = movable.filter((l) => l.box.checked && l.kind === "file").length;
    const folders = movable.filter((l) => l.box.checked && l.kind === "folder").length;
    const stays = staysAlways + movable.filter((l) => !l.box.checked).length;
    return [["Move", plural(files, "file", "files")],
            ["File whole", plural(folders, "folder", "folders")],
            ["Stays", plural(stays, "item", "items")]];
  }
  function resultTotals() {
    const moved = movable.filter((l) => l.box.checked && !l.skip);
    const files = moved.filter((l) => l.kind === "file").length;
    const folders = moved.filter((l) => l.kind === "folder").length;
    const skipped = movable.filter((l) => l.box.checked && l.skip).length;
    const stays = staysAlways + movable.filter((l) => !l.box.checked).length;
    const rows = [["Moved", plural(files, "file", "files")],
                  ["Filed whole", plural(folders, "folder", "folders")]];
    if (skipped) rows.push(["Skipped (in use)", plural(skipped, "file", "files")]);
    rows.push(["Stayed", plural(stays, "item", "items")]);
    return { rows, files, folders, skipped, stays };
  }
  function showTotals(rows) {
    totals.replaceChildren(...rows.map(([dt, dd]) => {
      const div = document.createElement("div");
      const t = document.createElement("dt"); t.textContent = dt;
      const d = document.createElement("dd"); d.textContent = dd;
      div.append(t, d);
      return div;
    }));
  }
  function refreshPlan() {
    showTotals(planTotals());
    const none = !movable.some((l) => l.box.checked);
    empty.hidden = !none;
    btn.setAttribute("aria-disabled", String(none));
  }

  // ---------- Untick / tick ----------
  for (const l of movable) {
    l.box.addEventListener("change", () => {
      l.li.classList.toggle("off", !l.box.checked);
      swap(l.out, l.box.checked ? l.plan : "stays: you unticked it");
      refreshPlan();
    });
  }

  // ---------- Tidy up ----------
  function tidy() {
    if (!movable.some((l) => l.box.checked)) return;
    state = "busy";
    btn.setAttribute("aria-disabled", "true");
    movable.forEach((l) => (l.box.disabled = true));

    // Lines confirm top to bottom, 45ms apart.
    const step = reduce.matches ? 0 : 45;
    movable.forEach((l, i) => {
      if (!l.box.checked) return;
      setTimeout(() => swap(l.out, l.skip || l.done, l.skip ? "skip" : "done"), i * step);
    });

    const r = resultTotals();
    setTimeout(() => {
      showTotals(r.rows);
      slam();
      how.dataset.state = "done";
      btn.setAttribute("aria-label", "Undo");
      btn.setAttribute("aria-disabled", "false");
      state = "done";
      const parts = [`Moved ${plural(r.files + r.folders, "item", "items")}.`];
      if (r.skipped) parts.push(`Skipped ${plural(r.skipped, "file", "files")} that ${r.skipped === 1 ? "is" : "are"} open in another program.`);
      parts.push(`${r.stays} left alone.`);
      announce.textContent = parts.join(" ");
    }, reduce.matches ? 0 : movable.length * step + 180);
  }

  // The stamp lands with the snap overshoot; the paper dips from the impact.
  function slam() {
    const rest = "rotate(-9deg) scale(1)";
    if (reduce.matches) {
      stamp.animate([{ opacity: 0, transform: rest }, { opacity: 1, transform: rest }],
        { duration: 150, fill: "forwards" });
      return;
    }
    stamp.animate(
      [{ opacity: 0, transform: "rotate(-16deg) scale(1.5)" },
       { opacity: 1, transform: rest }],
      { duration: 300, easing: SNAP, fill: "forwards" });
    setTimeout(() => {
      paper.animate(
        [{ transform: "none" }, { transform: "translateY(3px) scale(0.996)" }, { transform: "none" }],
        { duration: 260, easing: GLIDE });
    }, 150);
  }

  // ---------- Undo: stamp lifts, lines revert bottom to top (newest first) ----------
  function undo() {
    state = "busy";
    btn.setAttribute("aria-disabled", "true");
    const rest = "rotate(-9deg) scale(1)";
    stamp.animate(
      [{ opacity: 1, transform: rest },
       { opacity: 0, transform: reduce.matches ? rest : "rotate(-9deg) scale(1.08)" }],
      { duration: reduce.matches ? 150 : 200, easing: GLIDE, fill: "forwards" });

    const step = reduce.matches ? 0 : 45;
    const back = [...movable].reverse();
    back.forEach((l, i) => {
      if (!l.box.checked) return;
      setTimeout(() => swap(l.out, l.plan), i * step);
    });
    setTimeout(() => {
      movable.forEach((l) => (l.box.disabled = false));
      how.dataset.state = "plan";
      btn.setAttribute("aria-label", "Tidy up");
      state = "plan";
      refreshPlan();
      announce.textContent = "Put everything back. Nothing was lost.";
    }, reduce.matches ? 0 : back.length * step + 160);
  }

  btn.addEventListener("click", () => {
    if (state === "busy" || btn.getAttribute("aria-disabled") === "true") return;
    if (state === "plan") tidy(); else undo();
  });

  refreshPlan();
}
