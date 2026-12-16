// THE ACCEPT PAGE: what a person who was sent an invite's link sees, at
// `invite.<network>/i/<id>#<secret>`, signed in to nothing.
//
// The document is written by the invite service for the invite (its
// query service, packages/user/Invite/query-service/src/page.rs): the
// title and the picture a chat shows, and the invite's record as data.
// This script draws the page from that record and does the one thing the
// page is for: it creates the account.
//
//   - The link's SECRET is in the fragment. It opens the invite's own
//     signing key, which the record carries sealed. It stays in this page.
//   - The account's PASSKEY AND KEYS are made by the vault, on the vault's
//     own page, exactly as in any sign-up (the same code:
//     packages/user/Vault/ui/src/passkey/page.ts `signUp`, invite.ts),
//     in a window this page opens on the person's press. The vault tells
//     this page the name and two PUBLIC keys; this page signs the creating
//     transaction with the invite's key and sends it. That transaction is
//     made only THEN, after the passkey's prompt, from the chain's head at
//     that moment (create.ts): nothing signed waits on a person.
//   - The new account's first transaction (it takes the gift that waits
//     for it) is signed by the vault with the account's own key and sent
//     from here. Then the vault's window goes on to Home as the account.
//
// Every request is to this page's own host, but one: the node's sign-up
// service is asked what the arrival carries for an invite IT made (where
// the person was going before they signed up: arrival.ts). Nothing of
// that is read from this page's own address. Nothing here is markup made
// of the record: every word of it is set as text.
// (This one module of the shared library, from its source: it imports nothing.)
import { fetchHead } from "../../../CommonApi/common/packages/common-lib/src/tapos";
import { arrivalPath, askNext, vaultWindow, wayWords } from "./arrival";
import { drawFailure } from "./failure";
import { type Node, OUT_OF_FUEL, type Sent, failedReply, pushAnswer, refusalOf, sendFresh } from "./create";
import { identiconElement } from "./identicon";
import { LABEL, RULE, WORDS, asTyped, leaveField, nameField } from "./name-field";
import { fromB64url, open, sign, toHex } from "./link";
import { giveRows, headOf, hostGives, hostNameOf, outOfFuel } from "./rows";

type Record = {
    id: string;
    network: string;
    inviter: string;
    fuel: string;
    gift: string;
    favor: string;
    state: string;
    /** The account it made, in the document its inviter is given; empty for everybody else. Not read here. */
    account: string;
    expires: number;
    secret: string;
};

const record: Record = JSON.parse(document.getElementById("invite-record")?.textContent ?? "{}");
const main = document.getElementById("invite")!;
const root = location.host.split(".").slice(1).join(".");
const hostOf = (app: string) => `${location.protocol}//${app}.${root}`;
/** The verifier of a P-256 key's signature (psibase/verifier: the default for the key's type). */
const INVITE_KEY_VERIFIER = "verify-r1";

const el = <K extends keyof HTMLElementTagNameMap>(tag: K, text?: string, className?: string) => {
    const made = document.createElement(tag);
    if (text !== undefined) made.textContent = text;
    if (className) made.className = className;
    return made;
};
const day = (seconds: number) => new Date(seconds * 1000).toLocaleDateString(undefined, { day: "numeric", month: "long" });

// ---------------------------------------------------------- the node

/** One query of the invite service, as text, at this host. */
const ask = async <T>(query: string): Promise<T> => {
    const reply = await fetch("/graphql", { method: "POST", headers: { "Content-Type": "application/graphql" }, body: query, cache: "no-store" });
    if (!reply.ok) throw new Error(`the network answered ${reply.status}`);
    const said = (await reply.json()) as { data?: T; errors?: { message?: string }[] };
    if (said.errors?.length || !said.data) throw new Error(said.errors?.[0]?.message ?? "the network answered nothing");
    return said.data;
};
/** Text inside a query's quotes: only what a name or a key is made of gets there. */
const plain = (text: string) => (/^[A-Za-z0-9-]*$/.test(text) ? text : "");

