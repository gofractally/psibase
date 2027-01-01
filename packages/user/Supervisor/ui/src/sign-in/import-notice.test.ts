// WHAT THE VAULT SAYS WHERE IT DID NOT KEEP A KEY FILE'S KEY IS WHAT THE PERSON IS SHOWN ABOVE THE FORM, EVERY
// CHARACTER OF IT: the longest sentence the vault has for that (Vault ui passkey/ops.ts `pk/keep-brought`), for the
// longest name an account can have. 204 characters.
//
// THE ROAD, from the reply of the vault's frame as this page's window is handed it to the notice above the form:
// ../vault-client.ts `vaultRequest` (the page's one listener for the frame's replies), passkey.ts `ask` and
// `keepBroughtInVault`, adopt-tries.ts `bringing`, key-stands.ts `storing`, device.ts `adoptFor`, account.ts
// `importAccount` and its `notice`. EACH OF THEM IS THE PAGE'S OWN CODE HERE. The step is run as the page runs it, at
// its address and over the page's own markup (sign-in.html), and the press is a click on the button the step drew.
//
// STAND-INS: the vault's frame (a plain element whose window answers what is posted to it; nothing is loaded), the
// account's record as the node answers it (device.ts `fetchRecord`: the key that is pasted is the account's signing
// key), the page the step runs in, and the plugins, which this road does not come to. What the vault's frame itself
// posts for that sentence is held in the Vault ui (frame.test.ts). Nothing is waited for by the clock.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { secp256k1 } from "@noble/curves/secp256k1";
import { bytesToHex } from "@noble/hashes/utils";
import { siblingUrl } from "@psibase/common-lib";
import { afterAll, beforeAll, expect, it, vi } from "vitest";

/** The account's record, as the node's stand-in answers it. */
const node = vi.hoisted(() => ({ record: undefined as unknown }));
vi.mock("./device", async (original) => ({
    ...(await original<typeof import("./device")>()),
    fetchRecord: async () => node.record,
}));
vi.mock("./in-dock", () => ({
    leave: () => undefined,
    topAddress: () => new URL(window.location.href),
}));
vi.mock("@psibase/common-lib", async (original) => ({
    ...(await original<typeof import("@psibase/common-lib")>()),
    getSupervisor: () => ({ functionCall: async () => undefined }),
}));

import type { PageContext } from "./context";
import { privateKeyPem } from "./key-format";
import { Cancelled } from "./passkey";

/** The longest name an account can have: 24 characters (shared-ui account-form.ts `MAX_ACCOUNT_NAME_LENGTH`). */
const LONGEST = "abcdefghijklmnopqrstuvwx";
/** The longest sentence the vault has for a key file's key it did not keep, for that name. */
const LONGEST_SAID = `This browser did not keep what the vault has to remember about ${LONGEST}, and it could not be read whether the key was taken out of this browser again: it may still be kept here. Try again.`;

/** The page's own markup, without its scripts. */
const BODY = readFileSync(resolve(import.meta.dirname, "../../sign-in.html"), "utf8")
    .replace(/^[\s\S]*<body[^>]*>/, "")
    .replace(/<\/body>[\s\S]*$/, "")
    .replace(/<script[\s\S]*?<\/script>/g, "");

const at = () => (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`https://supervisor.net.test/sign-in.html?step=account&app=tokens&path=%2F&intent=import&account=${LONGEST}`);

/** A message as the browser hands this window one from the vault's frame. */
const fromVault = (data: unknown) => void window.dispatchEvent(new MessageEvent("message", { data, origin: siblingUrl(null, "vault", null), source: target as unknown as MessageEventSource }));
/**
 * THE VAULT'S FRAME: the element `vaultRequest` makes is a plain one, and its window is this object. It says that it
 * is loaded a moment after it is made. A key file's key handed to it is answered with the reply the vault's frame
 * posts where it did not keep the key, in the vault's longest sentence; anything else, as done.
 */
