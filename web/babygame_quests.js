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
  const IMPORTANCE = ["A little", "Important", "Very important"];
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

  function starText(stars) {
    return "★".repeat(stars) + "☆".repeat(3 - stars);
  }

  // ------------------------------------------------------------- the DOM

  const coinsLabel = element("span", { class: "q-coins-value", text: "0" });
  const badge = element("span", { class: "q-badge", "aria-hidden": "true" });
  const openButton = element(
    "button",
    { class: "q-open", type: "button", "aria-label": "Quests", onclick: () => open("list") },
    [element("span", { class: "q-open-icon", "aria-hidden": "true", text: "📜" }), badge]
  );
  const hud = element("div", { class: "q-hud" }, [
    element("div", { class: "q-coins", "aria-label": "Coins" }, [
      element("span", { "aria-hidden": "true", text: "🪙" }),
      coinsLabel,
    ]),
    openButton,
  ]);

  const list = element("ul", { class: "q-list" });
  const empty = element("p", {
    class: "q-empty",
    text: "No quests yet. Add something you want to get done, and earn coins for doing it.",
  });
  const panelCoins = element("p", { class: "q-summary" });
  const listView = element("div", { class: "q-view" }, [
    panelCoins,
    list,
    empty,
    element("button", {
      class: "q-primary q-new",
      type: "button",
      text: "+ New quest",
      onclick: () => openForm(null),
    }),
  ]);

  const titleInput = element("input", {
    id: "q-title",
    class: "q-input",
    type: "text",
    autocomplete: "off",
    enterkeyhint: "done",
    placeholder: "Do the dishes",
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
        element("span", { class: "q-star-reward", text: "🪙 " + REWARDS[stars - 1] }),
      ]
    )
  );
  const saveButton = element("button", {
    class: "q-primary",
    type: "submit",
    text: "Add quest",
  });
  const deleteButton = element("button", {
    class: "q-danger",
    type: "button",
    text: "Delete quest",
    onclick: onDelete,
  });
  const formHeading = element("h3", { class: "q-form-heading" });
  const form = element(
    "form",
    {
      class: "q-view q-form",
      novalidate: "",
      onsubmit: (event) => {
        event.preventDefault();
        submitForm();
      },
    },
    [
      formHeading,
      element("label", { for: "q-title", class: "q-label", text: "What needs doing?" }),
      titleInput,
      titleHint,
      element("p", { class: "q-label", id: "q-importance", text: "How important is it?" }),
      element("div", { class: "q-star-choices", role: "radiogroup", "aria-labelledby": "q-importance" }, starButtons),
      element("div", { class: "q-form-buttons" }, [
        element("button", { class: "q-secondary", type: "button", text: "Cancel", onclick: () => setView("list") }),
        saveButton,
      ]),
      deleteButton,
    ]
  );

  const panel = element(
    "section",
    { class: "q-panel", role: "dialog", "aria-modal": "true", "aria-labelledby": "q-heading" },
    [
      element("header", { class: "q-header" }, [
        element("h2", { id: "q-heading", text: "Quests" }),
        element("button", {
          class: "q-close",
          type: "button",
          "aria-label": "Close",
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
      ? "That's too long. Try a shorter name."
      : bytes > TITLE_BYTES_MAX - 15
        ? TITLE_BYTES_MAX - bytes + " left"
        : "";
    titleHint.classList.toggle("q-hint-error", tooLong);
    saveButton.disabled = bytes === 0 || tooLong;
  }

  function renderForm() {
    formHeading.textContent = editingId === null ? "New quest" : "Edit quest";
    saveButton.textContent = editingId === null ? "Add quest" : "Save";
    starButtons.forEach((button, index) => {
      const chosen = index + 1 === formStars;
      button.setAttribute("aria-checked", String(chosen));
      button.classList.toggle("q-chosen", chosen);
    });
    deleteButton.hidden = editingId === null;
    deleteButton.textContent = deleteArmed ? "Tap again to delete" : "Delete quest";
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
            "aria-label": `Edit ${quest.title}, ${quest.stars} star${quest.stars > 1 ? "s" : ""}`,
            onclick: () => openForm(quest.id),
          },
          [
            element("span", { class: "q-item-title", text: quest.title }),
            element("span", { class: "q-item-meta" }, [
              element("span", { class: "q-stars", "aria-hidden": "true", text: starText(quest.stars) }),
              element("span", { class: "q-item-reward", text: "🪙 " + quest.reward }),
            ]),
          ]
        );
        const actions = confirming
          ? [
              element("button", {
                class: "q-done",
                type: "button",
                text: `Done! +${quest.reward} 🪙`,
                onclick: () => {
                  cancelConfirm();
                  send(OP_COMPLETE, quest.id, 0, "");
                },
              }),
              element("button", {
                class: "q-not-yet",
                type: "button",
                text: "Not yet",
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
                "aria-label": `Complete ${quest.title}`,
                onclick: () => askConfirm(quest.id),
              }),
            ];
        return element("li", { class: "q-item" + (confirming ? " q-confirming" : "") }, [
          ...(confirming ? [] : actions),
          main,
          ...(confirming ? [element("div", { class: "q-confirm-row" }, actions)] : []),
        ]);
      })
    );
    empty.hidden = state.quests.length > 0;
    panelCoins.textContent =
      `🪙 ${state.coins} coins` +
      (state.completed > 0 ? ` · ${state.completed} quest${state.completed > 1 ? "s" : ""} done` : "");
  }

  function render() {
    coinsLabel.textContent = String(state.coins);
    badge.textContent = state.quests.length > 0 ? String(state.quests.length) : "";
    badge.hidden = state.quests.length === 0;
    openButton.setAttribute(
      "aria-label",
      `Quests, ${state.quests.length} open`
    );
    const isOpen = view !== "closed";
    panel.classList.toggle("q-visible", isOpen);
    backdrop.classList.toggle("q-visible", isOpen);
    hud.hidden = isOpen;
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

  function showToast(text) {
    toast.textContent = text;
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
      showToast("Couldn't save on this device, so this may be lost when the game closes.");
      return;
    }
    if (feedback.kind === "completed") {
      showToast(`Quest complete! +${feedback.reward} 🪙`);
    } else if (feedback.kind === "added") {
      showToast("Quest added");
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
