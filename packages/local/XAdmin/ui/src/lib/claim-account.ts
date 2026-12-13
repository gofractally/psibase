// CLAIMING THE PRODUCER'S ACCOUNT AFTER THE BOOT (gofractally/psibase#2529).
//
// The boot leaves the producer's account with no key of its own: on
// auth-delegate, owned by root (rust/psibase boot.rs,
// `ProducerAccount::Unclaimed`). Its person makes their ACCOUNT passkey in
// the chain's Vault, which this page opens in a window of its own
// (`vault.<network>/passkey.html?do=claim&account=<name>`); that window
// hands back the name and the two PUBLIC keys, and nothing else. Then, on
// a press here and one touch of the node's admin passkey:
//
//   POST /vault/challenge      {}  -> {publicKey, nonce, rpId, credentialId}
//   POST /vault/claim-account  {account, owner: {key, seq}, active: {key, seq}, touch: {nonce, box}}
//                              -> the packed SignedTransaction, as bytes
//
// The node's vault makes and signs that one transaction
// (`auth-sig::setKeys`, `accounts::setAuthServ(auth-sig)`, as the account,
// signed by the node's block key); x-admin's service gives it its header
// from the chain's head. This page pushes the bytes, as they are, and
// tells the Vault's window what came of it.
//
// TRY AGAIN. The vault answers the same keys with the SAME bytes for 180
// seconds, and refuses other keys for that long. The transaction itself is
// good for 120 blocks. So a push that failed is sent again as it is while
// it can still be applied; after that the vault is asked again (a new
// touch), and if it still answers the old bytes the person is told how
// long to wait. Nothing loops.
//
// A TEST NODE (`psinode --insecure-test-mode`) has no admin passkey: its
// vault says `development`, asks no touch, and the claim is sent without
// one. The page says that it is a test node.
//
// WHETHER THERE IS ANYTHING TO CLAIM. The vault says which account this
// node's boot left to be claimed (`claimable` in `GET /vault`), and goes on
// saying it after the claim: it cannot see the chain. The chain says
// whether that account is still as the boot left it. The step is shown
// only when both say so (`claimStepFor`).
//
// Nothing here reads `window`: the page gives its `fetch` and its
// passkeys, a test gives its own (test/claim-account.test.mjs).
import { type TransactionTrace } from "./action-stack.ts";
import { NO_PRF, type Passkeys, type UsedPasskey, boxFor, fromBase64Url, prfOf, toBase64Url } from "./admin-login.ts";
import { PRF_INPUT } from "./vault-box.ts";

export interface KeySpec {
    /** The public key: DER SubjectPublicKeyInfo, lower-case hex. */
    key: string;
    /** Its sequence number, in decimal. */
    seq: string;
}

/** What the Vault's window hands over: a name and two public keys. */
export interface Handed {
    name: string;
    owner: KeySpec;
    active: KeySpec;
}

const keySpec = (said: unknown): KeySpec | undefined => {
    const { key, seq } = (said ?? {}) as { key?: unknown; seq?: unknown };
    if (typeof key !== "string" || !/^(?:[0-9a-f]{2}){1,200}$/.test(key)) return undefined;
    if (typeof seq !== "string" || !/^(?:0|[1-9]\d{0,19})$/.test(seq)) return undefined;
    return { key, seq };
};

/** The keys in a message of the Vault's window, if it is exactly that for `account`. Only these members are kept: whatever else a message carried is not passed on. */
export const readHanded = (said: unknown, account: string): Handed | undefined => {
    const { name, owner, active } = (said ?? {}) as { name?: unknown; owner?: unknown; active?: unknown };
    const o = keySpec(owner);
    const a = keySpec(active);
    return name === account && o && a ? { name: account, owner: o, active: a } : undefined;
};

// ------------------------------------------------------- how the account stands

export type Standing = "unclaimed" | "claimed" | "missing";

export const AUTH_DELEGATE = "auth-delg";
export const AUTH_SIG = "auth-sig";
export const ROOT = "root";

/**
 * How an account stands, from what the chain says of it: its auth service
 * (`accounts`; nothing: no such account) and, on auth-delegate, its owner.
 * Unclaimed is exactly what the boot leaves: auth-delegate, owned by root.
 */
export const standingOf = (authService: string | null | undefined, owner: string | null | undefined): Standing => {
    if (!authService) return "missing";
    return authService === AUTH_DELEGATE && owner === ROOT ? "unclaimed" : "claimed";
};

/** The account whose claim step is shown: the one the vault names, while the chain says it is unclaimed. */
export const claimStepFor = (claimable: string | null | undefined, standing: Standing | undefined): string | undefined =>
    claimable && standing === "unclaimed" ? claimable : undefined;

