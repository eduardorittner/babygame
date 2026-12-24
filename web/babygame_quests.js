// The quest menu, for the Rust side in crates/game/src/quests.rs.
//
// This file only draws and collects taps. Rust owns the quests: it sends
// the whole state as JSON after every change (show), and polls the actions
// queued here (poll). Nothing here is saved; the game saves.
//
// Actions are bytes: op u8 | quest id u32 LE | stars u8 | title UTF-8.
"use strict";

(function () {
  const { element, icon, bunny, showToast, NOT_SAVED, burst, focusGame, actionQueue, readJson, hud } =
    window.babygameUi;

  const OP_ADD = 1;
  const OP_EDIT = 2;
  const OP_COMPLETE = 3;
  const OP_DELETE = 4;
  // Must match QUEST_TITLE_BYTES_MAX in crates/core/src/constants.rs.
  const TITLE_BYTES_MAX = 80;
  const REWARDS = [10, 25, 50];
  const IMPORTANCE = ["Tranquilo", "Importante", "Muito importante"];
  const CONFIRM_TIMEOUT_MS = 4000;

  const encoder = new TextEncoder();
  const actions = actionQueue();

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

  function starText(stars) {
    return "★".repeat(stars) + "☆".repeat(3 - stars);
  }

  // ------------------------------------------------------------- the DOM

  const coinsLabel = element("span", { class: "q-coins-value", text: "0" });
  const badge = element("span", { class: "q-badge", "aria-hidden": "true" });
  const openButton = element(
    "button",
    { class: "q-open", type: "button", "aria-label": "Missões", onclick: () => setView("list") },
    [icon("quests"), badge]
  );
  hud.append(element("div", { class: "q-coins", "aria-label": "Coelhinhas" }, [bunny(), coinsLabel]), openButton);

  const list = element("ul", { class: "q-list" });
  const empty = element("p", {
    class: "q-empty",
    text: "Ainda não tem nenhuma missão, baby! Anota aqui algo que você quer fazer e ganha coelhinhas quando terminar.",
  });
  const summary = element("p", { class: "q-summary" });
  const areaLine = element("p", { class: "q-summary q-area" });
  const listView = element("div", { class: "q-view" }, [
    element("div", { class: "q-summaries" }, [summary, areaLine]),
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
  const saveButton = element("button", { class: "q-primary", type: "submit", text: "Criar missão" });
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
      class: "q-view q-form",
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
    { class: "q-panel", role: "dialog", "aria-modal": "true", "aria-labelledby": "q-heading" },
    [
      element("header", { class: "q-header" }, [
        element("h2", { id: "q-heading", text: "Missões" }),
        element("button", { class: "q-close", type: "button", "aria-label": "Fechar", text: "✕", onclick: close }),
      ]),
      listView,
      form,
    ]
  );
  const backdrop = element("div", { class: "q-backdrop", onclick: close });
  document.body.append(backdrop, panel);

  // miniquad blocks paste on the whole window, for its own clipboard.
  // Stopping the event at the field lets the browser paste normally.
  titleInput.addEventListener("paste", (event) => event.stopPropagation());
  titleInput.addEventListener("input", renderTitleHint);
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && view !== "closed") {
      view === "form" ? setView("list") : close();
    }
  });

  // ----------------------------------------------------------- the views

  function close() {
    setView("closed");
    focusGame();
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

  function questItem(quest) {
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
    if (quest.id !== confirmingId) {
      const check = element("button", {
        class: "q-check",
        type: "button",
        "aria-label": `Terminar ${quest.title}`,
        onclick: () => askConfirm(quest.id),
      });
      return element("li", { class: "q-item" }, [check, main]);
    }
    const done = element(
      "button",
      {
        class: "q-done",
        type: "button",
        "aria-label": `Feito! Mais ${quest.reward} coelhinhas`,
        onclick: () => {
          cancelConfirm();
          actions.push(action(OP_COMPLETE, quest.id, 0, ""));
        },
      },
      [`Feito! +${quest.reward} `, bunny()]
    );
    const notYet = element("button", {
      class: "q-secondary q-not-yet",
      type: "button",
      text: "Ainda não",
      onclick: () => {
        cancelConfirm();
        render();
      },
    });
    return element("li", { class: "q-item q-confirming" }, [
      main,
      element("div", { class: "q-confirm-row" }, [done, notYet]),
    ]);
  }

  function renderList() {
    list.replaceChildren(...sortedQuests().map(questItem));
    empty.hidden = state.quests.length > 0;
    summary.replaceChildren(
      bunny(),
      ` ${state.coins} ${state.coins === 1 ? "coelhinha" : "coelhinhas"}` +
        (state.completed > 0
          ? ` · ${state.completed} ${state.completed > 1 ? "missões feitas" : "missão feita"}`
          : "")
    );
    // Finished quests open the land, area by area.
    areaLine.textContent =
      state.stars_missing === null || state.stars_missing === undefined
        ? `Todas as ${state.areas} áreas abertas! ★`
        : `Área ${state.area} de ${state.areas} · faltam ${state.stars_missing} ★ pra abrir a próxima`;
  }

  function render() {
    coinsLabel.textContent = String(state.coins);
    badge.textContent = String(state.quests.length);
    badge.hidden = state.quests.length === 0;
    openButton.setAttribute("aria-label", `Missões, ${state.quests.length} pra fazer`);
    const isOpen = view !== "closed";
    panel.classList.toggle("q-visible", isOpen);
    backdrop.classList.toggle("q-visible", isOpen);
    // Any open menu hides the HUD (see ui.css).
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
    actions.push(editingId === null ? action(OP_ADD, 0, formStars, title) : action(OP_EDIT, editingId, formStars, title));
    titleInput.blur();
    setView("list");
  }

  function onDelete() {
    if (!deleteArmed) {
      deleteArmed = true;
      renderForm();
      return;
    }
    actions.push(action(OP_DELETE, editingId, 0, ""));
    setView("list");
  }

  function action(op, id, stars, title) {
    const titleBytes = encoder.encode(title);
    const bytes = new Uint8Array(6 + titleBytes.length);
    bytes[0] = op;
    new DataView(bytes.buffer).setUint32(1, id, true);
    bytes[5] = stars;
    bytes.set(titleBytes, 6);
    return bytes;
  }

  function onFeedback(feedback) {
    if (feedback === null) {
      return;
    }
    if (feedback.kind === "refused") {
      showToast(feedback.message);
    } else if (!feedback.saved) {
      showToast(NOT_SAVED);
    } else if (feedback.kind === "completed") {
      showToast(`Arrasou, baby! +${feedback.reward} `, bunny());
      burst();
    } else if (feedback.kind === "added") {
      showToast("Missão anotada!");
    }
  }

  // ------------------------------------------------- the Rust interface

  function show(pointer, length) {
    state = readJson(pointer, length);
    if (view === "form" && editingId !== null && !state.quests.some((q) => q.id === editingId)) {
      setView("list");
    }
    render();
    onFeedback(state.feedback);
  }

  render();

  miniquad_add_plugin({
    name: "babygame_quests",
    version: 1,
    register_plugin: function (importObject) {
      importObject.env.babygame_quests_show = show;
      importObject.env.babygame_quests_poll = actions.poll;
      importObject.env.babygame_quests_is_open = () => (view === "closed" ? 0 : 1);
    },
  });
})();
