// The inventory menu (Inventário), for the Rust side in
// crates/game/src/inventory.rs. Loads after babygame_quests.js and uses its
// look and helpers (window.babygameUi); its button sits in the same HUD,
// next to the quest button.
//
// Like the quest menu, it holds no state of its own: Rust sends the gear
// as JSON after every change (show) and the mount button's state when it
// changes (showMount), and polls the taps queued here (poll).
//
// Actions are two bytes: op u8 | item id u8.
"use strict";

(function () {
  const OP_WEAR = 1;
  const OP_TAKE_OFF = 2;
  const OP_SUMMON = 3;
  const OP_PUT_AWAY = 4;
  const OP_MOUNT = 5;

  const MOUNT_HIDDEN = 0;
  const MOUNT_CAN = 1;
  const MOUNT_RIDING = 2;

  // Names and blurbs, by the item's key in the core's catalog
  // (crates/core/src/gear.rs). The game's voice: cute, informal, "baby".
  const ITEMS = {
    vestido_morango: { icon: "🍓", name: "Vestidinho de Morango", blurb: "Rosa com bolinhas brancas e um laço vermelhinho." },
    tutu_bailarina: { icon: "🩰", name: "Tutu de Bailarina", blurb: "Fofinho, rodado e cheio de babados." },
    quimono_zen: { icon: "🍵", name: "Quimono Zen", blurb: "Preto, calminho, com faixa verde-sálvia. Respira, baby." },
    tunica_lua: { icon: "🌑", name: "Túnica Lua Nova", blurb: "Preta com um círculo zen no peito, pra meditar no planetinha." },
    jaqueta_rock: { icon: "🎸", name: "Jaqueta Rock Rosa", blurb: "Couro preto, spikes rosa e saia xadrez. Metal, baby!" },
    vestido_gotico: { icon: "🖤", name: "Vestido Gótico Chiclete", blurb: "Preto com babados rosa-choque e choker de spikes." },
    bolsa_coracao: { icon: "👛", name: "Bolsinha de Coração", blurb: "Cabe um batom e muito amor." },
    pelucia_coelhinha: { icon: "🐰", name: "Pelúcia de Coelhinha", blurb: "Pra abraçar o dia todo." },
    mochila_morcego: { icon: "🦇", name: "Mochilinha de Morcego", blurb: "Com asinhas rosa. Gótica e fofa." },
    oculos_coracao: { icon: "💗", name: "Óculos de Coração", blurb: "Pra ver tudo cor-de-rosa." },
    sombrinha_renda: { icon: "☂️", name: "Sombrinha de Renda", blurb: "Nenhum solzinho vai te pegar." },
    bicicleta: { icon: "🚲", name: "Bicicleta com Cestinha", blurb: "Rapidinha e dá pulinho! Tem flores na cestinha." },
    patinete: { icon: "🛴", name: "Patinete Lilás", blurb: "Faz curvas fechadinhas e também dá pulinho." },
    carrinho_rosa: { icon: "🚗", name: "Carrinho Rosa", blurb: "O mais rápido de todos! Mas não pula." },
  };

  const TABS = [
    { kind: "outfit", label: "Roupinhas" },
    { kind: "accessory", label: "Acessórios" },
    { kind: "vehicle", label: "Veículos" },
  ];

  const decoder = new TextDecoder();
  const queue = [];

  // What Rust last sent.
  let state = { items: [], riding: false };
  let mountState = MOUNT_HIDDEN;
  let isOpenNow = false;
  let tab = "outfit";

  function about(item) {
    return ITEMS[item.key] || { icon: "✨", name: item.key, blurb: "" };
  }

  function mount() {
    const ui = window.babygameUi;
    if (!ui) {
      return;
    }
    const { element, sparkles } = ui;

    const openButton = element(
      "button",
      { class: "q-open q-wood i-open", type: "button", "aria-label": "Inventário", onclick: () => setOpen(true) },
      [
        element("span", { class: "q-open-icon", "aria-hidden": "true", text: "🎀" }),
        ...sparkles([[50, -8, 12, 0.4], [-12, 30, 10, 1.2]]),
      ]
    );
    ui.hud.insertBefore(openButton, ui.openButton);

    const tabButtons = TABS.map((t) =>
      element("button", {
        class: "i-tab",
        type: "button",
        role: "tab",
        text: t.label,
        onclick: () => {
          tab = t.kind;
          render();
        },
      })
    );
    const grid = element("ul", { class: "i-grid" });
    const hint = element("p", { class: "i-hint q-paper" });
    const panel = element(
      "section",
      { class: "q-panel q-wood i-panel", role: "dialog", "aria-modal": "true", "aria-labelledby": "i-heading" },
      [
        element("header", { class: "q-header" }, [
          element("h2", { id: "i-heading", class: "q-paper", text: "Inventário" }),
          ...sparkles([[6, 4, 14, 0.3], [170, 2, 11, 1.3], [120, 52, 9, 0.8]]),
          element("button", {
            class: "q-close",
            type: "button",
            "aria-label": "Fechar",
            text: "✕",
            onclick: () => setOpen(false),
          }),
        ]),
        element("div", { class: "i-tabs", role: "tablist" }, tabButtons),
        element("div", { class: "q-view" }, [hint, grid]),
      ]
    );
    const backdrop = element("div", { class: "q-backdrop", onclick: () => setOpen(false) });

    const mountButton = element("button", {
      class: "i-mount",
      type: "button",
      hidden: "",
      onclick: () => queue.push(new Uint8Array([OP_MOUNT, 0])),
    });

    document.addEventListener("keydown", (event) => {
      if (event.key === "Escape" && isOpenNow) {
        setOpen(false);
      }
    });

    document.body.append(backdrop, panel, mountButton);

    function setOpen(open) {
      isOpenNow = open;
      if (!open) {
        // Give the keyboard back to the game (arrows/WASD on a computer).
        const canvas = document.getElementById("glcanvas");
        if (canvas) {
          canvas.focus();
        }
      }
      render();
    }

    function vehicleOut() {
      return state.items.find((item) => item.kind === "vehicle" && item.out);
    }

    // The button on an item's card: what tapping it does now.
    function action(item) {
      if (item.kind !== "vehicle") {
        return item.out
          ? { label: "Tirar", op: OP_TAKE_OFF, style: "q-secondary" }
          : { label: "Usar", op: OP_WEAR, style: "q-primary" };
      }
      if (item.out && state.riding) {
        return { label: "Pilotando!", op: null, style: "q-secondary" };
      }
      if (item.out) {
        return { label: "Guardar", op: OP_PUT_AWAY, style: "q-secondary" };
      }
      if (state.riding) {
        return { label: "Chamar", op: null, style: "q-primary" };
      }
      return { label: "Chamar", op: OP_SUMMON, style: "q-primary" };
    }

    function hintText() {
      if (tab === "outfit") {
        return "Uma roupinha de cada vez. Toca em Usar pra trocar!";
      }
      if (tab === "accessory") {
        return "Escolhe um acessório pra combinar.";
      }
      if (state.riding) {
        return "Você tá pilotando! Desce primeiro pra trocar de veículo.";
      }
      return vehicleOut()
        ? "Seu veículo tá estacionado. Chega pertinho e toca em Subir!"
        : "Chama um veículo: ele aparece na sua frente, e aí é só subir!";
    }

    function render() {
      panel.classList.toggle("q-visible", isOpenNow);
      backdrop.classList.toggle("q-visible", isOpenNow);
      document.body.classList.toggle("q-open-inventory", isOpenNow);
      mountButton.hidden = mountState === MOUNT_HIDDEN;
      const vehicle = vehicleOut();
      const icon = vehicle ? about(vehicle).icon : "";
      mountButton.textContent = mountState === MOUNT_RIDING ? `Descer ${icon}` : `Subir! ${icon}`;
      mountButton.classList.toggle("i-mount-off", mountState === MOUNT_RIDING);
      if (!isOpenNow) {
        return;
      }
      TABS.forEach((t, index) => {
        const chosen = t.kind === tab;
        tabButtons[index].classList.toggle("i-tab-chosen", chosen);
        tabButtons[index].setAttribute("aria-selected", String(chosen));
      });
      hint.textContent = hintText();
      grid.replaceChildren(
        ...state.items
          .filter((item) => item.kind === tab && item.owned)
          .map((item) => {
            const { icon, name, blurb } = about(item);
            const next = action(item);
            const button = element("button", {
              class: `${next.style} i-action`,
              type: "button",
              text: next.label,
              "aria-label": `${next.label}: ${name}`,
              onclick: () => {
                if (next.op !== null) {
                  queue.push(new Uint8Array([next.op, item.id]));
                }
              },
            });
            if (next.op === null) {
              button.disabled = true;
            }
            return element("li", { class: "i-card q-paper q-taped" + (item.out ? " i-out" : "") }, [
              element("span", { class: "i-icon", "aria-hidden": "true", text: icon }),
              element("span", { class: "i-name", text: name }),
              element("span", { class: "i-blurb", text: blurb }),
              button,
            ]);
          })
      );
    }

    function onFeedback(feedback) {
      if (feedback === null) {
        return;
      }
      if (feedback.kind === "refused") {
        ui.showToast(feedback.message);
        return;
      }
      if (!feedback.saved) {
        ui.showToast("Ops, não deu pra salvar nesse aparelho. Isso pode sumir quando o jogo fechar.");
        return;
      }
      const item = state.items.find((i) => i.id === feedback.item);
      const name = item ? about(item).name : "";
      if (feedback.kind === "summoned") {
        // Back to the game, where the vehicle is waiting in front of her.
        setOpen(false);
        ui.showToast(`${name} chegou! Toca em Subir, baby.`);
      } else if (feedback.kind === "worn") {
        ui.showToast("Arrasou no look, baby!");
      }
    }

    ui.inventory = {
      show(json) {
        state = JSON.parse(json);
        render();
        onFeedback(state.feedback);
      },
      showMount(next) {
        mountState = next;
        render();
      },
    };
    render();
  }

  // ------------------------------------------------- the Rust interface

  // Rust may send the state before the page has finished loading; keep the
  // latest and hand it over once the menu exists.
  let pendingJson = null;
  let pendingMount = null;

  function show(pointer, length) {
    const json = decoder.decode(new Uint8Array(wasm_memory.buffer, pointer, length));
    const ui = window.babygameUi;
    if (ui && ui.inventory) {
      ui.inventory.show(json);
    } else {
      pendingJson = json;
    }
  }

  function showMount(next) {
    const ui = window.babygameUi;
    if (ui && ui.inventory) {
      ui.inventory.showMount(next);
    } else {
      pendingMount = next;
    }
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
    return isOpenNow ? 1 : 0;
  }

  function start() {
    mount();
    const ui = window.babygameUi;
    if (ui && ui.inventory) {
      if (pendingJson !== null) {
        ui.inventory.show(pendingJson);
      }
      if (pendingMount !== null) {
        ui.inventory.showMount(pendingMount);
      }
    }
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", start);
  } else {
    start();
  }

  miniquad_add_plugin({
    name: "babygame_inventory",
    version: 1,
    register_plugin: function (importObject) {
      importObject.env.babygame_inventory_show = show;
      importObject.env.babygame_inventory_show_mount = showMount;
      importObject.env.babygame_inventory_poll = poll;
      importObject.env.babygame_inventory_is_open = isOpen;
    },
  });
})();
