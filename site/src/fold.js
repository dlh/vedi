// Marks the stop the page is at, in the home page's rail or a docs page's
// contents. On a narrow window these are a bar, and its button opens the stops.

const nav = document.querySelector(".fold");
const button = nav?.querySelector("button");
const open = (yes) => button.setAttribute("aria-expanded", yes);
const opened = () => button.getAttribute("aria-expanded") === "true";

const stops = nav ? [...nav.querySelectorAll("a")] : [];

function mark(at) {
  for (const a of stops) {
    if (a === at) a.setAttribute("aria-current", "location");
    else a.removeAttribute("aria-current");
  }
  nav.querySelector(".at").textContent = at.textContent;
}

// A section is reached once its top is above `line()`, in px from the window's top.
export function follow(line) {
  if (!nav) return;
  // A docs page's first stop is the top of the page, and has no heading.
  const sections = stops.map((a) => document.getElementById(decodeURIComponent(a.hash.slice(1))));
  // A section jumped to may stop short of the line, or be so short that the next
  // one reaches it too. So a jump names its stop until the visitor moves on.
  let jumped;
  let rested = false;
  function here() {
    let i = Math.max(0, sections.findLastIndex((s) => !s || s.getBoundingClientRect().top <= line()));
    if (scrollY > 0 && innerHeight + scrollY >= document.documentElement.scrollHeight - 4) i = stops.length - 1;
    mark(jumped ?? stops[i]);
  }
  function jump(hash) {
    jumped = stops.find((a) => a.hash === hash);
    rested = false;
    here();
  }
  for (const input of ["wheel", "touchmove", "keydown", "pointerdown"]) {
    addEventListener(input, () => (jumped = undefined), { capture: true, passive: true });
  }
  // A scrollbar or a screen reader scrolls with none of those.
  addEventListener("scrollend", () => (rested = true));
  addEventListener("scroll", () => {
    if (rested) jumped = undefined;
    here();
  }, { passive: true });
  addEventListener("resize", here);
  addEventListener("click", (e) => {
    // These open the link elsewhere, or download it.
    if (e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    const a = e.target.closest("a");
    if (a?.hash && a.pathname === location.pathname) jump(a.hash);
  });
  // Back and forward restore a scroll position, as a reload does, which may not
  // be at the hash.
  addEventListener("popstate", () => {
    if (jumped?.hash !== location.hash) jump();
  });
  jump(performance.getEntriesByType("navigation")[0]?.type === "navigate" ? location.hash : undefined);
}

if (nav) {
  button.hidden = false;
  button.addEventListener("click", () => {
    open(!opened());
    // The list scrolls when it is taller than its room.
    if (opened()) nav.querySelector("[aria-current]").scrollIntoView({ block: "nearest", behavior: "instant" });
  });
  for (const a of stops) a.addEventListener("click", () => open(false));
  addEventListener("pointerdown", (e) => {
    if (!nav.contains(e.target)) open(false);
  });
  addEventListener("focusin", (e) => {
    if (!nav.contains(e.target)) open(false);
  });
  // Focus that leaves the document goes to no element. So does focus on a press
  // in Safari, which does not focus links, and closing then would lose the click.
  let keyed = false;
  addEventListener("pointerdown", () => (keyed = false), true);
  addEventListener("keydown", () => (keyed = true), true);
  nav.addEventListener("focusout", (e) => {
    if (keyed && !e.relatedTarget) open(false);
  });
  addEventListener("keydown", (e) => {
    if (e.key !== "Escape" || !opened()) return;
    open(false);
    button.focus();
  });
}