type Fetch = (address: string, init?: RequestInit) => Promise<Response>;

const graphql = async (ask: Fetch, url: string, query: string): Promise<Record<string, unknown>> => {
    const reply = await ask(url, { method: "POST", headers: { "Content-Type": "application/graphql", Accept: "application/json" }, body: query, cache: "no-store" });
    if (!reply.ok) throw new Error(`The chain could not be asked about the account (${reply.status}).`);
    const said = (await reply.json()) as { data?: Record<string, unknown> | null; errors?: { message?: string }[] };
    if (said.errors?.length || !said.data) throw new Error(`The chain could not be asked about the account: ${said.errors?.[0]?.message ?? "no answer"}`);
    return said.data;
};

/** Where each service's queries are asked (the page: `siblingUrl(null, service, "/graphql")`). */
export type ServiceUrl = (service: string) => string;

/** Reads the account's standing from the chain. Throws when the chain cannot be asked: not known is not unclaimed. */
export const readStanding = async (ask: Fetch, url: ServiceUrl, account: string): Promise<Standing> => {
    const name = JSON.stringify(account);
    const accounts = await graphql(ask, url("accounts"), `{ getAccount(accountName: ${name}) { authService } }`);
    const authService = (accounts.getAccount as { authService?: unknown } | null)?.authService;
    if (authService !== AUTH_DELEGATE) return standingOf(typeof authService === "string" ? authService : undefined, undefined);
    const delegate = await graphql(ask, url(AUTH_DELEGATE), `{ owner(account: ${name}) { owner } }`);
    const owner = (delegate.owner as { owner?: unknown } | null)?.owner;
    return standingOf(AUTH_DELEGATE, typeof owner === "string" ? owner : undefined);
};

/** A public key however the chain writes it (PEM, or the hex of its DER), as lower-case hex of its DER. */
export const keyHex = (key: string): string => {
    if (!key.includes("BEGIN")) return key.toLowerCase();
    const body = key.replace(/-----[^-]+-----/g, "").replace(/\s+/g, "");
    return Array.from(atob(body), (c) => c.charCodeAt(0).toString(16).padStart(2, "0")).join("");
};

/** Whether the account's keys on the chain are the ones handed over: it was claimed, and by this claim. */
export const claimedWith = async (ask: Fetch, url: ServiceUrl, handed: Handed): Promise<boolean> => {
    const data = await graphql(ask, url(AUTH_SIG), `{ account(name: ${JSON.stringify(handed.name)}) { owner { key seq } active { key seq } } }`);
    const record = data.account as { owner?: { key?: unknown; seq?: unknown }; active?: { key?: unknown; seq?: unknown } } | null;
    const same = (on: { key?: unknown; seq?: unknown } | undefined, mine: KeySpec) => typeof on?.key === "string" && keyHex(on.key) === mine.key && String(on.seq) === mine.seq;
    return !!record && same(record.owner, handed.owner) && same(record.active, handed.active);
};

// ----------------------------------------------------------------- the touch

export interface Touch {
    nonce: string;
    box: string;
}

/** The node's own words for a request it refused (`{"error"}`), or the status. */
const refusalOf = async (reply: Response): Promise<string> => {
    const text = await reply.text().catch(() => "");
    try {
        const said = (JSON.parse(text) as { error?: unknown }).error;
        if (typeof said === "string" && said) return said;
    } catch {
        // (not JSON)
    }
    return `The node refused the request (${reply.status}).`;
};

const post = async (ask: Fetch, path: string, body: object): Promise<Response> => {
    const reply = await ask(path, { method: "POST", credentials: "same-origin", cache: "no-store", headers: { "Content-Type": "application/json" }, body: JSON.stringify(body) });
    if (!reply.ok) throw new Error(await refusalOf(reply));
    return reply;
};

/**
 * One touch of the admin's passkey for one request of the vault: a fresh
 * challenge of the vault's, the passkey of this session asked for its
 * secret, and the unlock secret in a box to that challenge. The passkey's
 * answer and the secret are wiped where the box is made (`boxFor`).
 */
