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
  const hash = ["#windows", "#stop", "#participation", "#results", "#sharing", "#budgettime"].includes(location.hash) &&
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
  enlarge.hidden = false;
  enlarge.addEventListener("click", () => {
    viewport.replaceChildren(preview.querySelector("picture").cloneNode(true));
    dialog.showModal();
    viewport.scrollTo(0, 0);
    viewport.focus();
  });
  dialog.querySelector("button").addEventListener("click", () => dialog.close());
  dialog.addEventListener("close", () => enlarge.focus());
}

const appearance = document.querySelector(".appearance");
const theme = appearance.querySelector("select");
appearance.hidden = false;
theme.addEventListener("change", () => {
  const mode = theme.value;
  document.documentElement.dataset.theme = mode;
  for (const source of document.querySelectorAll("picture source")) {
    if (!source.dataset.system) source.dataset.system = source.media;
    const original = source.dataset.system;
    if (!original.includes("prefers-color-scheme")) continue;
    source.media = mode === "auto" ? original
      : mode === "dark" ? original.replace("(prefers-color-scheme: dark)", "(min-width: 0px)")
      : "not all";
  }
});

for (const sample of document.querySelectorAll(".comparison")) {
  const choices = sample.querySelector(".choice");
  const [first, all] = choices.querySelectorAll("button");
  const verdict = sample.querySelector(".verdict");
  const conclusion = verdict.textContent;
  function show(complete) {
    for (const trial of sample.querySelectorAll("tbody tr:not(:first-child)")) {
      trial.hidden = !complete;
    }
    first.setAttribute("aria-pressed", String(!complete));
    all.setAttribute("aria-pressed", String(complete));
    verdict.textContent = complete ? conclusion : verdict.dataset.first;
  }
  choices.addEventListener("click", () => sample.classList.add("changed"), true);
  first.addEventListener("click", () => show(false));
  all.addEventListener("click", () => show(true));
  choices.hidden = false;
  show(true);
}

for (const limits of document.querySelectorAll(".time-limits")) {
  const options = Array.from(limits.querySelectorAll("dt"));
  const outcome = document.createElement("output");
  const buttons = options.map(term => {
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = term.textContent;
    button.setAttribute("aria-pressed", "false");
    button.addEventListener("click", () => {
      for (const choice of buttons) choice.setAttribute("aria-pressed", String(choice === button));
      outcome.textContent = term.nextElementSibling.textContent;
    });
    return button;
  });
  const control = document.createElement("div");
  control.className = "choice";
  control.append(...buttons);
  limits.replaceWith(control, outcome);
  buttons[0].click();
}