const packed = async (path: string, json: unknown): Promise<Uint8Array<ArrayBuffer>> => {
    const reply = await fetch(path, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(json), cache: "no-store" });
    if (!reply.ok) throw new Error(`the network would not pack the transaction (${reply.status})`);
    return new Uint8Array(await reply.arrayBuffer());
};

/** Sends a packed signed transaction and waits for the block it is in. What the chain said, if it refused. */
const send = async (transaction: Uint8Array<ArrayBuffer>): Promise<Sent> => {
    let reply: Response;
    try {
        reply = await fetch("/proxy/transact/push_transaction?wait_for=block", {
            method: "POST",
            headers: { "Content-Type": "application/octet-stream" },
            body: transaction,
            cache: "no-store",
        });
    } catch {
        return { ok: false, why: "unreachable" };
    }
    if (!reply.ok) return { ok: false, why: refusalOf(reply.status, await reply.text().catch(() => "")) };
    const said = (await reply.json().catch(() => ({}))) as { outcome?: string; error?: string | null };
    const answer = pushAnswer(said, notShown);
    // (Tried and not applied: what the chain said is kept for whoever helps, once. Its words alone: create.ts `refusalDetail`.)
    if (!answer.ok && !warned) {
        warned = true;
        console.warn("The chain did not apply the transaction:", answer.detail ?? "(it said nothing)");
    }
    return answer;
};
/** What is never written out with the chain's words: the invitation's secret, as the link has it. */
let notShown: string[] = [];
let warned = false;

/** The node at this host and the invite's key, as the creating transaction needs them (create.ts). */
const node = (key: CryptoKey): Node => ({
    head: () => fetchHead(),
    pack: (transaction) => packed("/common/pack/Transaction", transaction),
    sign: (bytes) => sign(key, bytes),
    packSigned: (signed) => packed("/common/pack/SignedTransaction", signed),
    send,
});

// ------------------------------------------------------------ the page

/**
 * WHETHER A HOST'S SIGN-UP MADE THIS INVITE, and not a person (rows.ts): the invite service's word, asked before
 * anything is drawn. Then the page names the host, as this page's own address shows it, and no account and no favor.
 */
let fromHost = false;
/** Until the service has said which: nobody is named (a page that could not ask names no account either). */
let kindKnown = false;
const HOST = hostNameOf(location.host);

const head = (title: string) => {
    // (The view changes: a field the person was in is left before it goes out of the page.)
    leaveField();
    main.replaceChildren();
    const { account, words } = headOf(fromHost || !kindKnown, record.inviter, record.state, title, record.network);
    if (account) main.append(identiconElement(account, 72));
    const line = el("h1");
    if (account) line.append(el("b", `@${account}`), ` ${words}`);
    else line.textContent = words;
    main.append(line);
    if (fromHost) document.title = words;
};

/** A state in which there is nothing to do here: what it is, and one way on. */
const over = (title: string, says: string) => {
    head(title);
    main.append(el("p", says, "lede"));
    const home = el("a", `Go to ${record.network}`, "button ghost");
    home.href = hostOf("home");
    main.append(home);
};

const rows = () => {
    const list = el("dl", undefined, "gives");
    const row = (name: string, note: string, amount: string) => {
        const term = el("dt", name);
        if (note) term.append(el("small", note));
        list.append(term, el("dd", amount));
    };
    for (const given of giveRows(fromHost, record)) row(given.name, given.note, given.amount);
    return list;
};

type Standing = { ok: boolean; problem: string; taken: boolean };
const nameCheck = async (name: string): Promise<Standing> =>
    (await ask<{ nameCheck: Standing }>(`{ nameCheck(name: "${plain(name)}") { ok problem taken } }`)).nameCheck;
const stateNow = async (): Promise<string> =>
    (await ask<{ giftInvite: { state: string } | null }>(`{ giftInvite(id: ${parseInt(record.id, 36)}) { state } }`)).giftInvite?.state ?? "unknown";

const OVER: { [state: string]: [string, string] } = {
    used: ["invited you", "This invitation has already been used. An invitation makes one account."],
    expired: ["invited you", "This invitation has expired. Ask for a new one."],
    cancelled: ["invited you", "This invitation was cancelled. Ask for a new one."],
};

