"use strict";

const tauri = window.__TAURI__;
const invoke = tauri.core.invoke;

const PALETTE = ["#ff5c9d", "#a78bfa", "#2dd4bf", "#fbbf24", "#60a5fa", "#fb923c", "#4ade80", "#f87171"];
const ICONS = {
  search: '<circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/>',
  settings: '<path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"/><circle cx="12" cy="12" r="3"/>',
  x: '<path d="M18 6 6 18M6 6l12 12"/>',
  folder: '<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/>',
  trash: '<path d="M3 6h18M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>',
  plus: '<path d="M5 12h14M12 5v14"/>',
  refresh: '<path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8M21 3v5h-5M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16M8 16H3v5"/>',
  database: '<ellipse cx="12" cy="5" rx="9" ry="3"/><path d="M3 5v14a9 3 0 0 0 18 0V5M3 12a9 3 0 0 0 18 0"/>',
  palette: '<circle cx="13.5" cy="6.5" r=".5"/><circle cx="17.5" cy="10.5" r=".5"/><circle cx="8.5" cy="7.5" r=".5"/><circle cx="6.5" cy="12.5" r=".5"/><path d="M12 2C6.5 2 2 6.5 2 12s4.5 10 10 10c.9 0 1.6-.7 1.6-1.6 0-.4-.2-.8-.5-1.1-.3-.3-.4-.7-.4-1.1 0-.9.7-1.6 1.6-1.6H16c3 0 5.5-2.5 5.5-5.5C21.5 6 17.5 2 12 2z"/>',
};

const $ = (s) => document.querySelector(s);
const state = {
  settings: null,
  info: null,
  category: null,
  query: "",
  results: [],
  corrections: [],
  counts: [],
  total: 0,
  selectedId: null,
  selectedPath: null,
  picked: false, // true once the user has chosen a song; otherwise the top result is selected
  detail: null,
  expanded: new Set(),
  seq: 0,
  detailSeq: 0,
  colors: {},
};

function icon(name) {
  const s = document.createElement("span");
  s.className = "ico";
  s.innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true">${ICONS[name]}</svg>`;
  return s;
}

function el(tag, props, ...kids) {
  const e = document.createElement(tag);
  if (props) {
    for (const [k, v] of Object.entries(props)) {
      if (k === "class") e.className = v;
      else if (k === "style") e.style.cssText = v;
      else if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
      else if (v === true) e.setAttribute(k, "");
      else if (v !== false && v != null) e.setAttribute(k, v);
    }
  }
  for (const kid of kids.flat()) {
    if (kid == null || kid === false) continue;
    e.append(kid.nodeType ? kid : document.createTextNode(String(kid)));
  }
  return e;
}

/** Text with <mark> around the given [start, end) code-point ranges. */
function highlighted(text, ranges) {
  if (!ranges || !ranges.length) return [document.createTextNode(text)];
  const chars = Array.from(text);
  const out = [];
  let pos = 0;
  for (const [s, e] of ranges) {
    if (e <= s || s < pos) continue;
    if (s > pos) out.push(document.createTextNode(chars.slice(pos, s).join("")));
    out.push(el("mark", null, chars.slice(s, e).join("")));
    pos = e;
  }
  if (pos < chars.length) out.push(document.createTextNode(chars.slice(pos).join("")));
  return out;
}

function colorFor(cat) {
  return state.colors[cat] || "#9a92a6";
}

function assignColors(categories) {
  state.colors = {};
  categories.forEach((c, i) => (state.colors[c.name] = PALETTE[i % PALETTE.length]));
}

