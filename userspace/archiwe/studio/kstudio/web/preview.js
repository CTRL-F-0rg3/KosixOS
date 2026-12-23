"use strict";

const screenEl = document.getElementById("screen");
const layersEl = document.getElementById("layers");
const tipEl = document.getElementById("tip");
const projectCss = document.getElementById("project");
const fontsCss = document.getElementById("fonts");
let studio = null;
let screenSize = [1280, 800];
let dragging = null;

new QWebChannel(qt.webChannelTransport, channel => {
  studio = channel.objects.studio;
  studio.ready();
});

function send(event) {
  if (studio) studio.event(JSON.stringify(event));
}

function fit() {
  const [w, h] = screenSize;
  const scale = Math.min((innerWidth - 24) / w, (innerHeight - 24) / h, 1);
  screenEl.style.width = w + "px";
  screenEl.style.height = h + "px";
  screenEl.style.transform = `scale(${scale})`;
  screenEl.dataset.scale = scale;
}

addEventListener("resize", fit);

function focusedInput() {
  const el = document.activeElement;
  if (!el || el.tagName !== "INPUT") return null;
  const owner = el.closest("[data-bind]");
  return owner ? { key: owner.dataset.bind, start: el.selectionStart, end: el.selectionEnd } : null;
}

window.kosix = {
  fonts(css) {
    fontsCss.textContent = css;
  },
  update(state) {
    if (state.css !== undefined) projectCss.textContent = state.css;
    if (state.screen) {
      screenSize = state.screen;
      fit();
    }
    if (state.wallpaper !== undefined) {
      screenEl.style.backgroundImage = state.wallpaper ? `url("${state.wallpaper}")` : "none";
    }
    document.documentElement.classList.toggle("light", !state.dark);
    if (state.accent) document.documentElement.style.setProperty("--accent", state.accent);
    else document.documentElement.style.removeProperty("--accent");
    if (state.html !== undefined) {
      const keep = focusedInput();
      layersEl.innerHTML = state.html;
      if (keep) {
        const input = layersEl.querySelector(`[data-bind="${keep.key}"] input`);
        if (input) {
          input.focus();
          input.setSelectionRange(keep.start, keep.end);
        }
      }
      hideTip();
    }
  },
};

function insideOf(el) {
  const names = [];
  for (let n = el; n && n !== screenEl; n = n.parentElement) {
    if (n.dataset && n.dataset.popup) names.push(n.dataset.popup);
    if (n.tagName === "K-LAUNCHER-VIEW") names.push("launcher");
  }
  return names;
}

function local(e) {
  const r = screenEl.getBoundingClientRect();
  const s = parseFloat(screenEl.dataset.scale || "1");
  return [(e.clientX - r.left) / s, (e.clientY - r.top) / s];
}

function sliderValue(el, e) {
  const r = el.getBoundingClientRect();
  const lo = +el.dataset.min, hi = +el.dataset.max;
  const t = Math.max(0, Math.min(1, (e.clientX - r.left) / r.width));
  return Math.round(lo + t * (hi - lo));
}

screenEl.addEventListener("mousedown", e => {
  if (e.button !== 0) return;
  const slider = e.target.closest("k-slider[data-bind]");
  if (slider) {
    dragging = slider.dataset.bind;
    send({ type: "value", key: dragging, value: sliderValue(slider, e) });
    e.preventDefault();
  }
});

addEventListener("mousemove", e => {
  if (dragging) {
    const slider = layersEl.querySelector(`k-slider[data-bind="${dragging}"]`);
    if (slider) send({ type: "value", key: dragging, value: sliderValue(slider, e) });
  }
  magnify(e);
  tooltip(e);
});

addEventListener("mouseup", () => { dragging = null; });

