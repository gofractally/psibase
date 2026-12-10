// What the bridge's page of one chain and the check window of another
// say to each other (LANDING-FLOW.md; the design book's flow D). Both
// sides use this file, so neither can drift from the other.
//
// THE RULES. Each side posts only to the other's exact origin and reads
// only what came from it; the browser, not the message, says where a
// message is from. A message is an object of exactly one of the shapes
// below; anything else is not read. An answer is advice: the sending page
// believes nothing that matters on the window's word.

/** A body as a link carries one: base64 with - and _. */
const BODY = /^[A-Za-z0-9_-]{1,2800}$/;
const CHAIN = /^[0-9a-f]{64}$/;
const ID = /^[A-Za-z0-9]{8,64}$/;
const DIGITS = /^[0-9]{1,20}$/;

/** Sending page to window: can this transfer be received there? Repeated until heard. */
export type Ask = { bridge: 1; type: "ask"; id: string; fromChain: string; body: string };
/** Window to sending page: the question arrived. */
export type Heard = { bridge: 1; type: "heard"; id: string };
/** Window to sending page: yes or no, and the window's own chain. No reason: it is shown in the window. */
export type Answer = { bridge: 1; type: "answer"; id: string; ok: boolean; chain: string };
/**
 * Sending page to window: the transfer that was sent, to be received.
 * `proof`: the proof of it, exported on the sending chain by the sender,
 * for the window to attach as it was given (base64 as a body's). Null
 * the first time: the window answers `want`, and the sending page posts
 * again, the same id, with the proof.
 */
export type Post = { bridge: 1; type: "post"; id: string; fromChain: string; seq: string; body: string; proof: string | null };
/**
 * Window to sending page, for a transfer handed over without its proof:
 * how many changes of the sending chain's producers the window's chain
 * has followed, so that the proof the sender exports starts there.
 */
export type Want = { bridge: 1; type: "want"; id: string; changes: number };
/**
 * Window to the page that opened it, every second while it is open: "I
 * am here". A sending page that came back from the wallet (a new
 * document, which may not open a window without a press) gets the window
 * back from this message's source. It says nothing else.
 */
export type Here = { bridge: 1; type: "here"; id: string };
/**
 * Window to the page that opened it, once: "this is a NEW window" (it
 * held nothing from before). A page that had a window of this network
 * open earlier in the same tab then knows the browser did not bring
 * that one forward, and says that it may still be open.
 */
export type Fresh = { bridge: 1; type: "fresh"; id: string };
/**
 * Window to sending page: it was posted, or not. Advice. `by`: the
 * account of the window's network that delivered it (whoever is signed
 * in there, which need not be the sender's account); empty where this
 * press delivered nothing.
 */
export type Posted = { bridge: 1; type: "posted"; id: string; ok: boolean; by: string };
const ACCOUNT = /^[a-z][a-z0-9-]{0,17}$/;
/**
 * Sending page to window: "which network are you?", asked to CONNECT that
 * network here (the front page's "Add a network"). No account is needed
 * to answer: what is answered is that network's own public word.
 */
export type WhichNetwork = { bridge: 1; type: "network"; id: string };
/**
 * Window to sending page: its network's id; `claim`: that its block
 * producers are its own, with the proof (bytes, base64url), which this
 * network's relay checks when the person connects it; `name`: its proven
 * name the same way, or "" where it has none it can prove yet. Advice
 * until relay has checked it.
 */
export type Offered = { bridge: 1; type: "offered"; id: string; chain: string; claim: string; name: string };
export type Message = Ask | Heard | Answer | Post | Want | Posted | Here | Fresh | WhichNetwork | Offered;
const BYTES = /^[A-Za-z0-9_-]{1,2000000}$/;

/** Bytes as text a message carries (base64url, no padding), and back. Null: not that. */
export const toText = (bytes: ArrayLike<number>): string => {
    let binary = "";
    for (let i = 0; i < bytes.length; i++) binary += String.fromCharCode(bytes[i]);
    return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
};
export const toBytes = (text: string): number[] | null => {
    if (text !== "" && !BYTES.test(text)) return null;
    try {
        const binary = atob(text.replace(/-/g, "+").replace(/_/g, "/"));
        return Array.from(binary, (c) => c.charCodeAt(0));
    } catch {
        return null;
    }
};

const keys = (value: object, ...names: string[]) => Object.keys(value).length === names.length && names.every((name) => name in value);

