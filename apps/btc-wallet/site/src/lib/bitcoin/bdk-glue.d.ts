// The package's JavaScript half, without the .wasm import its entry point
// makes: the same exports, and the hook that hands it the instance.
declare module "@bitcoindevkit/bdk-wallet-web/bitcoindevkit_bg.js" {
    export * from "@bitcoindevkit/bdk-wallet-web";
    export function __wbg_set_wasm(exports: WebAssembly.Exports): void;
}
