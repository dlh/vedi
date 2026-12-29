// The scheme button switches between day and night. A choice that matches the
// system's is forgotten, so the page follows the system again.
const root = document.documentElement;
const system = matchMedia("(prefers-color-scheme: dark)");
const button = document.querySelector(".scheme");
const LAND = { light: "#bfdcb6", dark: "#1c3a2d" };

let night;

const show = () => {
  const chosen = root.dataset.scheme;
  night = (chosen ?? (system.matches ? "dark" : "light")) === "dark";
  button.classList.toggle("night", night);
  button.title = night ? "Day colors" : "Night colors";
  button.setAttribute("aria-label", button.title);
  for (const meta of document.querySelectorAll('meta[name="theme-color"]')) {
    meta.content = LAND[chosen ?? (meta.media.includes("dark") ? "dark" : "light")];
  }
};

button.addEventListener("click", () => {
  const next = night ? "light" : "dark";
  const follows = next === (system.matches ? "dark" : "light");
  if (follows) delete root.dataset.scheme;
  else root.dataset.scheme = next;
  // Storage may be blocked: the choice then lasts for the page.
  try {
    if (follows) localStorage.removeItem("scheme");
    else localStorage.setItem("scheme", next);
  } catch {}
  show();
});
system.addEventListener("change", show);
show();
button.hidden = false;