export const touch = async (ask: Fetch, passkeys: Passkeys): Promise<Touch> => {
    const c = (await (await post(ask, "/vault/challenge", {})).json()) as { publicKey?: unknown; nonce?: unknown; rpId?: unknown; credentialId?: unknown };
    if (typeof c.publicKey !== "string" || typeof c.nonce !== "string" || typeof c.rpId !== "string" || typeof c.credentialId !== "string") throw new Error("The node's answer is not one this page understands.");
    const used = (await passkeys.get({
        publicKey: {
            // (The node does not check this assertion: the box is the proof. The vault's nonce is what is signed.)
            challenge: fromBase64Url(c.nonce),
            rpId: c.rpId,
            allowCredentials: [{ type: "public-key", id: fromBase64Url(c.credentialId) }],
            userVerification: "required",
            extensions: { prf: { eval: { first: PRF_INPUT } } } as AuthenticationExtensionsClientInputs,
        },
    })) as UsedPasskey | null;
    if (!used) throw new Error("The browser gave no passkey.");
    const { box } = await boxFor(prfOf(used), { publicKey: c.publicKey, nonce: c.nonce });
    if (!box) throw new Error(NO_PRF);
    return { nonce: c.nonce, box: toBase64Url(box) };
};

/**
 * The vault signs the claim: the packed SignedTransaction. The body is
 * exactly the name, the two public keys and the touch. NO TOUCH ON A TEST
 * NODE (`psinode --insecure-test-mode`: `development` in `GET /vault`):
 * it has no admin passkey, its vault asks no touch, and x-admin takes a
 * body without one from such a node only.
 */
export const signClaim = async (ask: Fetch, handed: Handed, touched: Touch | undefined): Promise<Uint8Array> => {
    const reply = await post(ask, "/vault/claim-account", {
        account: handed.name,
        owner: { key: handed.owner.key, seq: handed.owner.seq },
        active: { key: handed.active.key, seq: handed.active.seq },
        ...(touched ? { touch: { nonce: touched.nonce, box: touched.box } } : {}),
    });
    const bytes = new Uint8Array(await reply.arrayBuffer());
    if (!bytes.length) throw new Error("The node's vault gave no transaction for the claim.");
    return bytes;
};

// ------------------------------------------------------------------ the claim

export const ALREADY_CLAIMED = "This account has already been claimed.";
/** How long a signed claim can still be applied, counted from when the vault answered it (120 blocks, less a margin). */
export const PUSH_LIFE_MS = 100_000;
/** How long the vault answers a claim with the bytes it signed first. */
export const VAULT_HOLDS_MS = 180_000;

export const waitWords = (seconds: number) =>
    `The claim that was signed has run out of time, and the node's vault signs a new one only ${seconds} seconds from now. Nothing is wrong and nothing was lost: wait, then press Try again.`;

export type ClaimView =
    | { phase: "ready" }
    | { phase: "working"; doing: "touch" | "signing" | "pushing" }
    | { phase: "failed"; step: string; words: string; lines?: string[] }
    | { phase: "already" }
    | { phase: "done" };

export interface ClaimWorld {
    /** One touch of the admin's passkey (`touch`); nothing on a test node, which has none. */
    touch(): Promise<Touch | undefined>;
    /** `signClaim`. */
    sign(handed: Handed, touched: Touch | undefined): Promise<Uint8Array>;
    /** Pushes the bytes and waits for the block (src/lib/push-to-block.ts). */
    push(bytes: Uint8Array): Promise<TransactionTrace>;
    /** How the account stands on the chain now. */
    standing(): Promise<Standing>;
    /** Whether the chain's keys for the account are the handed ones. */
    claimedWith(handed: Handed): Promise<boolean>;
    /** Milliseconds, from a clock that only goes forward. */
    now(): number;
}

const words = (e: unknown) => (e instanceof Error ? e.message : String(e));

/**
 * The claim of one account with the keys handed over. `confirm` is the
 * first press and every "Try again": it never runs twice at once, and each
 * call ends in a view with something to press, or done.
 */
