// The account's passkey and its vault (gofractally/psibase#2334).
//
// An account has one passkey. Used here, it gives the root the account's
// keys come from, and from that root a key for one thing only: unwrapping
// the vault's secret. That wrap key is handed to the vault's frame and
// forgotten; the vault makes or opens the account's vault with it. Nothing
// else the passkey unlocked goes to the vault, and nothing of the vault's
// comes back but whether it opened.
//
// "step=vault": the vault's own page, or an app, sends the visitor here
// when the vault is locked or an action there needs the passkey used anew.
//
//   ?step=vault&account=<name>&return=<url on this network>[&fresh=1]
import { siblingUrl } from "@psibase/common-lib";

import { vaultRequest } from "../vault-client";
import { accountNumber, bytesToHex, vaultWrapKey } from "./account-keys";
import type { PageContext } from "./context";
import { keysFor } from "./device";
import type { Unlocked } from "./passkey";
import { rootHost } from "../guest-session";

const fromBase64Url = (text: string) =>
    Uint8Array.from(atob(text.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0));

/** Whether this network has a vault at all; asked once, quickly. */
let installed: Promise<boolean> | undefined;
const vaultInstalled = () =>
    (installed ??= fetch(`${siblingUrl(null, "vault", null)}/frame.html`, {
        method: "HEAD",
        signal: AbortSignal.timeout(4000),
    })
        .then((r) => r.ok)
        .catch(() => false));

/**
 * Opens (or makes) `account`'s vault with what its passkey just unlocked.
 * The caller has checked that the passkey is the account's. Signing in
 * never fails for the vault's sake: what happened is returned.
 */
export const openVault = async (
    unlocked: Unlocked,
    account: string,
    fresh = false,
): Promise<"created" | "restored" | "unlocked" | "wrong-passkey" | "unavailable"> => {
    if (!(await vaultInstalled())) return "unavailable";
    const key = vaultWrapKey(unlocked.chainId, unlocked.root, accountNumber(account));
    try {
        const answer = await vaultRequest("supervisor", account, {
            op: "unlock",
            wrapKey: bytesToHex(key),
            credentialId: bytesToHex(fromBase64Url(unlocked.credentialId)),
            fresh,
        });
        if (answer.ok) return (answer.value as { outcome: "created" | "restored" | "unlocked" }).outcome;
        if (answer.code !== "wrong-passkey") console.warn("The vault was not opened:", answer.message);
        return answer.code === "wrong-passkey" ? "wrong-passkey" : "unavailable";
    } finally {
        key.fill(0);
    }
};

/** Only back into this network. */
const returnUrl = (): string | undefined => {
    const to = new URLSearchParams(window.location.search).get("return");
    if (!to) return undefined;
    try {
        const url = new URL(to);
        const root = rootHost();
        const inNetwork = url.host === root || url.host.endsWith("." + root);
        return url.protocol === window.location.protocol && inNetwork ? url.href : undefined;
    } catch {
        return undefined;
    }
};

export const runVaultStep = async (ctx: PageContext) => {
    const query = new URLSearchParams(window.location.search);
    const account = query.get("account") ?? "";
    const fresh = query.get("fresh") === "1";
    const back = returnUrl();
    const stop = (title: string, detail: string, again: boolean) => {
        ctx.$("refused-title").textContent = title;
        ctx.$("refused-detail").textContent = detail;
        const retry = ctx.$<HTMLButtonElement>("btn-refused-retry");
        retry.textContent = again ? "Use your passkey" : "Back";
        retry.hidden = !again && !back;
        retry.onclick = () => (again ? void attempt() : window.location.replace(back!));
        ctx.$("btn-refused-accounts").hidden = true;
        ctx.show("refused");
    };
    const attempt = async () => {
        let unlocked: Unlocked | undefined;
        try {
            unlocked = await ctx.unlock(
                "Opening your vault",
                `Confirm with the passkey for ${account}.`,
                account,
            );
            const found = await keysFor(ctx.net, unlocked, account);
            if (!found) return stop("Not this account's passkey", `That passkey is not ${account}'s.`, true);
            found.keys.ownerSecret.fill(0);
            const outcome = await openVault(unlocked, account, fresh);
            if (outcome === "wrong-passkey")
                return stop(
                    "The vault was not opened",
                    `${account}'s vault in this browser was made with an earlier passkey of the account. It can be restored from its backup file.`,
                    false,
                );
            if (outcome === "unavailable")
                return stop("The vault was not opened", "The vault could not be reached. Try again.", true);
            window.location.replace(back ?? `${siblingUrl(null, "vault", null)}/?${new URLSearchParams({ account })}`);
        } catch (e) {
            if (ctx.isCancelled(e)) return stop("Open your vault", `Your passkey for ${account} opens it.`, true);
            console.error(e);
            stop("The vault was not opened", e instanceof Error ? e.message : String(e), true);
        } finally {
            unlocked?.wipe();
        }
    };
    if (accountNumber(account) === 0n) return stop("Nothing to open", "This page is reached from the vault or an app.", false);
    await attempt();
};
