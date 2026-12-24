// The save slot, for the Rust side in crates/game/src/storage.rs.
//
// Rust passes raw bytes through wasm memory. localStorage only holds text,
// so the bytes are stored as a hex string. Errors are returned as codes,
// never thrown: Safari throws on setItem in some private-browsing modes.
"use strict";

(function () {
  // Creative mode (`?criativo` in the address) plays on its own save, so
  // play testing never touches the real game.
  const CREATIVE = new URLSearchParams(window.location.search).has("criativo");
  const KEY = CREATIVE ? "babygame.save.criativo" : "babygame.save";
  const ERROR_UNAVAILABLE = -1;
  const ERROR_MALFORMED = -2;

  function read(pointer, capacity) {
    let text;
    try {
      text = window.localStorage.getItem(KEY);
    } catch (error) {
      return ERROR_UNAVAILABLE;
    }
    if (text === null) {
      return 0;
    }
    if (text.length % 2 !== 0 || text.length / 2 > capacity || !/^[0-9a-f]*$/.test(text)) {
      return ERROR_MALFORMED;
    }
    const length = text.length / 2;
    const bytes = new Uint8Array(wasm_memory.buffer, pointer, length);
    for (let index = 0; index < length; index++) {
      bytes[index] = parseInt(text.substr(index * 2, 2), 16);
    }
    return length;
  }

  function write(pointer, length) {
    const bytes = new Uint8Array(wasm_memory.buffer, pointer, length);
    let text = "";
    for (let index = 0; index < length; index++) {
      text += bytes[index].toString(16).padStart(2, "0");
    }
    try {
      window.localStorage.setItem(KEY, text);
      return 0;
    } catch (error) {
      return ERROR_UNAVAILABLE;
    }
  }

  miniquad_add_plugin({
    name: "babygame_storage",
    version: 2,
    register_plugin: function (importObject) {
      importObject.env.babygame_storage_read = read;
      importObject.env.babygame_storage_write = write;
      importObject.env.babygame_storage_creative = () => (CREATIVE ? 1 : 0);
    },
  });
})();