// ---------- theme ----------
function applyTheme() {
  const s = state.settings;
  const mode = s.theme === "system" ? (matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark") : s.theme;
  document.documentElement.dataset.theme = mode;
  document.documentElement.style.setProperty("--pv-size", `${s.textSize}px`);
}

// ---------- search ----------
let debounce;
function scheduleSearch() {
  clearTimeout(debounce);
  debounce = setTimeout(runSearch, 60);
}

async function runSearch() {
  if (!state.info) return;
  const seq = ++state.seq;
  let res;
  try {
    res = await invoke("search", { query: state.query, category: state.category });
  } catch (e) {
    $("#results").replaceChildren(el("div", { class: "empty" }, el("p", null, String(e))));
    return;
  }
  if (seq !== state.seq) return;
  state.results = res.results;
  state.corrections = res.corrections || [];
  state.counts = res.counts;
  state.total = res.total;
  // The top result is selected unless the user chose another song themselves. A manual choice
  // is tracked by file path (ids change when the index is rebuilt) and only survives while that
  // song is still in the results; a new query or category resets it (see `picked`).
  let sel = state.picked ? state.results.find((r) => r.path === state.selectedPath) : null;
  if (!sel) {
    state.picked = false;
    sel = state.results[0] ?? null;
  }
  if ((sel?.path ?? null) !== state.selectedPath) state.expanded = new Set();
  state.selectedId = sel ? sel.id : null;
  state.selectedPath = sel ? sel.path : null;
  renderChips();
  renderResults();
  $("#st-left").textContent = state.query
    ? `${res.total.toLocaleString()} result${res.total === 1 ? "" : "s"} in ${res.elapsed_ms ?? res.elapsedMs} ms`
    : `${res.total.toLocaleString()} songs`;
  await loadDetail();
}

async function loadDetail() {
  const seq = ++state.detailSeq;
  if (state.selectedId == null) {
    state.detail = null;
    renderPreview();
    return;
  }
  const d = await invoke("song_detail", { id: state.selectedId, query: state.query });
  if (seq !== state.detailSeq) return;
  state.detail = d;
  renderPreview();
}

// ---------- rendering ----------
function renderChips() {
  const total = state.counts.reduce((a, c) => a + c.count, 0);
  const chips = [chip(null, "All", total, null)];
  for (const c of state.counts) chips.push(chip(c.name, c.name, c.count, colorFor(c.name)));
  $("#chips").replaceChildren(...chips);
}

function chip(cat, label, count, color) {
  return el(
    "button",
    {
      class: "c" + (state.category === cat ? " on" : ""),
      "aria-pressed": String(state.category === cat),
      title: label,
      onclick: () => {
        state.category = cat;
        state.picked = false;
        runSearch();
      },
    },
    color ? el("span", { class: "d", style: `background:${color}` }) : null,
    el("span", { class: "n" }, label),
    el("em", null, count.toLocaleString())
  );
}

function renderResults() {
  const box = $("#results");
  if (!state.results.length) {
    box.replaceChildren(
      el("div", { class: "empty" }, el("h3", null, "No matches"), el("p", null, state.query ? "Try fewer or different words." : "This library has no songs."))
    );
    return;
  }
  const hint = state.corrections.length
    ? el(
        "div",
        { class: "hint" },
        "Including close matches: ",
        state.corrections.flatMap((c, i) => [i ? ", " : "", `“${c.from}” → `, el("b", null, c.to)])
      )
    : null;
  box.replaceChildren(
    ...(hint ? [hint] : []),
    ...state.results.map((r) =>
      el(
        "div",
        {
          class: "rw" + (r.id === state.selectedId ? " sel" : ""),
          "data-id": r.id,
          onclick: () => selectSong(r.id),
        },
        el(
          "div",
          { class: "rt" },
          el("b", { title: r.title }, ...highlighted(r.title, r.titleRanges)),
          el("span", { class: "bg" }, el("i", { style: `background:${colorFor(r.category)}` }), shortCat(r.category))
        ),
        r.snippet
          ? el("div", { class: "sn" }, r.snippet.label ? `${r.snippet.label}: ` : "", ...highlighted(r.snippet.text, r.snippet.ranges))
          : null
      )
    )
  );
}

function shortCat(c) {
  return c.length > 14 ? c.slice(0, 13) + "…" : c;
}

/** Called when the user picks a song (click or arrow keys). */
function selectSong(id) {
  state.picked = true;
  state.selectedId = id;
  state.selectedPath = state.results.find((r) => r.id === id)?.path ?? null;
  state.expanded = new Set();
  document.querySelectorAll(".rw").forEach((n) => n.classList.toggle("sel", Number(n.dataset.id) === id));
  loadDetail();
}

function renderPreview() {
  const box = $("#preview");
  const d = state.detail;
  if (!d) {
    box.replaceChildren(el("div", { class: "empty" }, el("p", null, state.info ? "Select a song to preview it." : "")));
    return;
  }
  const matched = d.slides.filter((s) => s.matched).map((s) => s.index);
  const visible = new Set(state.expanded);
  if (!matched.length) d.slides.forEach((s) => visible.add(s.index));
  else for (const i of matched) [i - 1, i, i + 1].forEach((j) => j >= 0 && j < d.slides.length && visible.add(j));

  const kids = [];
  let gapStart = null;
  const flushGap = (end) => {
    if (gapStart == null) return;
    const from = gapStart, n = end - gapStart;
    const before = from === 0;
    const after = end === d.slides.length;
    const text = before ? `${n} earlier slide${n === 1 ? "" : "s"}` : after ? `${n} more slide${n === 1 ? "" : "s"}` : `${n} slide${n === 1 ? "" : "s"} hidden`;
    kids.push(
      el("button", { class: "more", onclick: () => { for (let i = from; i < end; i++) state.expanded.add(i); renderPreview(); } }, text)
    );
    gapStart = null;
  };
  d.slides.forEach((s, i) => {
    if (!visible.has(i)) {
      if (gapStart == null) gapStart = i;
      return;
    }
    flushGap(i);
    const hit = s.matched;
    kids.push(
      el(
        "div",
        { class: "sl" + (hit ? " hit" : matched.length ? "" : " plain"), "data-hit": hit ? "1" : null },
        el("div", { class: "lb" }, `${i + 1} / ${s.label || "Slide"}`),
        el("div", { class: "ln" }, ...highlighted(s.text, s.ranges))
      )
    );
  });
  flushGap(d.slides.length);

  let matchInfo = null;
  if (matched.length === 1) matchInfo = `Match on slide ${matched[0] + 1}`;
  else if (matched.length > 1) matchInfo = `Matches on slides ${matched.slice(0, 4).map((n) => n + 1).join(", ")}${matched.length > 4 ? "…" : ""}`;

  box.replaceChildren(
    el("h2", null, d.title),
    el(
      "div",
      { class: "mt" },
      el("span", { class: "bg" }, el("i", { style: `background:${colorFor(d.category)}` }), d.category),
      el("span", null, `${d.slides.length} slide${d.slides.length === 1 ? "" : "s"}`),
      matchInfo ? el("span", null, matchInfo) : null
    ),
    ...kids
  );
  const first = box.querySelector('[data-hit="1"]');
  if (first) first.scrollIntoView({ block: "center" });
  else box.scrollTop = 0;
}

function renderStatus() {
  const i = state.info;
  $("#st-right").textContent = i
    ? `${i.songs.toLocaleString()} songs, ${i.slides.toLocaleString()} slides indexed in ${Math.round(i.buildMs)} ms`
    : "";
}

function renderWelcome() {
  $("#chips").replaceChildren();
  $("#results").replaceChildren();
  $("#preview").replaceChildren(
    el(
      "div",
      { class: "empty", style: "margin-top:60px" },
      el("h3", null, "Choose your library folder"),
      el("p", null, "Pick the folder that holds your ProPresenter .pro files, for example the Libraries folder."),
      el("button", { class: "btn pr", onclick: openSettings }, "Choose folder")
    )
  );
  $("#st-left").textContent = "No library selected";
  $("#st-right").textContent = "";
}

// ---------- settings dialog ----------
let draft = null;

function openSettings() {
  draft = JSON.parse(JSON.stringify(state.settings));
  drawSettings();
  $("#overlay").hidden = false;
}

function closeSettings() {
  $("#overlay").hidden = true;
  draft = null;
}

function toggle(label, on, set, opts = {}) {
  const b = el("button", { class: "tg", role: "switch", "aria-checked": String(on), "aria-label": label, disabled: !!opts.disabled });
  b.addEventListener("click", () => {
    on = !on;
    b.setAttribute("aria-checked", String(on));
    set(on);
  });
  return b;
}

function row(title, sub, control, soon) {
  return el(
    "div",
    { class: "r" },
    el("div", null, title, soon ? el("span", { class: "soon" }, "Coming soon") : null, sub ? el("small", null, sub) : null),
    control
  );
}

function sectionHead(ic, text) {
  return el("div", { class: "sh" }, icon(ic), text);
}

function relTime(secs) {
  if (!secs) return "never";
  const d = Math.max(0, Math.round(Date.now() / 1000 - secs));
  if (d < 10) return "just now";
  if (d < 60) return `${d} s ago`;
  if (d < 3600) return `${Math.floor(d / 60)} min ago`;
  return new Date(secs * 1000).toLocaleString();
}

function drawSettings(error) {
  const dlg = $("#dlg");
  const counts = Object.fromEntries((state.info?.folders ?? []).map((f) => [f.path, f.files]));

  const folderRows = draft.folders.map((p, i) =>
    el(
      "div",
      { class: "fo" },
      icon("folder"),
      el("span", { class: "p", title: p }, p),
      counts[p] != null ? el("em", null, `${counts[p]} files`) : null,
      el("button", { "aria-label": "Remove folder", onclick: () => { draft.folders.splice(i, 1); drawSettings(); } }, icon("trash"))
    )
  );

  const themeSel = el(
    "select",
    { class: "sel-in", "aria-label": "Theme", onchange: (e) => { draft.theme = e.target.value; state.settings.theme = draft.theme; applyTheme(); } },
    ...[["dark", "Dark"], ["light", "Light"], ["system", "Match system"]].map(([v, t]) => el("option", { value: v, selected: draft.theme === v }, t))
  );
  const size = el("span", { style: "font-size:12px;color:var(--mt);min-width:32px" }, `${draft.textSize} px`);
  const slider = el("input", {
    class: "rg", type: "range", min: 12, max: 28, step: 1, value: draft.textSize, "aria-label": "Preview text size",
    oninput: (e) => { draft.textSize = Number(e.target.value); size.textContent = `${draft.textSize} px`; document.documentElement.style.setProperty("--pv-size", `${draft.textSize}px`); },
  });

  const info = state.info;
  dlg.replaceChildren(
    el("div", { class: "hd" }, el("div", { class: "ic" }, icon("settings")), el("b", null, "Settings"),
      el("button", { class: "x", "aria-label": "Close", onclick: cancelSettings }, icon("x"))),
    el("div", { class: "sec" }, sectionHead("folder", "Library folders"), ...folderRows,
      el("button", { class: "btn", onclick: addFolder }, icon("plus"), "Add folder"),
      error ? el("div", { class: "err" }, error) : null),
    el("div", { class: "sec" }, sectionHead("search", "Search"),
      row("Ignore accents", "Case is always ignored", toggle("Ignore accents", draft.ignoreAccents, (v) => (draft.ignoreAccents = v))),
      row("Allow small typos", "Finds “hallelujha” when you type it that way", toggle("Allow small typos", draft.allowTypos, (v) => (draft.allowTypos = v))),
      row("Skip files with no text", "Hides media-only files like Blank and Logo", toggle("Skip files with no text", draft.skipEmpty, (v) => (draft.skipEmpty = v)))),
    el("div", { class: "sec" }, sectionHead("database", "Index"),
      row("Update automatically", "Reindexes when files in the folders change", toggle("Update automatically", draft.autoUpdate, (v) => (draft.autoUpdate = v))),
      row("Last indexed",
        info ? `${relTime(info.builtAt)}. ${info.slides.toLocaleString()} slides in ${Math.round(info.buildMs)} ms` : "Not indexed yet",
        el("button", { class: "btn", onclick: doRebuild }, icon("refresh"), "Rebuild index"))),
    el("div", { class: "sec" }, sectionHead("palette", "Appearance"),
      row("Theme", null, themeSel), row("Preview text size", null, el("div", { style: "display:flex;align-items:center;gap:10px" }, slider, size))),
    el("div", { class: "ft" }, el("span", null, "Version 0.1.0"),
      el("div", { style: "display:flex;gap:8px" }, el("button", { class: "btn gh", onclick: cancelSettings }, "Cancel"), el("button", { class: "btn pr", onclick: saveSettings }, "Save")))
  );
}

async function addFolder() {
  try {
    const picked = await tauri.dialog.open({ directory: true, multiple: false, title: "Choose a library folder" });
    if (picked && !draft.folders.includes(picked)) {
      draft.folders.push(picked);
      drawSettings();
    }
  } catch (e) {
    drawSettings(String(e));
  }
}

function cancelSettings() {
  applyTheme();
  closeSettings();
}

async function doRebuild() {
  try {
    state.info = await invoke("rebuild");
    assignColors(state.info.categories);
    renderStatus();
    drawSettings();
    runSearch();
  } catch (e) {
    drawSettings(String(e));
  }
}

async function saveSettings() {
  try {
    const info = await invoke("save_settings", { settings: draft });
    state.settings = draft;
    state.info = info;
    applyTheme();
    closeSettings();
    afterIndex();
  } catch (e) {
    drawSettings(String(e));
  }
}

function afterIndex() {
  if (!state.info || !state.settings.folders.length) {
    renderWelcome();
    return;
  }
  assignColors(state.info.categories);
  if (state.category && !state.info.categories.some((c) => c.name === state.category)) state.category = null;
  renderStatus();
  runSearch();
}

// ---------- boot ----------
function bindKeys() {
  const q = $("#q");
  $("#kbd").textContent = /Mac|iPhone|iPad/.test(navigator.platform) ? "⌘ K" : "Ctrl K";
  q.addEventListener("input", () => { state.query = q.value; state.picked = false; scheduleSearch(); });
  document.addEventListener("keydown", (e) => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") { e.preventDefault(); q.focus(); q.select(); return; }
    if (e.key === "Escape") {
      if (!$("#overlay").hidden) cancelSettings();
      else if (state.query) { q.value = ""; state.query = ""; state.picked = false; runSearch(); }
      return;
    }
    if (!$("#overlay").hidden) return;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      const i = state.results.findIndex((r) => r.id === state.selectedId);
      const n = Math.min(state.results.length - 1, Math.max(0, i + (e.key === "ArrowDown" ? 1 : -1)));
      if (state.results[n]) {
        e.preventDefault();
        selectSong(state.results[n].id);
        document.querySelector(".rw.sel")?.scrollIntoView({ block: "nearest" });
      }
    }
  });
  $("#overlay").addEventListener("mousedown", (e) => { if (e.target.id === "overlay") cancelSettings(); });
  $("#open-settings").addEventListener("click", openSettings);
  document.querySelectorAll("[data-icon]").forEach((n) => n.replaceWith(icon(n.dataset.icon)));
  matchMedia("(prefers-color-scheme: light)").addEventListener("change", () => state.settings?.theme === "system" && applyTheme());
}

let flashTimer;
function onIndexUpdated(info) {
  state.info = info;
  afterIndex();
  if (draft) drawSettings();
  $("#st-right").textContent = "Library changed. Index updated.";
  clearTimeout(flashTimer);
  flashTimer = setTimeout(renderStatus, 3500);
}

async function boot() {
  bindKeys();
  tauri.event.listen("index-updated", (e) => onIndexUpdated(e.payload));
  try {
    const init = await invoke("init");
    state.settings = init.settings;
    state.info = init.info;
    applyTheme();
    afterIndex();
  } catch (e) {
    $("#preview").replaceChildren(el("div", { class: "empty" }, el("h3", null, "Couldn't start"), el("p", null, String(e))));
  }
  $("#q").focus();
}

boot();
