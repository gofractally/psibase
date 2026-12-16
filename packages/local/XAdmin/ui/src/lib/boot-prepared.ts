// WHAT THE PAGE'S WASM SAYS WHILE IT BUILDS A BOOT'S TRANSACTIONS (gofractally/psibase#2552).
//
// The wasm imports one function, `prepared(done, of)` (wasm/wit/world.wit, interface `progress`), and calls it as
// the building goes over the packages (wasm/src/lib.rs, `Prepared`). This file is what that import is bound to
// when the wasm is transpiled (package.json, `--map`). Whoever runs the building says where the count goes
// (`listenPrepared`: the worker, src/lib/boot-worker.ts); with nobody listening it goes nowhere.
//
// Nothing is imported here: the wasm's own module loads this one.
let listener: ((done: number, of: number) => void) | undefined;

export const listenPrepared = (to: ((done: number, of: number) => void) | undefined) => void (listener = to);

/** The wasm's import. */
export const prepared = (done: number, of: number) => listener?.(done, of);