const target = {
    postMessage: (message: { id: string; request: { op: string } }) => {
        // (As a browser: what cannot be copied to another window is refused.)
        structuredClone(message);
        const answer = message.request.op === "pk/keep-brought" ? { ok: false, code: "failed", message: LONGEST_SAID } : { ok: true, value: {} };
        queueMicrotask(() => fromVault({ type: "vault-reply", id: message.id, ...answer }));
    },
};
const make = document.createElement.bind(document);
/** The stand-in elements made here: each is in the document until this file takes it out again. */
const frames: HTMLElement[] = [];

/** As the page shows a view: that one, and no other. */
const show = (view: string) => {
    for (const each of document.querySelectorAll<HTMLElement>(".si-view")) each.hidden = each.id !== `view-${view}`;
};
/** The page the step runs in. What ends a press with nothing said is the page's own rule (main.ts: a passkey question the person closed). */
const context = (): PageContext => ({
    session: { token: "t", guest: "g", exp: Math.floor(Date.now() / 1000) + 3600, publicKey: "30", credentialId: "cGFzc2tleS1pZA" },
    app: "tokens",
    path: "/",
    rootName: "net.test",
    net: { siblingOrigin: (service) => `https://${service}.net.test`, token: "t" },
    $: <T extends HTMLElement>(id: string) => document.getElementById(id) as T,
    show,
    working: () => show("working"),
    unlock: async () => {
        throw new Error("no passkey in this test");
    },
    carried: () => undefined,
    enterApp: async () => undefined,
    signupOptions: async () => [],
    isCancelled: (e) => e instanceof Cancelled,
    logIn: async () => undefined,
    go: () => undefined,
    listed: () => undefined,
    quiet: () => false,
});

/** What the page says above the form ("" where it says nothing, or the form's view is not the one shown). */
const said = () => {
    const notice = document.getElementById("acct-notice")!;
    return notice.hidden || document.getElementById("view-account")!.hidden ? "" : (notice.textContent ?? "");
};

// (The step and all it imports are loaded before the test, on no test's clock: account-rows.test.ts.)
beforeAll(async () => {
    (vi.spyOn(document, "createElement") as unknown as { mockImplementation(to: (name: string) => HTMLElement): void }).mockImplementation((name) => {
        if (name !== "iframe") return make(name);
        const frame = make("div");
        Object.defineProperty(frame, "contentWindow", { value: target });
        frames.push(frame);
        queueMicrotask(() => fromVault({ type: "vault-ready" }));
        return frame;
    });
    vi.stubGlobal("fetch", async () => {
        throw new Error("the node answers nothing in this test");
    });
    at();
    await import("./account");
});
afterAll(() => {
    for (const frame of frames) frame.remove();
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

it("THE VAULT'S LONGEST SENTENCE FOR A KEY FILE'S KEY IT DID NOT KEEP, FOR THE LONGEST NAME AN ACCOUNT CAN HAVE, STANDS ABOVE THE FORM WHOLE: all 204 characters of the reply the vault's frame posted, in the notice the person is shown once \"Import\" was pressed", async () => {
    at();
    document.body.innerHTML = BODY;
    // (A signing key as a person holds it in a key file, and another for the account's owner key: made up here.)
    const secret = new Uint8Array(32).fill(7);
    const point = (of: Uint8Array) => bytesToHex(secp256k1.getPublicKey(of, true));
    node.record = { account: LONGEST, owner: { key: point(new Uint8Array(32).fill(9)), seq: 0 }, active: { key: point(secret), seq: 0 }, state: "normal", recoveryRequests: [] };
    const { runAccountStep } = await import("./account");
    await runAccountStep(context());
    (document.getElementById("import-key") as HTMLTextAreaElement).value = privateKeyPem(secret);
    document.getElementById("import-go")!.click();
    await vi.waitFor(() => expect(said()).not.toBe("")).catch(() => undefined);
    expect({ said: said(), characters: said().length }).toEqual({ said: LONGEST_SAID, characters: 204 });
});
