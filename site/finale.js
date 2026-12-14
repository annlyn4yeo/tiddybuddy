// The deal (DESIGN.md 9.4), the other chores (9.5), the fine print rows and the big footer (DESIGN.md 9.3).

const SNAP = "cubic-bezier(0.34, 1.56, 0.64, 1)";
const reduce = matchMedia("(prefers-reduced-motion: reduce)");

// ---------- The deal: a pile of word cards dealt out into a line ----------
// Must match the @media inside @supports in styles.css (The deal), like receipt.js's PIN_QUERY.
const DEAL_PIN = "(min-width: 1024px) and (min-height: 600px) and (prefers-reduced-motion: no-preference)";
const deal = document.getElementById("deal");
if (deal) {
  const dealTitle = deal.querySelector(".deal-title");
  const cards = [...dealTitle.querySelectorAll(".deal-card")];
  // The pile is the title's middle: give each card the distance from its own place to it.
  // offsetLeft/Top ignore transforms, so this measures the tidy line even mid-deal.
  const aim = () => {
    const cx = dealTitle.offsetLeft + dealTitle.offsetWidth / 2;
    const cy = dealTitle.offsetTop + dealTitle.offsetHeight / 2;
    for (const c of cards) {
      c.style.setProperty("--px", `${(cx - c.offsetLeft - c.offsetWidth / 2).toFixed(1)}px`);
      c.style.setProperty("--py", `${(cy - c.offsetTop - c.offsetHeight / 2).toFixed(1)}px`);
    }
  };
  new ResizeObserver(aim).observe(dealTitle); // also runs once at the start
  document.fonts?.ready.then(aim);

  if (!reduce.matches && !(CSS.supports("animation-timeline: view()") && matchMedia(DEAL_PIN).matches)) {
    deal.dataset.deal = "timed";
    const io = new IntersectionObserver((entries) => {
      if (entries.some((e) => e.isIntersecting)) { deal.classList.add("dealt"); io.disconnect(); }
    }, { threshold: 0.5 });
    io.observe(dealTitle);
  }
}

// ---------- The other chores: an index card box ----------
// Pinned desktop: CSS alone flips the cards with the scroll. Elsewhere each card stands up once
// when it's well on screen ("up"); without JS or with reduced motion they simply stand.
const cardbox = document.getElementById("cardbox");
const CARDS_PIN = DEAL_PIN;
if (cardbox && !reduce.matches && !(CSS.supports("animation-timeline: view()") && matchMedia(CARDS_PIN).matches)) {
  cardbox.classList.add("stand");
  const io = new IntersectionObserver((entries) => {
    for (const e of entries) {
      if (e.isIntersecting) { e.target.classList.add("up"); io.unobserve(e.target); }
    }
  }, { rootMargin: "0px 0px -5% 0px" }); // a tipped-back card looks about half as tall, so this fires when its real top is ~2/3 down the screen
  cardbox.querySelectorAll(".icard").forEach((c) => io.observe(c));
}

// ---------- The fine print: one row open at a time ----------
const fine = document.querySelector(".fine");
if (fine) {
  const rows = [...fine.querySelectorAll(".fine-row")].map((li) => ({
    li, btn: li.querySelector(".fine-q button"),
  }));
  const open = (row) => {
    for (const r of rows) {
      const isIt = r === row;
      r.li.classList.toggle("open", isIt);
      r.btn.setAttribute("aria-expanded", String(isIt));
    }
  };
  rows.forEach((r) =>
    r.btn.addEventListener("click", () => {
      // Clicking the open row closes it; any other row opens and closes the rest.
      if (r.li.classList.contains("open")) {
        r.li.classList.remove("open");
        r.btn.setAttribute("aria-expanded", "false");
      } else open(r);
    }));
  // The dark copy of each question that the highlighter uncovers (styles.css .ink).
  for (const hl of fine.querySelectorAll(".hl")) {
    const ink = document.createElement("span");
    ink.className = "ink";
    ink.setAttribute("aria-hidden", "true"); // screen readers read the question once
    ink.textContent = hl.textContent;
    hl.append(ink);
  }
  fine.classList.add("ready"); // answers move into the margin (desktop) or collapse (phones)
  open(rows[0]);
}

// ---------- The big footer: "make it tidy." arrives messy and tidies itself ----------
const finale = document.getElementById("finale");
const title = document.getElementById("finale-title");
if (finale && title) {
  const text = title.textContent.trim();
  title.setAttribute("aria-label", text); // screen readers read one phrase, not letters

  // A fixed "random" mess, so the page looks the same on every visit.
  const jitter = (i, salt) => {
    const v = Math.sin((i + 1) * 12.9898 + salt * 78.233) * 43758.5453;
    return (v - Math.floor(v)) * 2 - 1; // -1..1
  };

  title.replaceChildren();
  let i = 0;
  for (const [w, word] of text.split(" ").entries()) {
    if (w > 0) title.append(" ");
    const wrap = document.createElement("span");
    wrap.className = "word";
    wrap.setAttribute("aria-hidden", "true");
    for (const c of word) {
      const ch = document.createElement("span");
      ch.className = "ch";
      ch.style.setProperty("--i", i);
      ch.style.setProperty("--x", `${(jitter(i, 1) * 0.12).toFixed(3)}em`);
      ch.style.setProperty("--y", `${(jitter(i, 2) * 0.32 - 0.06).toFixed(3)}em`);
      ch.style.setProperty("--r", `${(jitter(i, 3) * 24).toFixed(1)}deg`);
      const inner = document.createElement("span");
      inner.className = "chi";
      inner.textContent = c;
      ch.append(inner);
      wrap.append(ch);
      i++;
    }
    title.append(wrap);
  }

  if (!reduce.matches) {
    if (CSS.supports("animation-timeline: view()")) {
      finale.dataset.tidy = "scroll"; // CSS tidies it as you scroll it into view
    } else {
      finale.dataset.tidy = "timed"; // tidies once when it comes into view
      const io = new IntersectionObserver((entries) => {
        if (entries.some((e) => e.isIntersecting)) { finale.classList.add("tidied"); io.disconnect(); }
      }, { threshold: 0.4 });
      io.observe(title);
    }

    // Nudge a letter with the mouse: it wobbles and springs back into line. Mouse only.
    if (matchMedia("(hover: hover) and (pointer: fine)").matches) {
      title.addEventListener("pointerover", (e) => {
        const inner = e.target.closest?.(".chi");
        if (!inner || inner.getAnimations().length) return;
        const dir = Math.random() < 0.5 ? -1 : 1;
        inner.animate(
          [{ transform: "none" },
           { transform: `translateY(-0.08em) rotate(${dir * 14}deg)`, offset: 0.3 },
           { transform: "none" }],
          { duration: 560, easing: SNAP });
      });
    }
  }
}
