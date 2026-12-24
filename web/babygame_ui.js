// What the page's menus share (babygame_quests.js, babygame_inventory.js):
// building elements, the icons, the toast and the confetti, the action
// queue Rust polls, and the HUD words Rust sends (crates/game/src/hud.rs).
// Loads first; the scripts sit at the end of <body>, so the page exists.
"use strict";

(function () {
  const decoder = new TextDecoder();

  function element(tag, attributes, children) {
    const node = document.createElement(tag);
    for (const [name, value] of Object.entries(attributes || {})) {
      if (name === "text") {
        node.textContent = value;
      } else if (name.startsWith("on")) {
        node.addEventListener(name.slice(2), value);
      } else {
        node.setAttribute(name, value);
      }
    }
    for (const child of children || []) {
      node.append(child);
    }
    return node;
  }

  // Fixed SVG strings, nothing from the player goes in them, so innerHTML
  // is safe. Drawn with round joins and caps to match the rounded type.
  const ICONS = {
    // The currency: a pink bunny head.
    bunny:
      '<svg viewBox="0 0 32 32"><g fill="#ffb3cf" stroke="#b02a62" stroke-width="1.7" stroke-linejoin="round">' +
      '<ellipse cx="11" cy="9.5" rx="3.7" ry="8" transform="rotate(-12 11 9.5)"/>' +
      '<ellipse cx="21" cy="9.5" rx="3.7" ry="8" transform="rotate(12 21 9.5)"/>' +
      '<ellipse cx="16" cy="21.5" rx="11" ry="8.8"/></g>' +
      '<g fill="#ffe3ee"><ellipse cx="11" cy="10" rx="1.6" ry="5" transform="rotate(-12 11 10)"/>' +
      '<ellipse cx="21" cy="10" rx="1.6" ry="5" transform="rotate(12 21 10)"/></g>' +
      '<g fill="#4a1d3d"><circle cx="12" cy="20.5" r="1.6"/><circle cx="20" cy="20.5" r="1.6"/></g>' +
      '<g fill="#fff"><circle cx="12.5" cy="20" r="0.5"/><circle cx="20.5" cy="20" r="0.5"/></g>' +
      '<g fill="#ff7aa9" opacity="0.6"><ellipse cx="9" cy="24.3" rx="2.1" ry="1.2"/>' +
      '<ellipse cx="23" cy="24.3" rx="2.1" ry="1.2"/></g>' +
      '<ellipse cx="16" cy="23" rx="1.1" ry="0.75" fill="#b02a62"/></svg>',
    // The quest list: a note with ticked lines.
    quests:
      '<svg viewBox="0 0 32 32" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round">' +
      '<rect x="6" y="4.5" width="20" height="23" rx="6"/>' +
      '<path d="M11 12l2 2 3.5-3.5M19 12.5h2.5M11 20l2 2 3.5-3.5M19 20.5h2.5"/></svg>',
    // The inventory: a bow.
    bow:
      '<svg viewBox="0 0 32 32" fill="none" stroke="currentColor" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round">' +
      '<path d="M16 15.5C12 10 5 8.5 4.5 12.5s0 7 4 7.5 7.5-4.5 7.5-4.5zM16 15.5c4-5.5 11-7 11.5-3s0 7-4 7.5-7.5-4.5-7.5-4.5z"/>' +
      '<path d="M14.5 17.5L11 26M17.5 17.5L21 26"/><circle cx="16" cy="15.5" r="2.4" fill="currentColor"/></svg>',
  };

  function icon(name, className) {
    const node = element("span", { class: className || "q-icon", "aria-hidden": "true" });
    node.innerHTML = ICONS[name];
    return node;
  }

  function bunny() {
    return icon("bunny", "q-bunny");
  }

  // ------------------------------------------------------- feedback

  const toast = element("div", { class: "q-toast", role: "status", "aria-live": "polite" });
  const TOAST_MS = 2600;
  let toastTimer = null;

  // Parts are strings or nodes, so a toast can show the bunny icon.
  function showToast(...parts) {
    toast.replaceChildren(...parts);
    toast.classList.add("q-visible");
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => toast.classList.remove("q-visible"), TOAST_MS);
  }

  const NOT_SAVED = "Ops, não deu pra salvar nesse aparelho. Isso pode sumir quando o jogo fechar.";

  const BURST_PIECES = ["♥", "★", "♥", "●", "★", "♥", "●", "★", "♥", "●", "★", "♥", "●", "★"];
  const BURST_COLORS = ["#e2507f", "#ffb3cf", "#ffd36b", "#b9a1f5", "#ffffff"];

  // Hearts and stars flying out from the middle of the screen, once, when
  // a quest is done: the reward moment.
  function burst() {
    const container = element("div", { class: "q-burst", "aria-hidden": "true" });
    BURST_PIECES.forEach((piece, index) => {
      const angle = (index / BURST_PIECES.length) * 2 * Math.PI;
      const distance = 110 + (index % 3) * 45;
      container.append(
        element("span", {
          text: piece,
          style:
            `--dx:${Math.round(Math.cos(angle) * distance)}px;` +
            `--dy:${Math.round(Math.sin(angle) * distance)}px;` +
            `--spin:${(index % 2 ? 1 : -1) * (90 + index * 20)}deg;` +
            `--size:${16 + (index % 4) * 6}px;` +
            `--color:${BURST_COLORS[index % BURST_COLORS.length]}`,
        })
      );
    });
    document.body.append(container);
    setTimeout(() => container.remove(), 1300);
  }

  // Give the keyboard back to the game (arrows/WASD on a computer).
  function focusGame() {
    const canvas = document.getElementById("glcanvas");
    if (canvas) {
      canvas.focus();
    }
  }

  // ------------------------------------------------- Rust interface

  // Taps queued for Rust, which polls one per call into its buffer.
  function actionQueue() {
    const queue = [];
    return {
      push(bytes) {
        queue.push(bytes);
      },
      // The length copied; 0 if none is queued, -1 if it did not fit.
      poll(pointer, capacity) {
        const bytes = queue.shift();
        if (bytes === undefined) {
          return 0;
        }
        if (bytes.length > capacity) {
          return -1;
        }
        new Uint8Array(wasm_memory.buffer, pointer, bytes.length).set(bytes);
        return bytes.length;
      },
    };
  }

  function readJson(pointer, length) {
    return JSON.parse(decoder.decode(new Uint8Array(wasm_memory.buffer, pointer, length)));
  }

  // ------------------------------------------------------------ HUD

  // The buttons in the top-right corner; each menu adds its own.
  const hud = element("div", { class: "q-hud" });
  // News, the lap clock and hints, centered near the top.
  const lines = element("div", { class: "q-lines", role: "status", "aria-live": "polite" });
  const corner = element("div", { class: "q-corner" });

  function showHud(pointer, length) {
    const words = readJson(pointer, length);
    const shown = words.lines.map((text) => element("p", { class: "q-line", text }));
    if (words.note) {
      shown.unshift(element("p", { class: "q-line q-note", text: words.note }));
    }
    lines.replaceChildren(...shown);
    corner.replaceChildren(...(words.creative ? [element("span", { class: "q-tag", text: "modo criativo" })] : []));
  }

  document.body.append(hud, lines, corner, toast);

  window.babygameUi = {
    element,
    icon,
    bunny,
    showToast,
    NOT_SAVED,
    burst,
    focusGame,
    actionQueue,
    readJson,
    hud,
  };

  miniquad_add_plugin({
    name: "babygame_hud",
    version: 1,
    register_plugin: function (importObject) {
      importObject.env.babygame_hud_show = showHud;
    },
  });
})();
