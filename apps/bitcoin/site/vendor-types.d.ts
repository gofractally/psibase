// The SDK vendors these modules. Use the workspace packages for native type checks.
declare module "*vendor/bitcoindevkit--bdk-wallet-web--bitcoindevkit_bg.mjs" {
    export * from "@bitcoindevkit/bdk-wallet-web";
    export function __wbg_set_wasm(exports: WebAssembly.Exports): void;
}
declare module "*vendor/lucide-react.mjs" { export * from "lucide-react"; }
declare module "*vendor/noble--curves--secp256k1.mjs" { export * from "@noble/curves/secp256k1"; }
declare module "*vendor/noble--hashes--pbkdf2.mjs" { export * from "@noble/hashes/pbkdf2"; }
declare module "*vendor/noble--hashes--sha2.mjs" { export * from "@noble/hashes/sha2"; }
declare module "*vendor/qrcode-generator.mjs" { import qrcode from "qrcode-generator"; export default qrcode; }
declare module "*vendor/react-router-dom.mjs" { export * from "react-router-dom"; }
declare module "*vendor/scure--base.mjs" { export * from "@scure/base"; }
declare module "*vendor/scure--bip32.mjs" { export * from "@scure/bip32"; }
declare module "*vendor/scure--btc-signer.mjs" { export * from "@scure/btc-signer"; }
declare module "*vendor/scure--btc-signer--utils.mjs" { export * from "@scure/btc-signer/utils"; }
declare module "*vendor/tanstack--react-query.mjs" { export * from "@tanstack/react-query"; }
declare module "*vendor/zod.mjs" { export * from "zod"; }
declare module "*shared/components/account-menu" { export * from "@shared/components/account-menu"; }
declare module "*shared/components/theme-provider" { export * from "@shared/components/theme-provider"; }
declare module "*shared/lib/query-client" { export * from "@shared/lib/query-client"; }
declare module "*shared/lib/utils" { export * from "@shared/lib/utils"; }
declare module "*shared/shadcn/ui/button" { export * from "@shared/shadcn/ui/button"; }
declare module "*shared/shadcn/ui/input" { export * from "@shared/shadcn/ui/input"; }
declare module "*shared/shadcn/ui/label" { export * from "@shared/shadcn/ui/label"; }
declare module "*shared/shadcn/ui/popover" { export * from "@shared/shadcn/ui/popover"; }
declare module "*shared/shadcn/ui/select" { export * from "@shared/shadcn/ui/select"; }
declare module "*shared/shadcn/ui/skeleton" { export * from "@shared/shadcn/ui/skeleton"; }
declare module "*shared/shadcn/ui/sonner" { export * from "@shared/shadcn/ui/sonner"; }
declare module "*shared/shadcn/ui/switch" { export * from "@shared/shadcn/ui/switch"; }