export const claimRun = (handed: Handed, world: ClaimWorld, show: (view: ClaimView) => void) => {
    let view: ClaimView = { phase: "ready" };
    let held: { bytes: Uint8Array; at: number } | undefined;
    let running: Promise<ClaimView> | undefined;
    const set = (next: ClaimView) => (show((view = next)), next);
    const same = (a: Uint8Array, b: Uint8Array) => a.length === b.length && a.every((v, i) => v === b[i]);

    /** A push was refused: because the account has keys already (ours: done; another's: said), or for the node's own reason. */
    const refused = async (trace: TransactionTrace, lines?: string[]): Promise<ClaimView> => {
        let standing: Standing | undefined;
        try {
            standing = await world.standing();
            if (standing === "claimed") return set((await world.claimedWith(handed)) ? { phase: "done" } : { phase: "already" });
        } catch {
            // (The chain could not be asked: the push's own words are what is known.)
        }
        return set({ phase: "failed", step: "Sending the claim", words: trace.error ?? "The transaction was not applied.", lines });
    };

    const attempt = async (): Promise<ClaimView> => {
        let step = "Confirming with the admin passkey";
        try {
            // A claim signed a moment ago is sent again AS IT IS while it can still be applied.
            const fresh = held && world.now() - held.at < PUSH_LIFE_MS;
            if (!held || !fresh) {
                const stale = held;
                set({ phase: "working", doing: "touch" });
                const touched = await world.touch();
                step = "Signing the claim";
                set({ phase: "working", doing: "signing" });
                const bytes = await world.sign(handed, touched);
                if (stale && same(stale.bytes, bytes)) {
                    // The vault still answers the claim it signed first, which can no longer be applied.
                    const left = Math.max(1, Math.ceil((stale.at + VAULT_HOLDS_MS - world.now()) / 1000));
                    return set({ phase: "failed", step: "Signing the claim", words: waitWords(left) });
                }
                held = { bytes, at: world.now() };
            }
            step = "Sending the claim";
            set({ phase: "working", doing: "pushing" });
            const trace = await world.push(held!.bytes);
            if (!trace.error) return set({ phase: "done" });
            return await refused(trace);
        } catch (e) {
            return set({ phase: "failed", step, words: words(e) });
        }
    };

    return {
        view: () => view,
        confirm: (): Promise<ClaimView> => {
            if (view.phase === "done" || view.phase === "already") return Promise.resolve(view);
            return (running ??= attempt().finally(() => (running = undefined)));
        },
    };
};

export type ClaimRun = ReturnType<typeof claimRun>;

// ------------------------------------------------------- the Vault's window

/** The member that marks a message as a claim's (packages/user/Vault/ui/src/passkey/claim.ts). */
export const CLAIM_TAG = "claim";

/** The address this page opens: the chain's Vault, in its claim mode. */
export const vaultClaimUrl = (vaultOrigin: string, account: string) => `${vaultOrigin}/passkey.html?${new URLSearchParams({ do: "claim", account })}`;

export interface Desk {
    /** A message event of this page: answered if it is the Vault's window's. */
    onMessage(event: { origin: string; source: unknown; data: unknown }): void;
    /** What became of the claim: the Vault's window, if it waits for it, is told. */
    settle(outcome: { claimed: true } | { claimed: false; words: string }): void;
}

/**
 * This page's side of the conversation with the Vault's window. Only a
 * message from the Vault's origin AND from the window this page opened is
 * read; every answer is posted to the Vault's origin and no other.
 *   begin -> {standing, name}      keys -> (later) {claimed} or {claimed: false, words}
 */
export const claimDesk = (options: {
    account: string;
    vaultOrigin: string;
    /** The window this page opened, once it has. */
    opened: () => { postMessage(data: unknown, origin: string): void } | null | undefined;
    standing: () => Promise<Standing>;
    /** The Vault's window handed the keys over. */
    onHanded: (handed: Handed) => void;
    /** The Vault's window says it is finished, or that it made nothing (`code`). */
    onTold?: (what: "done" | "failed", code?: string) => void;
}): Desk => {
    let waiting: number | undefined;
    let settled: { claimed: true } | undefined;
    const answer = (n: number, body: object) => options.opened()?.postMessage({ ...body, [CLAIM_TAG]: 1, n }, options.vaultOrigin);
    return {
        onMessage: (event) => {
            const opened = options.opened();
            if (!opened || event.origin !== options.vaultOrigin || event.source !== opened) return;
            const said = event.data as ({ n?: unknown; ask?: unknown; name?: unknown; code?: unknown } & Record<string, unknown>) | null;
            if (!said || said[CLAIM_TAG] !== 1 || typeof said.n !== "number") return;
            if (said.ask === "begin") {
                if (said.name !== options.account) return;
                const n = said.n;
                void options.standing().then(
                    (standing) => answer(n, { standing, name: options.account }),
                    () => undefined,
                );
            } else if (said.ask === "keys") {
                const handed = readHanded(said, options.account);
                if (!handed) return answer(said.n, { claimed: false, words: "The keys were not ones this page can pass on." });
                // (Asked again after it is done: the answer it missed.)
                if (settled) return answer(said.n, settled);
                waiting = said.n;
                options.onHanded(handed);
            } else if (said.ask === "done" || said.ask === "failed") {
                options.onTold?.(said.ask, typeof said.code === "string" ? said.code : undefined);
            }
        },
        settle: (outcome) => {
            if (outcome.claimed) settled = outcome;
            if (waiting !== undefined) answer(waiting, outcome);
            waiting = undefined;
        },
    };
};
