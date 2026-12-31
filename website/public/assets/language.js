"use strict";

const menu = document.querySelector(".language-menu details");
document.addEventListener("click", event => {
  if (!menu.contains(event.target)) menu.open = false;
});
document.addEventListener("keydown", event => {
  if (event.key === "Escape" && menu.open) {
    menu.open = false;
    menu.querySelector("summary").focus();
  }
});

const links = document.querySelectorAll("a[hreflang]");
function updateFragments() {
  const hash = ["#linux", "#windows", "#macos", "#stop", "#participation", "#results", "#sharing", "#budgettime"].includes(location.hash) &&
    document.getElementById(location.hash.slice(1)) ? location.hash : "";
  for (const link of links) link.hash = hash;
}
updateFragments();
window.addEventListener("hashchange", updateFragments);

function suggest() {
  const key = "language-answered";
  try {
    if (localStorage.getItem(key)) return;
    localStorage.setItem(key, "");
    localStorage.removeItem(key);
  } catch {
    return;
  }
  function remember() {
    try {
      localStorage.setItem(key, "yes");
    } catch { /* Storage may have been disabled since page load. */ }
  }
  for (const link of links) link.addEventListener("click", remember);
  const preferred = navigator.language.split("-")[0];
  const choice = Array.from(links).find(link => link.lang === preferred && link.dataset.offer);
  if (!choice) return;
  const row = document.createElement("div");
  row.className = "wrap offer";
  row.lang = choice.lang;
  const offer = choice.cloneNode(false);
  offer.textContent = choice.dataset.offer;
  offer.addEventListener("click", remember);
  window.addEventListener("hashchange", () => { offer.hash = choice.hash; });
  const close = document.createElement("button");
  close.type = "button";
  close.textContent = choice.dataset.close;
  close.addEventListener("click", () => {
    remember();
    row.remove();
    menu.querySelector("summary").focus();
  });
  row.append(offer, close);
  document.querySelector("header").after(row);
}
suggest();

// Keep the labelled design readable without a script or modal support.
for (const preview of document.querySelectorAll("figure")) {
  if (typeof preview.querySelector("dialog")?.showModal !== "function") continue;
  const dialog = preview.querySelector("dialog");
  const enlarge = preview.querySelector(".enlarge");
  const viewport = dialog.querySelector(".design-scroll");
  enlarge.setAttribute("aria-haspopup", "dialog");
  enlarge.addEventListener("click", event => {
    if (event.ctrlKey || event.metaKey || event.shiftKey || event.altKey || event.button !== 0) return;
    event.preventDefault();
    viewport.replaceChildren(preview.querySelector("picture").cloneNode(true));
    dialog.showModal();
    viewport.scrollTo(0, 0);
    viewport.focus();
  });
  dialog.querySelector("button").addEventListener("click", () => dialog.close());
  dialog.addEventListener("close", () => {
    // The browser may already have restored focus and processed the next Tab.
    if (document.activeElement === document.body) enlarge.focus();
  });
}
