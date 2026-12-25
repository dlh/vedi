// Copy buttons: `data-copy` holds the text, `.said` takes the outcome.
for (const b of document.querySelectorAll("[data-copy]")) {
  const said = b.querySelector(".said");
  let timer;
  b.addEventListener("click", async () => {
    clearTimeout(timer);
    try {
      await navigator.clipboard.writeText(b.dataset.copy);
      said.textContent = "Copied";
      b.classList.add("done");
    } catch {
      said.textContent = "Select it to copy";
      b.classList.add("failed");
    }
    timer = setTimeout(() => {
      said.textContent = "";
      b.classList.remove("done", "failed");
    }, 2000);
  });
}