screenEl.addEventListener("click", e => {
  const t = e.target;
  const inside = insideOf(t);
  if (t.closest("k-slider")) return;
  if (t.tagName === "INPUT") return send({ type: "press", inside });
  const toggle = t.closest("k-toggle[data-bind]");
  if (toggle) return send({ type: "value", key: toggle.dataset.bind, value: !toggle.hasAttribute("data-on"), inside });
  const app = t.closest("[data-app]");
  if (app && app.tagName === "K-APP") return send({ type: "launch", app: app.dataset.app, inside });
  if (app) return send({ type: "dock", app: app.dataset.app, inside });
  if (t.closest("[data-launcher]")) return send({ type: "launcher", inside });
  const win = t.closest("k-window");
  if (win) return send({ type: "window", id: +win.dataset.win, inside });
  const clickable = t.closest("[data-click]");
  send({ type: "press", inside, key: clickable ? clickable.dataset.click : null });
});

screenEl.addEventListener("contextmenu", e => {
  e.preventDefault();
  const target = e.target.closest("[data-rclick]");
  send({ type: "press", inside: insideOf(e.target), key: target ? target.dataset.rclick : null });
});

screenEl.addEventListener("input", e => {
  const owner = e.target.closest("[data-bind]");
  if (owner) send({ type: "value", key: owner.dataset.bind, value: e.target.value });
});

addEventListener("keydown", e => {
  const inInput = e.target.tagName === "INPUT";
  if (inInput && e.key === "Enter") {
    const owner = e.target.closest("[data-bind]");
    send({ type: "value", key: owner.dataset.bind, value: e.target.value, submit: true });
    e.preventDefault();
    return;
  }
  if (e.key === "Escape") return send({ type: "escape" });
  if (e.key === "Meta" || e.key === "OS") return;
  const mods = [];
  if (e.metaKey) mods.push("LOGO");
  if (e.ctrlKey) mods.push("CTRL");
  if (e.altKey) mods.push("ALT");
  if (e.shiftKey) mods.push("SHIFT");
  if (!mods.length || (inInput && !e.metaKey)) return;
  let key = e.key.length === 1 ? e.key.toUpperCase() : e.key.toUpperCase();
  if (e.code.startsWith("Digit")) key = e.code.slice(5);
  if (e.code.startsWith("Key")) key = e.code.slice(3);
  send({ type: "key", combo: [...mods, key].join("+") });
  e.preventDefault();
});

addEventListener("keyup", e => {
  if ((e.key === "Meta" || e.key === "OS") && !e.ctrlKey && !e.altKey) send({ type: "super" });
});

function magnify(e) {
  const dock = layersEl.querySelector("k-dock");
  if (!dock) return;
  const tile = parseFloat(getComputedStyle(dock).getPropertyValue("--tile")) || 48;
  const extra = +dock.dataset.magnify || 0;
  const vertical = dock.dataset.edge === "left" || dock.dataset.edge === "right";
  const box = dock.getBoundingClientRect();
  const near = e.clientX >= box.left - 40 && e.clientX <= box.right + 40 && e.clientY >= box.top - 60 && e.clientY <= box.bottom + 40;
  for (const slot of dock.querySelectorAll("k-slot")) {
    let size = tile;
    if (near) {
      const r = slot.getBoundingClientRect();
      const d = vertical ? Math.abs(e.clientY - (r.top + r.height / 2)) : Math.abs(e.clientX - (r.left + r.width / 2));
      const s = parseFloat(screenEl.dataset.scale || "1");
      const falloff = Math.max(0, 1 - d / s / (tile * 2.5));
      size = tile + extra * falloff * falloff;
    }
    slot.style.width = slot.style.height = size + "px";
  }
}

function hideTip() {
  tipEl.style.display = "none";
}

function tooltip(e) {
  const owner = e.target.closest && e.target.closest("[data-tip]");
  if (!owner || !screenEl.contains(owner)) return hideTip();
  tipEl.textContent = owner.dataset.tip;
  tipEl.style.display = "block";
  const [x, y] = local(e);
  const w = tipEl.offsetWidth;
  tipEl.style.left = Math.max(4, Math.min(screenSize[0] - w - 4, x - w / 2)) + "px";
  tipEl.style.top = (y > screenSize[1] - 80 ? y - 40 : y + 22) + "px";
}