/** Where the person was going, as the sign-up service gave it for this invite; nothing until it has answered, or if it gave none. */
let next: string | undefined;

const start = async () => {
    if (record.state === "unknown" || !record.state) return over("No such invitation", "This link does not lead to an invitation. Check that you have all of it.");
    fromHost = (await ask<{ giftInvite: { fromHost: boolean } | null }>(`{ giftInvite(id: ${parseInt(record.id, 36)}) { fromHost } }`)).giftInvite?.fromHost === true;
    kindKnown = true;
    if (record.state !== "open") return over(...OVER[record.state] ?? ["invited you", "This invitation cannot be used."]);

    // The link's secret: all of it, and the one that opens this invite's key.
    const secret = location.hash.slice(1);
    notShown = [secret, encodeURIComponent(secret)];
    if (!secret) return over("invited you", "This link is incomplete: the part after # is missing. Open the whole link you were sent, or ask for it again.");
    const key = fromB64url(secret)?.length === 16 ? await open(record.secret, secret) : undefined;
    if (!key) return over("invited you", "This link is damaged: the part after # is not the one this invitation was made with. Open the whole link you were sent, or ask for it again.");

    head(`has invited you to ${record.network}`);
    if (fromHost) {
        const given = hostGives(HOST, record.gift, record.fuel);
        if (given) main.append(el("p", given, "lede host-gives"));
    } else main.append(rows());
    // (Asked while the person chooses a name; the page does not wait for it.)
    void askNext(hostOf("x-signup"), record.id).then((told) => (next = told));

    const form = el("form");
    form.noValidate = true;
    const label = el("label", LABEL);
    label.htmlFor = WORDS.id!;
    const field = el("div", undefined, "field");
    const input = nameField(el("input"));
    input.setAttribute("aria-describedby", "handle-says");
    field.append(el("span", "@"), input);
    const says = el("p", RULE, "says");
    says.id = "handle-says";
    says.setAttribute("role", "status");
    const go = el("button", "Create passkey", "button primary");
    go.type = "submit";
    go.disabled = true;
    const note = el("p", `Your passkey is secured by your password manager or hardware key, so you never have to remember a password. This invitation can be used once, until ${day(record.expires)}.`, "note");
    const alert = el("p", "", "alert");
    alert.setAttribute("role", "alert");
    alert.hidden = true;
    // WHAT IS SAID IS ABOVE THE FIELD (the rule, what is wrong, what failed): a list a browser draws under a field
    // covers the button for a moment, never words the person has to read.
    // ANOTHER WAY THAN A PASSKEY: the account's secret key, typed on the vault's page (never here). Small text under
    // the button, pressed for the same name the button is.
    const other = el("button", "Other options", "other");
    other.type = "button";
    other.disabled = true;
    form.append(label, says, alert, field, go, other, note);
    main.append(form);

    if (!window.PublicKeyCredential || !navigator.credentials) {
        input.disabled = true;
        alert.textContent = "This browser has no passkeys, and an account here is opened with one. Open the link in a current Safari, Chrome, Edge or Firefox, on a device with a screen lock.";
        alert.hidden = false;
        return;
    }

    // THE NAME, checked as it is typed: the last answer asked for is the one shown.
    let checked = "";
    let free = false;
    let turn = 0;
    let busy = false;
    const draw = () => (other.disabled = go.disabled = busy || !free || checked !== input.value);
    const check = async () => {
        const name = input.value;
        const mine = ++turn;
        free = false;
        checked = "";
        draw();
        says.className = "says";
        if (!name) return void (says.textContent = RULE);
        await new Promise((r) => setTimeout(r, 180));
        if (mine !== turn) return;
        try {
            const standing = await nameCheck(name);
            if (mine !== turn) return;
            checked = name;
            free = standing.ok;
            says.textContent = standing.ok ? `✓ ${name} is free` : standing.problem;
            says.className = standing.ok ? "says ok" : "says bad";
        } catch {
            if (mine !== turn) return;
            says.textContent = "The name could not be checked. Check your connection.";
            says.className = "says bad";
        }
        draw();
    };
    input.addEventListener("input", () => {
        // (What an account's name is written in: typing a capital gives its small letter, and what no name has is not taken.)
        const typed = asTyped(input.value);
        if (typed !== input.value) input.value = typed;
        alert.hidden = true;
        void check();
    });

    const fail = (text: string, detail?: string) => {
        busy = false;
        // (The chain's own words for a refusal that has no sentence of its own: behind "Details", as text.)
        drawFailure<HTMLElement>(alert, text, detail, (tag) => document.createElement(tag), (into, ...parts) => into.append(...parts));
        alert.hidden = false;
        go.textContent = "Create passkey";
        input.disabled = false;
        draw();
    };

    /** `otherWay`: the press was of "Other options" (arrival.ts `vaultWindow`). */
    const begin = (otherWay: boolean) => {
        if (go.disabled) return;
        byKey = otherWay;
        const name = input.value;
        // THE VAULT'S WINDOW, opened in this press (a browser opens none later). It learns the name and where
        // the account goes afterwards: Home, with the welcome its inviter's invite starts.
        const vault = vaultWindow(hostOf("vault"), name, arrivalPath(record.inviter, record.id, next), `${location.origin}${location.pathname}`, otherWay);
        const opened = window.open(vault, "_blank");
        if (!opened) return fail(wayWords(otherWay).noWindow);
        busy = true;
        alert.hidden = true;
        // (The person goes on in the other window: the field is left, and a list a browser drew over it goes with the focus.)
        leaveField();
        input.disabled = true;
        go.textContent = "Continue in the other window…";
        draw();
        void withVault(opened, name, key, fail);
    };
    form.addEventListener("submit", (event) => {
        event.preventDefault();
        begin(false);
    });
    other.addEventListener("click", () => begin(true));
    input.focus();
};

