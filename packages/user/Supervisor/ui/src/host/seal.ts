// THE VAULT SEALS AND OPENS AN APP'S DATA FOR ITS USER (decided 2026-12-10; ../../DOCK-APPS.md, "An app's
// settings"; common-lib `settings.ts` is what an app uses).
//
// A page asks its supervisor's frame `seal` / `unseal` (common-lib messaging/client-plugin.ts). THE KEY IS THE
// VAULT'S, made from the account's passkey for ONE app, and is never handed out: bytes go in, bytes come back.
// What this file decides is the part that is the supervisor's: WHOSE DATA A REQUEST IS FOR, before the vault is
// asked anything.
//
//   WHICH APP   never the page's say-so: a request has no field for one. It is the app of the ORIGIN that posted
//               (`sessionApp`), or, on a channel this frame made as the DOCK's for an app's page in it, the app the
//               dock named (the allowance host/shell.ts describes: the dock made that window for the app's own
//               origin).
//   WHICH ACCOUNT  the one this channel's host runs as, and the request says who it means (`as`): another, or
//               nobody signed in, is refused here and the vault is not asked.
//   WHICH NAME  a short plain name, bound by the vault into what it seals.
//   HOW MUCH    262,144 bytes of data (the vault's own cap; said here so that nothing larger is carried at all).
//
// NOBODY IS ASKED ANYTHING: a vault that is locked answers so, and the page keeps its device's copy.
// This file imports nothing of the browser: `sealWhose` and `sealAnswer` are pure.

import { MAX_SEALED } from "../../../../Vault/ui/src/sealed-data";
import { keysRefusal } from "./acting";
import { DOCK_APP } from "./origin";

/** The most data sealed in one call, in bytes: the vault's own (Vault session.ts). */
export const SEAL_CAP = 262_144;
/**
 * The most a sealed thing is, in bytes: the vault writes ONE PACKED RECORD, and this is the largest one. It comes
 * from where the record is declared (Vault ui sealed-data.ts `MAX_SEALED`, which the format library works out of the
 * record), so nothing is added by hand here.
 */
export const SEALED_CAP = MAX_SEALED;
const NAME = /^[a-z0-9][a-z0-9._-]{0,63}$/;
const HEX = /^(?:[0-9a-f]{2})*$/;

export type SealCode = "locked" | "another-account" | "refused" | "unavailable";
export type SealRequest = { action: "seal" | "unseal"; name: unknown; data: unknown; as: unknown };
/**
 * What this frame made the channel as. `ticket`: never one. A channel that shows a stored action (host.ts
 * `Channel.ticket`) is no page of its app, and the vault's door is a page's: such a channel does not compile in here.
 */
export type SealChannel = { app: string; shell?: string; ticket?: undefined };
/** What a request is answered where the channel it came on is not the app's page: the vault is not asked. */
export const NOT_THAT_APPS = "this page is not that app's";
export type SealWhose = { ok: true; op: "ks/seal" | "ks/open"; account: string; app: string; name: string; data: string } | { ok: false; code: SealCode; message: string };

const no = (code: SealCode, message: string): SealWhose => ({ ok: false, code, message });

/**
 * Whose data a request is for, or why it is not carried. `sessionApp`: the app of the origin that posted;
 * `channel`: what this frame made the channel as; `user`: whom the channel's host runs as ("" or undefined: nobody).
 */
export const sealWhose = (sessionApp: string, channel: SealChannel, user: string | undefined, request: SealRequest, told?: string): SealWhose => {
    // IN A ROLE (`told`: the account this page is told, where it is not `user`; ./acting.ts): nothing is sealed or
    // opened with the PERSON's key for an app that acts as another account. By the one rule, before anything of the
    // request is read: not by the request's `as` happening to name another account than the person.
    const inRole = keysRefusal("uses the person's secrets", told === undefined ? undefined : { as: told });
    if (inRole !== undefined) return no("refused", inRole);
    // (A channel names another app than its origin's only as the dock's: frame.ts `viewOf`. Anything else is not a state this frame makes.)
    if (channel.app !== sessionApp && !(channel.shell === DOCK_APP && sessionApp === DOCK_APP)) return no("refused", NOT_THAT_APPS);
    const app = channel.shell === DOCK_APP ? channel.app : sessionApp;
    if (!user) return no("another-account", "nobody is signed in on this page");
    if (typeof request.as !== "string" || request.as !== user) return no("another-account", "this page is not signed in as that account");
    if (typeof request.name !== "string" || !NAME.test(request.name)) return no("refused", "the name is not one data is sealed under");
    if (typeof request.data !== "string" || !HEX.test(request.data)) return no("refused", "the data is not bytes");
    const cap = request.action === "seal" ? SEAL_CAP : SEALED_CAP;
    if (request.data.length / 2 > cap) return no("refused", `more than ${SEAL_CAP} bytes are not sealed in one piece`);
    if (request.action !== "seal" && request.action !== "unseal") return no("refused", "not a call of the vault's");
    return { ok: true, op: request.action === "seal" ? "ks/seal" : "ks/open", account: user, app, name: request.name, data: request.data };
};

/** What the vault's frame answered, as the door hands it on: its bytes as hex (../vault-door.ts; vault-client.ts `VaultAnswer`). */
export type VaultSaid = { ok: boolean; value?: unknown; code?: string; message?: string };
export type SealAnswer = { ok: true; data: string } | { ok: false; code: SealCode; message: string };

/**
 * The page's answer from the vault's. The vault's reasons are reduced to four words, and its text is NOT passed on:
 * a page learns that it was not done and whether trying later can help, nothing of what the vault holds.
 */
export const sealAnswer = (op: "ks/seal" | "ks/open", said: VaultSaid): SealAnswer => {
    if (said.ok) {
        const out = (said.value as { sealed?: unknown; data?: unknown } | undefined)?.[op === "ks/seal" ? "sealed" : "data"];
        if (typeof out === "string" && HEX.test(out)) return { ok: true, data: out };
        return { ok: false, code: "unavailable", message: "the vault's answer was not understood" };
    }
    // Locked: by its own word; or this browser keeps this frame's storage apart and no key of the account is under this page (it is there once the account enters the app here).
    if (said.code === "locked" || said.code === "no-key") return { ok: false, code: "locked", message: "the account's vault is locked in this browser" };
    if (said.code === "unavailable" || said.code === undefined) return { ok: false, code: "unavailable", message: "the vault could not be asked" };
    return { ok: false, code: "refused", message: op === "ks/open" ? "that was not sealed for this app, account and name, or was changed" : "the vault did not seal that" };
};