/** A message of exactly one of the shapes; null for anything else. */
export const readMessage = (data: unknown): Message | null => {
    if (typeof data !== "object" || data === null || Array.isArray(data)) return null;
    const m = data as Record<string, unknown>;
    if (m.bridge !== 1 || typeof m.id !== "string" || !ID.test(m.id)) return null;
    const chain = (v: unknown): v is string => typeof v === "string" && CHAIN.test(v);
    const body = (v: unknown): v is string => typeof v === "string" && BODY.test(v);
    switch (m.type) {
        case "ask":
            return keys(m, "bridge", "type", "id", "fromChain", "body") && chain(m.fromChain) && body(m.body) ? { bridge: 1, type: "ask", id: m.id, fromChain: m.fromChain, body: m.body } : null;
        case "heard":
            return keys(m, "bridge", "type", "id") ? { bridge: 1, type: "heard", id: m.id } : null;
        case "here":
            return keys(m, "bridge", "type", "id") ? { bridge: 1, type: "here", id: m.id } : null;
        case "fresh":
            return keys(m, "bridge", "type", "id") ? { bridge: 1, type: "fresh", id: m.id } : null;
        case "answer":
            return keys(m, "bridge", "type", "id", "ok", "chain") && typeof m.ok === "boolean" && chain(m.chain) ? { bridge: 1, type: "answer", id: m.id, ok: m.ok, chain: m.chain } : null;
        case "post":
            return keys(m, "bridge", "type", "id", "fromChain", "seq", "body", "proof") &&
                chain(m.fromChain) &&
                typeof m.seq === "string" &&
                DIGITS.test(m.seq) &&
                body(m.body) &&
                (m.proof === null || (typeof m.proof === "string" && /^[A-Za-z0-9_-]{1,400000}$/.test(m.proof)))
                ? { bridge: 1, type: "post", id: m.id, fromChain: m.fromChain, seq: m.seq, body: m.body, proof: m.proof }
                : null;
        case "want":
            return keys(m, "bridge", "type", "id", "changes") && typeof m.changes === "number" && Number.isInteger(m.changes) && m.changes >= 0 && m.changes <= 0xffffffff
                ? { bridge: 1, type: "want", id: m.id, changes: m.changes }
                : null;
        case "network":
            return keys(m, "bridge", "type", "id") ? { bridge: 1, type: "network", id: m.id } : null;
        case "offered":
            return keys(m, "bridge", "type", "id", "chain", "claim", "name") && chain(m.chain) && typeof m.claim === "string" && BYTES.test(m.claim) && typeof m.name === "string" && (m.name === "" || BYTES.test(m.name))
                ? { bridge: 1, type: "offered", id: m.id, chain: m.chain, claim: m.claim, name: m.name }
                : null;
        case "posted":
            return keys(m, "bridge", "type", "id", "ok", "by") && typeof m.ok === "boolean" && typeof m.by === "string" && (m.by === "" || ACCOUNT.test(m.by))
                ? { bridge: 1, type: "posted", id: m.id, ok: m.ok, by: m.by }
                : null;
        default:
            return null;
    }
};

/** A new id for one exchange: letters and digits the page made. */
export const newId = (random: (bytes: Uint8Array) => Uint8Array = (b) => crypto.getRandomValues(b)): string =>
    Array.from(random(new Uint8Array(12)), (b) => b.toString(16).padStart(2, "0")).join("");

/** A provider as a person types one: a host's name, with a port where it has one. Null: not that. */
export const providerOf = (text: string): string | null => {
    const host = text.trim().toLowerCase();
    return /^[a-z0-9]([a-z0-9.-]{0,251}[a-z0-9])?(:[0-9]{1,5})?$/.test(host) && !host.includes("..") ? host : null;
};

/** `receiver@provider`, as the form takes it. Null: not that. */
export const receiverAt = (text: string): { receiver: string; provider: string } | null => {
    const at = text.trim().split("@");
    if (at.length !== 2) return null;
    const receiver = at[0].trim().toLowerCase();
    const provider = providerOf(at[1]);
    return /^[a-z][a-z0-9-]{0,17}$/.test(receiver) && provider ? { receiver, provider } : null;
};

/** The origin of a provider's bridge, and its check window's address. */
export const bridgeOrigin = (provider: string): string => `https://bridge.${provider}`;
export const checkAddress = (provider: string): string => `${bridgeOrigin(provider)}/check.html`;

/**
 * The provider a site is the bridge of: `https://bridge.<provider>`.
 * Null for any other origin: the check window answers only another
 * chain's bridge page.
 */
export const providerOfSite = (origin: string): string | null => {
    const found = /^https:\/\/bridge\.(.+)$/.exec(origin);
    return found ? providerOf(found[1]) : null;
};

/**
 * WHO MAY ASK THE CHECK WINDOW, by the origin the browser names: another
 * network's bridge page (`https://bridge.<network>`, on its own host), or
 * that network's home page (`https://home.<network>`), which opens the
 * window and passes the bridge's messages on when the bridge runs under
 * the dock. Exactly those two; null for any other origin.
 */
export const askerOfSite = (origin: string): { network: string; through: "bridge" | "home" } | null => {
    const found = /^https:\/\/(bridge|home)\.(.+)$/.exec(origin);
    const network = found ? providerOf(found[2]) : null;
    return found && network ? { network, through: found[1] as "bridge" | "home" } : null;
};

/**
 * THE DOCK'S OWN FIRST MESSAGE to a window it opened for an app: which
 * app of its network asks. The app's name, or null for anything else.
 */
export const dockFrom = (data: unknown): string | null => {
    if (typeof data !== "object" || data === null || Array.isArray(data)) return null;
    const m = data as Record<string, unknown>;
    return m.dock === 1 && m.type === "from" && typeof m.app === "string" && /^[a-z][a-z0-9-]{0,17}$/.test(m.app) && Object.keys(m).length === 3 ? m.app : null;
};
