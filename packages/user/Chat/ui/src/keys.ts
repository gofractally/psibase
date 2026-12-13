// THE ACCOUNT'S KEYS IN CHAT, as the page sees them: one word of the
// plugin's (`status().keys`), and nothing to do about them here.
//
// The account's keys are made from its passkey, by its vault, and their
// public roots are published by the platform when the account signs in.
// Chat makes no key, keeps none, publishes none, and asks the person
// nothing about keys: `open` is called, and what stands in the way (if
// anything does) is one of the states below, each with a screen of its
// own (./pages/gate.tsx).
import { type ChatPlugin, type KeysState, why } from "@/plugin";

export type Keys =
    | { kind: "signed-out" }
    | { kind: "ready" }
    /** The account's key roots are not on the network yet (the platform publishes them a moment after sign-in): asked again by itself. */
    | { kind: "pending" }
    /** The vault is locked on this device: it opens with the passkey. */
    | { kind: "locked" }
    /** This device's vault was opened with another passkey than the one the account's key roots were made with. */
    | { kind: "other-passkey" }
    /** The browser keeps the vault's storage apart from this page. */
    | { kind: "apart" }
    | { kind: "error"; text: string };

type Calls = Pick<ChatPlugin, "call">;

const KINDS: Record<Exclude<KeysState, "">, Keys["kind"]> = { ready: "ready", pending: "pending", locked: "locked", "other-passkey": "other-passkey", apart: "apart" };

/** How long a `pending` account waits before Chat is opened again. */
export const PENDING_MS = 2000;

/** Opens Chat for the signed-in account (the plugin's `open`: nobody is asked anything). Never rejects. */
export const openChat = async (plugin: Calls): Promise<Keys> => {
    try {
        const status = await plugin.call("open", {});
        if (!status.user) return { kind: "signed-out" };
        const kind = KINDS[status.keys as Exclude<KeysState, "">];
        return kind ? ({ kind } as Keys) : { kind: "error", text: "Chat did not open on this device." };
    } catch (e) {
        return { kind: "error", text: why(e) };
    }
};
