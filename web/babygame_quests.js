// The quest menu, for the Rust side in crates/game/src/quests.rs.
//
// This file only draws and collects taps. Rust owns the quests: it sends
// the whole state as JSON after every change (show), and polls the actions
// queued here (poll). Nothing here is saved; the game saves.
//
// Actions are bytes: op u8 | quest id u32 LE | stars u8 | title UTF-8.
"use strict";

(function () {
  const OP_ADD = 1;
  const OP_EDIT = 2;
  const OP_COMPLETE = 3;
  const OP_DELETE = 4;
  // Must match QUEST_TITLE_BYTES_MAX in crates/core/src/constants.rs.
  const TITLE_BYTES_MAX = 80;
  const REWARDS = [10, 25, 50];
  const IMPORTANCE = ["Tranquilo", "Importante", "Muito importante"];
  const CONFIRM_TIMEOUT_MS = 4000;
  const TOAST_MS = 2600;

  const encoder = new TextEncoder();
  const decoder = new TextDecoder();
  const queue = [];

  // What Rust last sent.
  let state = { coins: 0, completed: 0, quests: [] };
  // "closed" | "list" | "form"
  let view = "closed";
  // The form: null for a new quest, else the id being edited.
  let editingId = null;
  let formStars = 2;
  let confirmingId = null;
  let confirmTimer = null;
  let deleteArmed = false;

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

  // The currency: a pink bunny head. A fixed SVG string, nothing from the
  // player goes in it, so innerHTML is safe here.
  const BUNNY_SVG =
    '<svg viewBox="0 0 32 32" aria-hidden="true" focusable="false">' +
    '<g fill="#ffa9c9" stroke="#b8245a" stroke-width="1.7" stroke-linejoin="round">' +
    '<ellipse cx="11" cy="9.5" rx="3.7" ry="8" transform="rotate(-12 11 9.5)"/>' +
    '<ellipse cx="21" cy="9.5" rx="3.7" ry="8" transform="rotate(12 21 9.5)"/>' +
    '<ellipse cx="16" cy="21.5" rx="11" ry="8.8"/></g>' +
    '<g fill="#ffe0ec"><ellipse cx="11" cy="10" rx="1.6" ry="5" transform="rotate(-12 11 10)"/>' +
    '<ellipse cx="21" cy="10" rx="1.6" ry="5" transform="rotate(12 21 10)"/></g>' +
    '<g fill="#3b1f30"><circle cx="12" cy="20.5" r="1.6"/><circle cx="20" cy="20.5" r="1.6"/></g>' +
    '<g fill="#fff"><circle cx="12.5" cy="20" r="0.5"/><circle cx="20.5" cy="20" r="0.5"/></g>' +
    '<g fill="#ff6fa3" opacity="0.6"><ellipse cx="9" cy="24.3" rx="2.1" ry="1.2"/>' +
    '<ellipse cx="23" cy="24.3" rx="2.1" ry="1.2"/></g>' +
    '<ellipse cx="16" cy="23" rx="1.1" ry="0.75" fill="#b8245a"/></svg>';

  function bunny() {
    const icon = element("span", { class: "q-bunny" });
    icon.innerHTML = BUNNY_SVG;
    return icon;
  }

  // Twinkling sparkles at fixed spots around an element: [left, top, size
  // in px, delay in s]. Fixed, not random, so the layout never jumps.
  function sparkles(spots) {
    return spots.map(([left, top, size, delay]) =>
      element("span", {
        class: "q-sparkle",
        "aria-hidden": "true",
        text: "✦",
        style: `left:${left}px;top:${top}px;--size:${size}px;--delay:${delay}s;--speed:${2 + delay}s`,
      })
    );
  }

  const BURST_PIECES = ["★", "✦", "♥", "✦", "★", "♥", "✦", "★", "♥", "✦", "★", "♥", "✦", "★"];
  const BURST_COLORS = ["#ff5c9a", "#ffb3cf", "#ffd166", "#ff8fb8", "#fff"];

  // Stars and hearts flying out from the middle of the screen.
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
            `--size:${18 + (index % 4) * 6}px;` +
            `--color:${BURST_COLORS[index % BURST_COLORS.length]}`,
        })
      );
    });
    document.body.append(container);
    setTimeout(() => container.remove(), 1300);
  }

  function starText(stars) {
    return "★".repeat(stars) + "☆".repeat(3 - stars);
  }

  // ------------------------------------------------------------- the DOM

  const coinsLabel = element("span", { class: "q-coins-value", text: "0" });
  const badge = element("span", { class: "q-badge", "aria-hidden": "true" });
  const openButton = element(
    "button",
    { class: "q-open q-wood", type: "button", "aria-label": "Missões", onclick: () => open("list") },
    [
      element("span", { class: "q-open-icon", "aria-hidden": "true", text: "📜" }),
      badge,
      ...sparkles([[-14, -6, 14, 0], [52, 44, 11, 0.8], [-10, 40, 9, 1.5]]),
    ]
  );
  const hud = element("div", { class: "q-hud" }, [
    element("div", { class: "q-coins q-paper", "aria-label": "Coelhinhas" }, [
      bunny(),
      coinsLabel,
    ]),
    openButton,
  ]);

  const list = element("ul", { class: "q-list" });
  const empty = element("p", {
    class: "q-empty q-paper q-taped",
    text: "Ainda não tem nenhuma missão, baby! Anota aqui algo que você quer fazer e ganha coelhinhas quando terminar.",
  });
  const panelCoins = element("p", { class: "q-summary q-paper" });
  const areaLine = element("p", { class: "q-summary q-area q-paper" });
  const listView = element("div", { class: "q-view" }, [
    panelCoins,
    areaLine,
    list,
    empty,
    element("button", {
      class: "q-primary q-new",
      type: "button",
      text: "+ Nova missão",
      onclick: () => openForm(null),
    }),
  ]);

  const titleInput = element("input", {
    id: "q-title",
    class: "q-input",
    type: "text",
    autocomplete: "off",
    enterkeyhint: "done",
    placeholder: "Lavar a louça",
  });
  const titleHint = element("p", { class: "q-hint", "aria-live": "polite" });
  const starButtons = [1, 2, 3].map((stars) =>
    element(
      "button",
      {
        class: "q-star-choice",
        type: "button",
        role: "radio",
        onclick: () => {
          formStars = stars;
          renderForm();
        },
      },
      [
        element("span", { class: "q-stars", "aria-hidden": "true", text: starText(stars) }),
        element("span", { class: "q-star-label", text: IMPORTANCE[stars - 1] }),
        element("span", { class: "q-star-reward" }, [bunny(), " " + REWARDS[stars - 1]]),
      ]
    )
  );
  const saveButton = element("button", {
    class: "q-primary",
    type: "submit",
    text: "Criar missão",
  });
  const deleteButton = element("button", {
    class: "q-danger",
    type: "button",
    text: "Apagar missão",
    onclick: onDelete,
  });
  const formHeading = element("h3", { class: "q-form-heading" });
  const form = element(
    "form",
    {
      class: "q-view q-form q-paper q-taped",
      novalidate: "",
      onsubmit: (event) => {
        event.preventDefault();
        submitForm();
      },
    },
    [
      formHeading,
      element("label", { for: "q-title", class: "q-label", text: "O que tem pra fazer?" }),
      titleInput,
      titleHint,
      element("p", { class: "q-label", id: "q-importance", text: "É importante?" }),
      element("div", { class: "q-star-choices", role: "radiogroup", "aria-labelledby": "q-importance" }, starButtons),
      element("div", { class: "q-form-buttons" }, [
        element("button", { class: "q-secondary", type: "button", text: "Deixa pra lá", onclick: () => setView("list") }),
        saveButton,
      ]),
      deleteButton,
    ]
  );

  const panel = element(
    "section",
    { class: "q-panel q-wood", role: "dialog", "aria-modal": "true", "aria-labelledby": "q-heading" },
    [
      element(
        "div",
        { class: "q-glitter", "aria-hidden": "true" },
        sparkles([
          [30, 300, 10, 0.2], [340, 220, 12, 1.4], [200, 520, 9, 0.7], [60, 690, 13, 1.9],
          [320, 610, 10, 0.4], [150, 820, 11, 1.1], [360, 900, 9, 1.6], [24, 1000, 12, 0.9],
          [260, 1080, 10, 0.3], [110, 420, 8, 2.1],
        ])
      ),
      element("header", { class: "q-header" }, [
        element("h2", { id: "q-heading", class: "q-paper", text: "Missões" }),
        ...sparkles([[4, 2, 16, 0], [150, 0, 12, 1.1], [168, 46, 10, 0.5], [92, 56, 9, 1.8]]),
        element("button", {
          class: "q-close",
          type: "button",
          "aria-label": "Fechar",
          text: "✕",
          onclick: close,
        }),
      ]),
      listView,
      form,
    ]
  );
  const backdrop = element("div", { class: "q-backdrop", onclick: close });
  const toast = element("div", { class: "q-toast", role: "status", "aria-live": "polite" });
  let toastTimer = null;

  // miniquad blocks paste on the whole window, for its own clipboard.
  // Stopping the event at the field lets the browser paste normally.
  titleInput.addEventListener("paste", (event) => event.stopPropagation());
  titleInput.addEventListener("input", renderTitleHint);
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && view !== "closed") {
      view === "form" ? setView("list") : close();
    }
  });

  function mount() {
    document.body.append(hud, backdrop, panel, toast);
    render();
  }

  // ----------------------------------------------------------- the views

  function open(next) {
    setView(next);
  }

  function close() {
    setView("closed");
    // Give the keyboard back to the game (arrows/WASD on a computer).
    const canvas = document.getElementById("glcanvas");
    if (canvas) {
      canvas.focus();
    }
  }

  function setView(next) {
    view = next;
    cancelConfirm();
    render();
  }

  function openForm(id) {
    editingId = id;
    deleteArmed = false;
    const quest = state.quests.find((q) => q.id === id);
    titleInput.value = quest ? quest.title : "";
    formStars = quest ? quest.stars : 2;
    setView("form");
    titleInput.focus();
  }

  function titleBytes() {
    return encoder.encode(titleInput.value.trim()).length;
  }

  function renderTitleHint() {
    const bytes = titleBytes();
    const tooLong = bytes > TITLE_BYTES_MAX;
    titleHint.textContent = tooLong
      ? "Eita, ficou grandão! Tenta um nome mais curtinho."
      : bytes > TITLE_BYTES_MAX - 15
        ? "cabem mais " + (TITLE_BYTES_MAX - bytes)
        : "";
    titleHint.classList.toggle("q-hint-error", tooLong);
    saveButton.disabled = bytes === 0 || tooLong;
  }

  function renderForm() {
    formHeading.textContent = editingId === null ? "Nova missão" : "Editar missão";
    saveButton.textContent = editingId === null ? "Criar missão" : "Salvar";
    starButtons.forEach((button, index) => {
      const chosen = index + 1 === formStars;
      button.setAttribute("aria-checked", String(chosen));
      button.classList.toggle("q-chosen", chosen);
    });
    deleteButton.hidden = editingId === null;
    deleteButton.textContent = deleteArmed ? "Toca de novo pra apagar" : "Apagar missão";
    renderTitleHint();
  }

  function sortedQuests() {
    // Most important first; among equals, oldest first.
    return [...state.quests].sort((a, b) => b.stars - a.stars || a.id - b.id);
  }

  function renderList() {
    list.replaceChildren(
      ...sortedQuests().map((quest) => {
        const confirming = quest.id === confirmingId;
        const main = element(
          "button",
          {
            class: "q-item-main",
            type: "button",
            "aria-label": `Editar ${quest.title}, ${quest.stars} estrela${quest.stars > 1 ? "s" : ""}`,
            onclick: () => openForm(quest.id),
          },
          [
            element("span", { class: "q-item-title", text: quest.title }),
            element("span", { class: "q-item-meta" }, [
              element("span", { class: "q-stars", "aria-hidden": "true", text: starText(quest.stars) }),
              element("span", { class: "q-item-reward" }, [bunny(), " " + quest.reward]),
            ]),
          ]
        );
        const actions = confirming
          ? [
              element(
                "button",
                {
                  class: "q-done",
                  type: "button",
                  "aria-label": `Feito! Mais ${quest.reward} coelhinhas`,
                  onclick: () => {
                    cancelConfirm();
                    send(OP_COMPLETE, quest.id, 0, "");
                  },
                },
                [`Feito! +${quest.reward} `, bunny()]
              ),
              element("button", {
                class: "q-not-yet",
                type: "button",
                text: "Ainda não",
                onclick: () => {
                  cancelConfirm();
                  render();
                },
              }),
            ]
          : [
              element("button", {
                class: "q-check",
                type: "button",
                "aria-label": `Terminar ${quest.title}`,
                onclick: () => askConfirm(quest.id),
              }),
            ];
        return element("li", { class: "q-item q-paper q-taped" + (confirming ? " q-confirming" : "") }, [
          ...(confirming ? [] : actions),
          main,
          ...(confirming ? [element("div", { class: "q-confirm-row" }, actions)] : []),
        ]);
      })
    );
    empty.hidden = state.quests.length > 0;
    panelCoins.replaceChildren(
      bunny(),
      ` ${state.coins} ${state.coins === 1 ? "coelhinha" : "coelhinhas"}` +
        (state.completed > 0
          ? ` · ${state.completed} ${state.completed > 1 ? "missões feitas" : "missão feita"}`
          : "")
    );
    // Finished quests open the land, area by area.
    areaLine.textContent =
      state.stars_missing === null || state.stars_missing === undefined
        ? `Todas as ${state.areas} áreas abertas! ⭐`
        : `Área ${state.area} de ${state.areas} · faltam ${state.stars_missing} ⭐ pra abrir a próxima`;
  }

  function render() {
    coinsLabel.textContent = String(state.coins);
    badge.textContent = state.quests.length > 0 ? String(state.quests.length) : "";
    badge.hidden = state.quests.length === 0;
    openButton.setAttribute(
      "aria-label",
      `Missões, ${state.quests.length} pra fazer`
    );
    const isOpen = view !== "closed";
    panel.classList.toggle("q-visible", isOpen);
    backdrop.classList.toggle("q-visible", isOpen);
    // Any open menu hides the HUD (see quests.css).
    document.body.classList.toggle("q-open-quests", isOpen);
    listView.hidden = view !== "list";
    form.hidden = view !== "form";
    if (view === "list") {
      renderList();
    } else if (view === "form") {
      renderForm();
    }
  }

  // ------------------------------------------------------------- actions

  // Completing pays coins, so it takes two taps: a stray tap must not.
  function askConfirm(id) {
    cancelConfirm();
    confirmingId = id;
    confirmTimer = setTimeout(() => {
      confirmingId = null;
      render();
    }, CONFIRM_TIMEOUT_MS);
    render();
  }

  function cancelConfirm() {
    clearTimeout(confirmTimer);
    confirmTimer = null;
    confirmingId = null;
  }

  function submitForm() {
    const title = titleInput.value.trim();
    if (title.length === 0 || titleBytes() > TITLE_BYTES_MAX) {
      renderTitleHint();
      return;
    }
    if (editingId === null) {
      send(OP_ADD, 0, formStars, title);
    } else {
      send(OP_EDIT, editingId, formStars, title);
    }
    titleInput.blur();
    setView("list");
  }

  function onDelete() {
    if (!deleteArmed) {
      deleteArmed = true;
      renderForm();
      return;
    }
    send(OP_DELETE, editingId, 0, "");
    setView("list");
  }

  function send(op, id, stars, title) {
    const titleBytes = encoder.encode(title);
    const bytes = new Uint8Array(6 + titleBytes.length);
    bytes[0] = op;
    new DataView(bytes.buffer).setUint32(1, id, true);
    bytes[5] = stars;
    bytes.set(titleBytes, 6);
    queue.push(bytes);
  }

  // Parts are strings or nodes, so a toast can show the bunny icon.
  function showToast(...parts) {
    toast.replaceChildren(...parts);
    toast.classList.add("q-visible");
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => toast.classList.remove("q-visible"), TOAST_MS);
  }

  function onFeedback(feedback) {
    if (feedback === null) {
      return;
    }
    if (feedback.kind === "refused") {
      showToast(feedback.message);
      return;
    }
    if (!feedback.saved) {
      showToast("Ops, não deu pra salvar nesse aparelho. Isso pode sumir quando o jogo fechar.");
      return;
    }
    if (feedback.kind === "completed") {
      showToast(`Arrasou, baby! +${feedback.reward} `, bunny());
      burst();
    } else if (feedback.kind === "added") {
      showToast("Missão anotada!");
    }
  }

  // ------------------------------------------------- the Rust interface

  function show(pointer, length) {
    const json = decoder.decode(new Uint8Array(wasm_memory.buffer, pointer, length));
    state = JSON.parse(json);
    if (view === "form" && editingId !== null && !state.quests.some((q) => q.id === editingId)) {
      setView("list");
    }
    render();
    onFeedback(state.feedback);
  }

  function poll(pointer, capacity) {
    const bytes = queue.shift();
    if (bytes === undefined) {
      return 0;
    }
    if (bytes.length > capacity) {
      return -1;
    }
    new Uint8Array(wasm_memory.buffer, pointer, bytes.length).set(bytes);
    return bytes.length;
  }

  function isOpen() {
    return view === "closed" ? 0 : 1;
  }

  // Shared with the inventory menu (babygame_inventory.js), which puts its
  // button in the same HUD and uses the same look.
  window.babygameUi = { element, bunny, sparkles, burst, showToast, hud, openButton };

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", mount);
  } else {
    mount();
  }

  miniquad_add_plugin({
    name: "babygame_quests",
    version: 1,
    register_plugin: function (importObject) {
      importObject.env.babygame_quests_show = show;
      importObject.env.babygame_quests_poll = poll;
      importObject.env.babygame_quests_is_open = isOpen;
    },
  });
})();
