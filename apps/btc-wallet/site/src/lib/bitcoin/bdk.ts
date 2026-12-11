// The Bitcoin Dev Kit, compiled to WebAssembly (@bitcoindevkit/bdk-wallet-web:
// bdk_wallet with an Esplora client). The published package expects a bundler
// that can import a .wasm file as a module; this instantiates it by hand
// instead, from bytes the caller fetches, so that the two megabytes are asked
// for only when a wallet is opened and never as part of the page's first
// load. There is one instance per page.
import * as glue from "@bitcoindevkit/bdk-wallet-web/bitcoindevkit_bg.js";

export type Bdk = typeof import("@bitcoindevkit/bdk-wallet-web");

let ready: Promise<Bdk> | undefined;

/**
 * The library, once its module is compiled. `wasm` gives the bytes of
 * `bitcoindevkit_bg.wasm`, or a response carrying them; it is asked once.
 */
export const instantiateBdk = (
    wasm: () => Promise<Response | BufferSource>,
): Promise<Bdk> =>
    (ready ??= (async () => {
        const imports = { "./bitcoindevkit_bg.js": glue } as unknown as WebAssembly.Imports;
        const source = await wasm();
        let instance: WebAssembly.Instance;
        if (source instanceof Response) {
            // Compiled while it downloads where the server names the type;
            // from the bytes otherwise.
            const again = source.clone();
            try {
                ({ instance } = await WebAssembly.instantiateStreaming(source, imports));
            } catch {
                ({ instance } = await WebAssembly.instantiate(await again.arrayBuffer(), imports));
            }
        } else ({ instance } = await WebAssembly.instantiate(source, imports));
        glue.__wbg_set_wasm(instance.exports);
        return glue as unknown as Bdk;
    })().catch((e) => {
        // A failed download may be tried again.
        ready = undefined;
        throw e;
    }));
