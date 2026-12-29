// The scheme button opens a menu of day, night and the system's colors.
const root = document.documentElement;
const system = matchMedia("(prefers-color-scheme: dark)");
const box = document.querySelector(".scheme");
const button = box.querySelector("button");
const menu = box.querySelector('[role="menu"]');
const items = [...menu.children];
const LAND = { light: "#bfdcb6", dark: "#1c3a2d" };

const show = () => {
  const chosen = root.dataset.scheme;
  box.classList.toggle("night", (chosen ?? (system.matches ? "dark" : "light")) === "dark");
  for (const item of items) item.setAttribute("aria-checked", item.value === (chosen ?? "system"));
  for (const meta of document.querySelectorAll('meta[name="theme-color"]')) {
    meta.content = LAND[chosen ?? (meta.media.includes("dark") ? "dark" : "light")];
  }
};

const open = (on) => {
  menu.hidden = !on;
  button.setAttribute("aria-expanded", on);
};

const choose = (scheme) => {
  if (scheme === "system") delete root.dataset.scheme;
  else root.dataset.scheme = scheme;
  // Storage may be blocked: the choice then lasts for the page.
  try {
    if (scheme === "system") localStorage.removeItem("scheme");
    else localStorage.setItem("scheme", scheme);
  } catch {}
  show();
};

button.addEventListener("click", () => {
  open(menu.hidden);
  if (!menu.hidden) items.find((item) => item.getAttribute("aria-checked") === "true").focus();
});
menu.addEventListener("click", (event) => {
  const item = event.target.closest("button");
  if (!item) return;
  choose(item.value);
  open(false);
  button.focus();
});
menu.addEventListener("keydown", (event) => {
  const at = items.indexOf(document.activeElement);
  const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: items.length - 1 }[event.key];
  if (to !== undefined) {
    event.preventDefault();
    items[(to + items.length) % items.length].focus();
  } else if (event.key === "Escape") {
    open(false);
    button.focus();
  } else if (event.key === "Tab") {
    open(false);
  }
});
// A key can move the focus elsewhere, as / does to the docs search.
for (const type of ["pointerdown", "focusin"]) {
  document.addEventListener(type, (event) => {
    if (!box.contains(event.target)) open(false);
  });
}
system.addEventListener("change", show);
show();
box.hidden = false;