/** The person's last press was "Other options": what is said after it speaks of the secret key (arrival.ts `wayWords`). */
let byKey = false;
/** What is said of a failure the vault's window names by `code`. */
const failed = (code: string): string => (code === "cancelled" || code === "unsupported" ? wayWords(byKey)[code] : (FAILED[code] ?? FAILED.failed!));
const FAILED: { [code: string]: string } = {
    "name-taken": "That name was taken a moment ago. Choose another.",
    "name-invalid": "That name cannot be an account's. Choose another.",
    "ticket-unknown": "This invitation can no longer be used.",
    "ticket-expired": "This invitation has expired.",
    closed: "This network does not take new accounts from this page yet. Tell whoever invited you.",
    "held-here": "This browser already holds an account of that name. Choose another name.",
    "not-confirmed": "The network did not confirm the account in time. Nothing was lost: press again.",
    refused: "The account was not created. Press again, or ask for a new invitation.",
    failed: "The account was not created. Press again.",
};

const withVault = async (vault: Window, name: string, key: { sign: CryptoKey; publicKey: Uint8Array<ArrayBuffer> }, fail: (text: string, detail?: string) => void) => {
    const origin = hostOf("vault");
    let created = false;
    let finished = false;
    // The chain refused twice for the invitation's prepaid fuel. (The vault's window knows the codes of any
    // sign-up and tells this one back as `refused`: this page keeps what it was.)
    let fuelShort = false;
    // The chain's words for the last creation it refused with no code (create.ts `failedReply`): shown with the sentence.
    let detail: string | undefined;

    const create = async (said: { owner?: { key?: unknown; seq?: unknown }; active?: { key?: unknown; seq?: unknown } }) => {
        const part = (spec?: { key?: unknown; seq?: unknown }) => (typeof spec?.key === "string" && /^[0-9a-f]+$/i.test(spec.key) && /^\d+$/.test(String(spec.seq)) ? { key: spec.key.toLowerCase(), seq: String(spec.seq) } : undefined);
        const [owner, active] = [part(said.owner), part(said.active)];
        if (!owner || !active) return { created: false, code: "refused" };
        const { creation } = await ask<{ creation: { sender: string; service: string; method: string; data: string } | null }>(
            `{ creation(account: "${plain(name)}", owner: "${owner.key}", ownerSeq: "${owner.seq}", active: "${active.key}", activeSeq: "${active.seq}") { sender service method data } }`,
        );
        if (!creation) return { created: false, code: "name-invalid" };
        // THE CREATING TRANSACTION, made only now: the vault's window has made the passkey (however long the person
        // took over it) and told the keys. Its header is counted from the head read at this moment, and it is signed
        // and sent at once; if the chain refuses the header's time, once more from a new head (create.ts).
        const sent = await sendFresh(
            node(key.sign),
            { sender: creation.sender, service: creation.service, method: creation.method, rawData: creation.data },
            { service: INVITE_KEY_VERIFIER, rawData: toHex(key.publicKey) },
        );
        if (sent.ok) {
            created = true;
            return { created: true };
        }
        // (The answer was lost, or the chain refused: what the chain says of the name now decides.)
        if (sent.why === "unreachable" && (await stateNow().catch(() => "")) === "used") {
            created = true;
            return { created: true };
        }
        fuelShort = sent.why === OUT_OF_FUEL;
        const reply = failedReply(sent);
        detail = reply.detail;
        return reply;
    };

    const answer = async (said: { ask?: unknown; n?: unknown; [more: string]: unknown }): Promise<object | undefined> => {
        switch (said.ask) {
            case "standing": {
                // Is this invite still one that can be used, and the name still free?
                const [state, standing] = await Promise.all([stateNow(), nameCheck(name)]);
                if (state !== "open") return { created: false, code: state === "expired" ? "ticket-expired" : "ticket-unknown" };
                return { created: false, code: standing.ok ? "not-confirmed" : standing.taken ? "name-taken" : "name-invalid" };
            }
            case "create":
                if (said.name !== name) return { created: false, code: "refused" };
                return create(said as Parameters<typeof create>[0]).catch(() => ({ created: false, code: "not-confirmed" }));
            case "claim": {
                if (!created) return {};
                const { claim } = await ask<{ claim: { accept: string; take: string } | null }>(`{ claim(id: ${parseInt(record.id, 36)}, account: "${plain(name)}") { accept take } }`);
                return claim ? { actions: [{ method: "accept", rawData: claim.accept }, { method: "transfer", rawData: claim.take }] } : {};
            }
            case "send": {
                const bytes = created && typeof said.transaction === "string" ? fromB64url(said.transaction) : undefined;
                return bytes ? await send(bytes) : { ok: false };
            }
            case "failed":
                finished = true;
                if (created) return void arrived(name, false);
                fail(fuelShort ? outOfFuel(fromHost, record.inviter) : failed(String(said.code)), said.code === "refused" && !fuelShort ? detail : undefined);
                return undefined;
            case "done":
                finished = true;
                arrived(name, true);
                return undefined;
        }
        return undefined;
    };

    window.addEventListener("message", (event) => {
        if (event.origin !== origin || event.source !== vault) return;
        const said = event.data as { invite?: unknown; n?: unknown; ask?: unknown } | null;
        if (!said || said.invite !== 1 || typeof said.n !== "number") return;
        const n = said.n;
        void answer(said)
            .catch(() => ({ created: false, code: "not-confirmed" }))
            .then((reply) => {
                if (reply && n) vault.postMessage({ ...reply, invite: 1, n }, origin);
            });
    });
    // The window closed with nothing said: the person closed it.
    const watch = setInterval(() => {
        if (!vault.closed) return;
        clearInterval(watch);
        if (finished) return;
        if (created) arrived(name, false);
        else fail(failed("cancelled"));
    }, 500);
};

/** The account exists. The vault's window has gone on to Home as the account (`there`), or was closed before it did. */
const arrived = (name: string, there: boolean) => {
    leaveField();
    main.replaceChildren(identiconElement(name, 72));
    const line = el("h1");
    line.append("Welcome, ", el("b", `@${name}`));
    main.append(line, el("p", there ? `Your account is made. ${record.network} is open in the other window; this one can be closed.` : wayWords(byKey).signIn, "lede"));
    const home = el("a", `Go to ${record.network}`, "button primary");
    home.href = `${hostOf("home")}${arrivalPath(record.inviter, record.id, next)}`;
    main.append(home);
};

void start().catch((e) => {
    console.error(e);
    over("invited you", "This page could not be shown. Check your connection and open the link again.");
});
