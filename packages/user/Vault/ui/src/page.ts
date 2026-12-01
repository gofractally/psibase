// The vault's own page: make, unlock or lock one account's vault.
//
//   /?account=<name>&return=<url on this network>
//
// The account is named by whoever sent the visitor here. It does not have
// to be proven: a vault is a secret of this browser's own making, and
// making one under a name gives nothing of anyone else's.
import { accountNumber } from "./derive";
import { Cancelled } from "./passkey";
import { type State, createVault, lockVault, rootHost, stateOf, unlockVault } from "./session";

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const query = new URLSearchParams(location.search);
const account = query.get("account") ?? "";

/** Only back into this network: never a way to send someone elsewhere. */
const returnTo = (() => {
    const to = query.get("return");
    if (!to) return undefined;
    try {
        const url = new URL(to);
        const root = rootHost();
        const inNetwork = url.host === root || url.host.endsWith("." + root);
        return url.protocol === location.protocol && inNetwork ? url.href : undefined;
    } catch {
        return undefined;
    }
})();

const say = (id: string, text: string) => {
    const el = $(id);
    el.textContent = text;
    el.hidden = !text;
};

const WORDS: Record<State, { state: string; lede: string; act: string }> = {
    none: {
        state: "No vault yet",
        lede: "Make a vault for this account. You will be asked to create a passkey; it is what unlocks the vault from now on.",
        act: "Create vault",
    },
    locked: {
        state: "Locked",
        lede: "Use this vault's passkey to unlock it. Apps you use can then ask it for signatures until it locks again.",
        act: "Unlock with passkey",
    },
    unlocked: {
        state: "Unlocked",
        lede: "Apps you use on this browser can ask this vault for signatures with their own keys. It locks by itself after 12 hours.",
        act: "",
    },
};

const render = async () => {
    $("host").textContent = location.hostname;
    if (accountNumber(account) === 0n) {
        say("who", "");
        say("lede", "This page is opened by an app, for the account you are signed in as. Open it from the app.");
        return;
    }
    $("who").innerHTML = "";
    $("who").append("for the account ", Object.assign(document.createElement("b"), { textContent: account }));
    const state = await stateOf(account);
    const words = WORDS[state];
    $("state").hidden = false;
    $("state").dataset.state = state;
    $("state-text").textContent = words.state;
    say("lede", words.lede);
    say("act", words.act);
    $("lock").hidden = state !== "unlocked";
    const back = $<HTMLAnchorElement>("back");
    back.hidden = !returnTo;
    if (returnTo) {
        back.href = returnTo;
        back.textContent = state === "unlocked" ? `Continue to ${new URL(returnTo).hostname}` : "Not now";
    }
    document.title = `Vault · ${words.state}`;
};

const busy = (on: boolean) => {
    $<HTMLButtonElement>("act").disabled = on;
    $<HTMLButtonElement>("lock").disabled = on;
};

$("act").addEventListener("click", async () => {
    say("notice", "");
    busy(true);
    try {
        if ((await stateOf(account)) === "none") {
            await createVault(account, () => say("lede", "One more touch: confirm with the passkey you just made."));
        } else {
            await unlockVault(account);
        }
        if (returnTo) {
            location.replace(returnTo);
            return;
        }
    } catch (e) {
        if (!(e instanceof Cancelled)) say("notice", e instanceof Error ? e.message : String(e));
    } finally {
        busy(false);
    }
    await render();
});

$("lock").addEventListener("click", async () => {
    busy(true);
    await lockVault(account);
    busy(false);
    await render();
});

void render().catch((e) => say("notice", e instanceof Error ? e.message : String(e)));
