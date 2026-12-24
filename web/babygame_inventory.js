// The inventory menu (Inventário) and the village's house panels, for the
// Rust side in crates/game/src/inventory.rs. Loads after
// babygame_quests.js and uses its look and helpers (window.babygameUi);
// its button sits in the same HUD, next to the quest button.
//
// Like the quest menu, it holds no state of its own: Rust sends the state
// as JSON whenever it changes (show), the mount button's state (showMount),
// and once, every item's picture (thumbnail); it polls the taps queued
// here (poll). Prices, rules and refusals all come from the Rust side.
//
// Actions are three bytes: op u8 | a u8 | b u8 (see inventory.rs).
"use strict";

(function () {
  const OP_WEAR = 1;
  const OP_TAKE_OFF = 2;
  const OP_SUMMON = 3;
  const OP_PUT_AWAY = 4;
  const OP_MOUNT = 5;
  const OP_CALL_PET = 6;
  const OP_SEND_PET_HOME = 7;
  const OP_FEED = 8;
  const OP_ENTER = 9;
  const OP_LEAVE = 10;
  const OP_BUY = 11;
  const OP_BUY_TREATS = 12;
  const OP_PAINT = 13;
  const OP_UPGRADE = 14;
  const OP_PLACE = 15;
  const OP_REMOVE = 16;
  const OP_ROTATE = 17;
  const OP_PLANT = 18;
  const OP_DIG = 19;

  const MOUNT_HIDDEN = 0;
  const MOUNT_RIDING = 2;
  const MOUNT_FLYING = 3;
  const MOUNT_LANDING = 4;

  // Names, by the item's key in the core's catalog (crates/core/src/gear.rs).
  // The pictures come from the game itself.
  const NAMES = {
    vestido_morango: "Vestidinho de Morango",
    tutu_bailarina: "Tutu de Bailarina",
    quimono_zen: "Quimono Zen",
    tunica_lua: "Túnica Lua Nova",
    jaqueta_rock: "Jaqueta Rock Rosa",
    vestido_gotico: "Vestido Gótico Chiclete",
    bolsa_coracao: "Bolsinha de Coração",
    pelucia_coelhinha: "Pelúcia de Coelhinha",
    mochila_morcego: "Mochilinha de Morcego",
    oculos_coracao: "Óculos de Coração",
    sombrinha_renda: "Sombrinha de Renda",
    bicicleta: "Bicicleta com Cestinha",
    patinete: "Patinete Lilás",
    carrinho_rosa: "Carrinho Rosa",
    cama_nuvem: "Cama de Nuvem",
    sofa_coracao: "Sofá de Coração",
    mesinha_cha: "Mesinha de Chá",
    luminaria_lua: "Luminária de Lua",
    plantinha: "Plantinha",
    tapete_redondo: "Tapete Redondinho",
    estante_livros: "Estante de Livros",
    penteadeira: "Penteadeira",
    gatinho: "Gatinho",
    cachorrinho: "Cachorrinho",
    coelhinho: "Coelhinho",
    coleira_coracao: "Coleira de Coração",
    lacinho_pet: "Lacinho",
    capinha_pet: "Capinha de Bolinhas",
    chapeuzinho_pet: "Chapeuzinho de Festa",
    enxada: "Enxadinha de Jardim",
    aviaozinho_rosa: "Aviãozinho Rosa",
    biplano_lilas: "Biplano Lilás",
    jatinho_gotico: "Jatinho Gótico",
  };

  const PAINT_NAMES = {
    original: ["Original", "linear-gradient(135deg, #fff 0 45%, #ff8fb5 55%)"],
    rosa_choque: ["Rosa-choque", "#fa3a8f"],
    lilas: ["Lilás", "#c29ef9"],
    menta: ["Menta", "#8eebc7"],
    preto: ["Preto", "#222026"],
    azul_bebe: ["Azul-bebê", "#9eccff"],
  };

  const HOUSES = {
    casa: { title: "Minha Casinha", door: "Entrar em casa" },
    boutique: { title: "Boutique", door: "Entrar na Boutique" },
    garagem: { title: "Garagem", door: "Entrar na Garagem" },
    pet_shop: { title: "Pet Shop", door: "Entrar no Pet Shop" },
    acessorios: { title: "Ateliê de Acessórios", door: "Entrar no Ateliê" },
    hangar: { title: "Hangar", door: "Entrar no Hangar" },
  };

  const TABS = [
    { kinds: ["outfit"], label: "Roupinhas" },
    { kinds: ["accessory"], label: "Acessórios" },
    { kinds: ["vehicle"], label: "Veículos" },
    { kinds: ["pet", "pet_accessory"], label: "Bichinhos" },
  ];

  const decoder = new TextDecoder();
  const queue = [];
  // Item id -> data URL of its picture.
  const pictures = {};

  // What Rust last sent.
  let state = { items: [], home: [], paints: [], coins: 0, riding: false, inside: null, door: null };
  let mountState = MOUNT_HIDDEN;
  let isOpenNow = false;
  let tab = 0;
  // At home: the furniture spot being decorated.
  let chosenSlot = null;
  // At home: which menu is open, the wardrobe or the furniture one (null:
  // neither, she looks around the room).
  let homeMenu = null;

  function send(op, a, b) {
    queue.push(new Uint8Array([op, a || 0, b || 0]));
  }

  function nameOf(item) {
    return NAMES[item.key] || item.key;
  }

  function itemById(id) {
    return state.items.find((item) => item.id === id);
  }

  function coinsText(amount) {
    return `${amount} ${amount === 1 ? "coelhinha" : "coelhinhas"}`;
  }

  function mount() {
    const ui = window.babygameUi;
    if (!ui) {
      return;
    }
    const { element, sparkles } = ui;

    function picture(item) {
      const url = pictures[item.id];
      return url
        ? element("img", { class: "i-picture", src: url, alt: "" })
        : element("span", { class: "i-picture", "aria-hidden": "true" });
    }

    function button(label, style, op, a, b, enabled) {
      const node = element("button", {
        class: `${style} i-action`,
        type: "button",
        text: label,
        onclick: () => send(op, a, b),
      });
      if (enabled === false) {
        node.disabled = true;
      }
      return node;
    }

    // A card: the item's picture, its name, and whatever goes below.
    function card(item, below, out) {
      return element("li", { class: "i-card q-paper q-taped" + (out ? " i-out" : "") }, [
        picture(item),
        element("span", { class: "i-name", text: nameOf(item) }),
        ...below,
      ]);
    }

    // ------------------------------------------------------- the bag

    const openButton = element(
      "button",
      { class: "q-open q-wood i-open", type: "button", "aria-label": "Inventário", onclick: () => setOpen(true) },
      [
        element("span", { class: "q-open-icon", "aria-hidden": "true", text: "🎀" }),
        ...sparkles([[50, -8, 12, 0.4], [-12, 30, 10, 1.2]]),
      ]
    );
    ui.hud.insertBefore(openButton, ui.openButton);

    const tabButtons = TABS.map((t, index) =>
      element("button", {
        class: "i-tab",
        type: "button",
        role: "tab",
        text: t.label,
        onclick: () => {
          tab = index;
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

    // ------------------------------------------- buttons over the game

    const mountButton = element("button", {
      class: "i-mount",
      type: "button",
      hidden: "",
      onclick: () => send(OP_MOUNT),
    });
    const doorButton = element("button", {
      class: "i-mount i-door",
      type: "button",
      hidden: "",
      onclick: () => {
        // The order of HOUSES is the core's house codes, from 1.
        const code = Object.keys(HOUSES).indexOf(state.door) + 1;
        if (code > 0) {
          send(OP_ENTER, code);
        } else if (state.plot !== null && state.plot !== undefined) {
          send(state.growing === null ? OP_PLANT : OP_DIG, state.plot);
        }
      },
    });

    // ------------------------------------------------ a house's panel

    const houseTitle = element("h2", { id: "h-heading", class: "q-paper" });
    const houseCoins = element("span", { class: "h-coins q-paper" });
    const houseView = element("div", { class: "q-view h-view" });
    const housePanel = element(
      "section",
      { class: "q-panel q-wood h-panel", role: "dialog", "aria-labelledby": "h-heading" },
      [
        element("header", { class: "q-header" }, [
          houseTitle,
          houseCoins,
          element("button", {
            class: "q-secondary h-leave",
            type: "button",
            text: "Sair",
            onclick: () => send(OP_LEAVE),
          }),
        ]),
        houseView,
      ]
    );

    document.addEventListener("keydown", (event) => {
      if (event.key === "Escape" && isOpenNow) {
        setOpen(false);
      }
    });

    // At home, over the room: the wardrobe itself is a button, and so is
    // the one over the table. Rust sends where they are on screen.
    const wardrobeSpot = element(
      "button",
      {
        class: "h-spot h-wardrobe",
        type: "button",
        "aria-label": "Abrir o guarda-roupa",
        hidden: "",
        onclick: () => openHomeMenu("wardrobe"),
      },
      [element("span", { class: "h-spot-tag q-paper", text: "Guarda-roupa 👗" })]
    );
    const tableSpot = element("button", {
      class: "q-primary h-spot h-table",
      type: "button",
      text: "Decorar ✨",
      hidden: "",
      onclick: () => openHomeMenu("furniture"),
    });

    function openHomeMenu(menu) {
      homeMenu = homeMenu === menu ? null : menu;
      chosenSlot = null;
      houseView.scrollTop = 0;
      render();
    }

    function placeSpots() {
      const room = state.inside === "casa" ? state.room : null;
      wardrobeSpot.hidden = !room;
      tableSpot.hidden = !room;
      if (!room) {
        return;
      }
      const [left, top, right, bottom] = room.wardrobe;
      Object.assign(wardrobeSpot.style, {
        left: `${left * 100}%`,
        top: `${top * 100}%`,
        width: `${(right - left) * 100}%`,
        height: `${(bottom - top) * 100}%`,
      });
      wardrobeSpot.classList.toggle("h-spot-chosen", homeMenu === "wardrobe");
      Object.assign(tableSpot.style, { left: `${room.table[0] * 100}%`, top: `${room.table[1] * 100}%` });
      tableSpot.classList.toggle("h-spot-chosen", homeMenu === "furniture");
    }

    document.body.append(backdrop, panel, housePanel, wardrobeSpot, tableSpot, mountButton, doorButton);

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

    function petOut() {
      return state.items.find((item) => item.kind === "pet" && item.out);
    }

    function vehicleOut() {
      return state.items.find((item) => item.kind === "vehicle" && item.out);
    }

    // What tapping an item in the bag does now.
    function bagAction(item) {
      if (item.kind === "outfit") {
        return state.inside === "casa"
          ? item.out
            ? button("Tirar", "q-secondary", OP_TAKE_OFF, item.id)
            : button("Usar", "q-primary", OP_WEAR, item.id)
          : button(item.out ? "Vestindo" : "Usar", "q-secondary", 0, 0, 0, false);
      }
      if (item.kind === "accessory" || item.kind === "pet_accessory") {
        return item.out
          ? button("Tirar", "q-secondary", OP_TAKE_OFF, item.id)
          : button("Usar", "q-primary", OP_WEAR, item.id);
      }
      if (item.kind === "pet") {
        return item.out
          ? button("Mandar pra casa", "q-secondary", OP_SEND_PET_HOME)
          : button("Chamar", "q-primary", OP_CALL_PET, item.id, 0, state.inside === null);
      }
      if (item.out && state.riding) {
        return button("Pilotando!", "q-secondary", 0, 0, 0, false);
      }
      if (item.out) {
        return button("Guardar", "q-secondary", OP_PUT_AWAY);
      }
      return button("Chamar", "q-primary", OP_SUMMON, item.id, 0, !state.riding && state.inside === null);
    }

    function happiness(item) {
      const full = Math.round((item.happiness / state.happiness_max) * 5);
      return element("span", {
        class: "h-happy",
        "aria-label": `Felicidade ${item.happiness} de ${state.happiness_max}`,
        text: "♥".repeat(full) + "♡".repeat(5 - full),
      });
    }

    function hintText() {
      const kinds = TABS[tab].kinds;
      if (kinds.includes("outfit")) {
        return state.inside === "casa"
          ? "Uma roupinha de cada vez. Toca em Usar pra trocar!"
          : "Roupinha só se troca no guarda-roupa de casa.";
      }
      if (kinds.includes("accessory")) {
        return "Escolhe um acessório pra combinar.";
      }
      if (kinds.includes("pet")) {
        return petOut()
          ? `Petiscos: ${state.treats}. Dá um petisco pra deixar seu bichinho feliz!`
          : "Chama um bichinho pra passear com você!";
      }
      if (state.riding) {
        return "Você tá pilotando! Desce primeiro pra trocar de veículo.";
      }
      return vehicleOut()
        ? "Seu veículo tá estacionado. Chega pertinho e toca em Subir!"
        : "Chama um veículo: ele aparece na sua frente, e aí é só subir!";
    }

    function renderBag() {
      TABS.forEach((t, index) => {
        const chosen = index === tab;
        tabButtons[index].classList.toggle("i-tab-chosen", chosen);
        tabButtons[index].setAttribute("aria-selected", String(chosen));
      });
      hint.textContent = hintText();
      const owned = state.items.filter((item) => TABS[tab].kinds.includes(item.kind) && item.owned);
      grid.replaceChildren(
        ...owned.map((item) => {
          const below = [bagAction(item)];
          if (item.kind === "pet") {
            below.unshift(happiness(item));
            if (item.out) {
              below.push(button("Dar petisco", "q-primary", OP_FEED, 0, 0, state.treats > 0));
            }
          }
          return card(item, below, item.out);
        })
      );
      if (owned.length === 0) {
        grid.append(element("li", { class: "i-empty q-paper", text: "Nada aqui ainda. Tem nas lojinhas da vila!" }));
      }
    }

    // ------------------------------------------------- house contents

    function section(title, children) {
      return element("section", { class: "h-section" }, [
        element("h3", { class: "h-title q-paper", text: title }),
        ...children,
      ]);
    }

    function cardGrid(cards) {
      return element("ul", { class: "i-grid" }, cards);
    }

    // A shop card: buy it, or already hers.
    function shopCard(item) {
      const below = item.owned
        ? [element("span", { class: "h-owned", text: "Já é sua ♥" })]
        : [
            element("span", { class: "h-price", text: coinsText(item.price) }),
            button("Comprar", "q-primary", OP_BUY, item.id),
          ];
      return card(item, below, false);
    }

    // What the house she is in sells, of these kinds.
    function shop(kinds) {
      return cardGrid(
        state.items
          .filter((item) => item.shop === state.inside && kinds.includes(item.kind))
          .map(shopCard)
      );
    }

    // Her house: the wardrobe or the furniture menu, whichever she opened
    // by tapping the wardrobe or the button over the table.
    function home() {
      const back = element("button", {
        class: "q-secondary i-action h-back",
        type: "button",
        text: "← Voltar",
        onclick: () => openHomeMenu(null),
      });
      if (homeMenu === "wardrobe") {
        const outfits = state.items.filter((item) => item.kind === "outfit" && item.owned);
        return [
          back,
          section("Guarda-roupa", [
            outfits.length === 0
              ? element("p", { class: "i-hint q-paper", text: "Nenhuma roupinha ainda. Tem na Boutique!" })
              : cardGrid(outfits.map((item) => card(item, [bagAction(item)], item.out))),
          ]),
        ];
      }
      if (homeMenu === "furniture") {
        return [back, section("Decorar", decorate()), section("Loja de móveis", [shop(["furniture"])])];
      }
      return [
        element("p", {
          class: "i-hint q-paper h-welcome",
          text: "Que casinha linda! Toca no guarda-roupa pra trocar de roupinha, ou em Decorar ✨ em cima da mesa pra arrumar tudo.",
        }),
      ];
    }

    function decorate() {
      const slots = state.home.map((placed, slot) => {
        const item = placed ? itemById(placed[0]) : null;
        const chosen = slot === chosenSlot;
        return element(
          "button",
          {
            class: "h-slot q-paper" + (chosen ? " h-slot-chosen" : "") + (item ? " h-slot-full" : ""),
            type: "button",
            "aria-label": item ? `Cantinho ${slot + 1}: ${nameOf(item)}` : `Cantinho ${slot + 1}: vazio`,
            onclick: () => {
              chosenSlot = chosen ? null : slot;
              render();
            },
          },
          [item ? picture(item) : element("span", { class: "h-slot-empty", text: "+" })]
        );
      });
      const parts = [element("div", { class: "h-slots" }, slots)];
      if (chosenSlot === null) {
        parts.push(element("p", { class: "i-hint q-paper", text: "Toca num cantinho pra decorar." }));
        return parts;
      }
      if (state.home[chosenSlot]) {
        parts.push(
          element("div", { class: "h-row" }, [
            button("Girar ↻", "q-secondary", OP_ROTATE, chosenSlot),
            button("Guardar", "q-secondary", OP_REMOVE, chosenSlot),
          ])
        );
      }
      const furniture = state.items.filter((item) => item.kind === "furniture" && item.owned);
      parts.push(
        furniture.length === 0
          ? element("p", { class: "i-hint q-paper", text: "Você ainda não tem móveis. Compra aqui embaixo!" })
          : cardGrid(
              furniture.map((item) =>
                card(item, [button("Colocar aqui", "q-primary", OP_PLACE, item.id, chosenSlot)], item.out)
              )
            )
      );
      return parts;
    }

    function garage() {
      const cards = state.items
        .filter((item) => item.kind === "vehicle" && item.shop === state.inside)
        .map((item) => {
          if (!item.owned) {
            return shopCard(item);
          }
          const swatches = state.paints.map((key, paint) => {
            const [label, color] = PAINT_NAMES[key] || [key, "#fff"];
            const node = element("button", {
              class: "h-swatch" + (paint === item.paint ? " h-swatch-chosen" : ""),
              type: "button",
              style: `background: ${color}`,
              "aria-label": `Pintar de ${label} (${coinsText(state.paint_price)})`,
              title: label,
              onclick: () => send(OP_PAINT, item.id, paint),
            });
            if (paint === item.paint) {
              node.disabled = true;
            }
            return node;
          });
          const level = item.level;
          const upgrade =
            level < state.upgrade_prices.length
              ? button(
                  `Turbinar (${coinsText(state.upgrade_prices[level])})`,
                  "q-primary",
                  OP_UPGRADE,
                  item.id
                )
              : button("Turbinado no máximo!", "q-secondary", 0, 0, 0, false);
          return card(
            item,
            [
              element("span", { class: "h-price", text: `Pintura: ${coinsText(state.paint_price)}` }),
              element("div", { class: "h-swatches" }, swatches),
              element("span", { class: "h-level", text: "⚡".repeat(level + 1) }),
              upgrade,
            ],
            false
          );
        });
      return [section(state.inside === "hangar" ? "Aviões" : "Veículos", [cardGrid(cards)])];
    }

    function petShop() {
      const pet = petOut();
      const treats = [
        element("p", { class: "i-hint q-paper", text: `Você tem ${state.treats} petiscos.` }),
        element("div", { class: "h-row" }, [
          button(
            `${state.treat_pack} petiscos (${coinsText(state.treat_pack_price)})`,
            "q-primary",
            OP_BUY_TREATS
          ),
          ...(pet ? [button(`Dar petisco pro ${nameOf(pet)}`, "q-secondary", OP_FEED, 0, 0, state.treats > 0)] : []),
        ]),
      ];
      const bunny = state.items.find((item) => item.kind === "pet" && item.shop === null);
      const bunnyHint =
        bunny && !bunny.owned
          ? [element("p", { class: "i-hint q-paper", text: "O coelhinho não tá à venda: ele te espera lá no topo da montanha!" })]
          : [];
      return [
        section("Bichinhos", [shop(["pet"]), ...bunnyHint]),
        section("Acessórios pet", [shop(["pet_accessory"])]),
        section("Petiscos", treats),
      ];
    }

    function renderHouse() {
      const house = HOUSES[state.inside];
      houseTitle.textContent = house ? house.title : "";
      houseCoins.textContent = `🐰 ${state.coins}`;
      const contents =
        state.inside === "casa"
          ? home()
          : state.inside === "boutique"
            ? [section("Roupinhas", [shop(["outfit"])])]
            : state.inside === "acessorios"
              ? [section("Acessórios", [shop(["accessory"])])]
              : state.inside === "garagem" || state.inside === "hangar"
                ? garage()
                : petShop();
      const scroll = houseView.scrollTop;
      houseView.replaceChildren(...contents);
      houseView.scrollTop = scroll;
    }

    // ---------------------------------------------------------- render

    function render() {
      const inside = state.inside !== null;
      if (inside && isOpenNow) {
        isOpenNow = false;
      }
      if (!inside || state.inside !== "casa") {
        chosenSlot = null;
        homeMenu = null;
      }
      placeSpots();
      panel.classList.toggle("q-visible", isOpenNow);
      backdrop.classList.toggle("q-visible", isOpenNow);
      housePanel.classList.toggle("q-visible", inside);
      document.body.classList.toggle("q-open-inventory", isOpenNow);
      document.body.classList.toggle("q-open-house", inside);
      mountButton.hidden = mountState === MOUNT_HIDDEN;
      mountButton.textContent = {
        [MOUNT_RIDING]: "Descer",
        [MOUNT_FLYING]: "Pousar 🛬",
        [MOUNT_LANDING]: "Voar de novo 🛫",
      }[mountState] || "Subir!";
      mountButton.classList.toggle("i-mount-off", mountState !== MOUNT_HIDDEN && mountState !== 1);
      // At a door: go in. On a garden plot: plant, or dig up (pick, once
      // it bloomed).
      const house = HOUSES[state.door];
      const onPlot = !house && state.plot !== null && state.plot !== undefined;
      const gardenLabel =
        state.growing === null ? "Plantar florzinha 🌱" : state.growing >= 2 ? "Colher 🌸" : "Arrancar mudinha";
      doorButton.hidden = !house && !onPlot;
      doorButton.textContent = house ? house.door : onPlot ? gardenLabel : "";
      doorButton.classList.toggle("i-door-raised", !mountButton.hidden);
      if (inside) {
        renderHouse();
      }
      if (isOpenNow) {
        renderBag();
      }
    }

    function onFeedback(feedback) {
      if (feedback === null) {
        return;
      }
      if (feedback.kind === "refused") {
        ui.showToast(feedback.message);
        return;
      }
      if (feedback.saved === false) {
        ui.showToast("Ops, não deu pra salvar nesse aparelho. Isso pode sumir quando o jogo fechar.");
        return;
      }
      const item = itemById(feedback.item);
      const name = item ? nameOf(item) : "";
      const messages = {
        summoned: `${name} chegou! Toca em Subir, baby.`,
        worn: "Arrasou no look, baby!",
        pet_called: `${name} veio passear com você!`,
        fed: "Nham! Seu bichinho amou o petisco.",
        bought: item ? `${name} é sua! Tá no inventário.` : "Petiscos na bolsinha!",
        painted: "Pintura novinha!",
        upgraded: "Turbinado! Agora vai mais rápido.",
        placed: "Ficou lindo aqui!",
        planted: "Plantou! Volta daqui a pouquinho pra ver ela crescer.",
        dug: "Pronto, cantinho livre pra plantar de novo!",
      };
      if (feedback.kind === "summoned" || feedback.kind === "pet_called") {
        // Back to the game, where it is waiting by her.
        setOpen(false);
      }
      if (messages[feedback.kind]) {
        ui.showToast(messages[feedback.kind]);
      }
    }

    ui.inventory = {
      show(json) {
        const message = JSON.parse(json);
        state = message.state;
        render();
        onFeedback(message.feedback);
      },
      showMount(next) {
        mountState = next;
        render();
      },
      picture(id, url) {
        pictures[id] = url;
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
  const pendingPictures = [];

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

  function thumbnail(id, pointer, length, width, height) {
    const pixels = new Uint8ClampedArray(wasm_memory.buffer, pointer, length).slice();
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    canvas.getContext("2d").putImageData(new ImageData(pixels, width, height), 0, 0);
    const url = canvas.toDataURL("image/png");
    const ui = window.babygameUi;
    if (ui && ui.inventory) {
      ui.inventory.picture(id, url);
    } else {
      pendingPictures.push([id, url]);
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
    return isOpenNow || state.inside !== null ? 1 : 0;
  }

  function start() {
    mount();
    const ui = window.babygameUi;
    if (ui && ui.inventory) {
      for (const [id, url] of pendingPictures) {
        ui.inventory.picture(id, url);
      }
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
    version: 3,
    register_plugin: function (importObject) {
      importObject.env.babygame_inventory_show = show;
      importObject.env.babygame_inventory_show_mount = showMount;
      importObject.env.babygame_inventory_thumbnail = thumbnail;
      importObject.env.babygame_inventory_poll = poll;
      importObject.env.babygame_inventory_is_open = isOpen;
    },
  });
})();
