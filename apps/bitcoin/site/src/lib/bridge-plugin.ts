// The app's own client plugin, as the page calls it. A page reaches its own
// app's plugin and no other (Supervisor/DOCK-APPS.md): in the dock the call
// is carried by the dock to the network's one supervisor.
import { clientPlugin } from "@psibase/common-lib";

import type { Overview } from "./bridge";

type Methods = {
    overview: { args: Record<string, never>; result: Overview };
    credited: { args: { outpoints: { txid: string; vout: number }[] }; result: boolean[] };
    deposit_address: { args: Record<string, never>; result: string };
    withdraw: { args: { address: string; amount: string; max_fee: string }; result: string };
    cancel: { args: { request: string }; result: string };
    // The wallet's keys (keys-plugin.ts reads the answers; bytes are hex text here).
    wallet_status: { args: Record<string, never>; result: number };
    wallet_xpub: { args: { key: VaultKey }; result: string };
    wallet_sign: { args: { items: { kind: number; key: VaultKey; digest: string }[] }; result: string[] };
    wallet_names: { args: Record<string, never>; result: string[] };
    wallet_ticket: { args: { kind: number; seed: string }; result: string };
};
type VaultKey = { seed: string; path: number[]; tweak: string };
type Events = { changed: Record<string, never> };

let plugin: ReturnType<typeof clientPlugin<Methods, Events>> | undefined;
/** The app's own client plugin: made when first asked for. */
export const bridgePlugin = () => (plugin ??= clientPlugin<Methods, Events>());
