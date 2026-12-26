// THE SERVERS A CONNECTION MAY TRY, AS THE DOCK HANDS THEM TO AN APP (`dock.peer.iceServers()`; gofractally/psibase#3024).
//
// A host may run a relay (STUN/TURN) beside its node (packages/local/XFiles/RELAY.md): its door `GET /v1/ice` gives a
// SIGNED-IN account the relay's addresses and a credential that ends in an hour, and what the relay then carries is
// counted to that account, under the app whose session asked: `home`, the dock (packages/user/Hosts/DESIGN.md, "The
// relay"). So it is the dock that asks, for the account signed in, and hands the servers to the app's page that asked
// it (peer.ts: the same gate as every call of `dock.peer`). An app's page asks no host. EACH PERSON USES THEIR OWN
// HOST'S RELAY and is counted for their own end of a connection.
//
// WHICH HOST: the first of the hosts the account lists as its own (the Hosts registry's `hosts_of`: "the first is its
// first choice"). An account that lists none, or whose host runs no relay, is given empty lists: that is how most
// accounts are and no failure, and a direct connection is tried.
//
// WHEN THE HOST IS ASKED: ONLY WHEN AN APP ASKS THE DOCK, and then only where the dock holds nothing that still
// holds. A credential is kept in memory, and handed to every app that asks, until the host's own time to ask again
// (`refresh_ms` before its end); the ask that comes after that asks the host anew. An answer without servers is kept
// for `HOLD_MS`, so that a page that asks in a loop does not make the dock knock at the person's host in a loop.
// Questions that come while one is under way wait for that one. NOTHING HERE RUNS BY A CLOCK: no refresh, no
// polling. (The one timer, `WAIT_MS`, bounds how long an app waits for the host before it is told to go on without.)
//
// WHY THERE ARE NONE IS KEPT APART FROM "THERE IS NONE" (`IceWhy`, common-lib dock.ts). `no-host` and `no-relay`:
// there is none. Every other word: there may be a relay, and no servers could be had from it now. The app gets empty
// lists either way, with the word beside them, so that a page can say which it is and never shows "could not be
// asked" as "has none".
//
// THE HOST'S ANSWER IS THE HOST'S WORD AND IS NOT TRUSTED: only a 200 is read; a body larger than an answer can be
// is not unpacked; the record is unpacked by psio (./host-relay-codec.ts: no byte is read by hand) and taken WHOLE OR NOT
// AT ALL (`serversOf`: every address one of a relay's, the counts and lengths within the wire's own bounds). What
// fails is `unreadable` and nothing of it reaches an app.
//
// THE PERSON'S OWN SERVERS (issue 3024 part 3: a setting in Home, NOT BUILT). What an app is handed is what the host
// gave AND what the person configured themselves, so that nobody depends on a host's relay: `joined` is the one place
// the two are put together, and `own` is where the setting will be read. It gives none today.
//
// NOT BUILT: THE WAY FROM THE DOCK TO A HOST (`ask`, below). The dock's page may contact no host itself (its content
// policy, and XFILES.md "Reaching a host: one path": a request to a host is made by a client plugin, through the
// supervisor, in an envelope that carries the session's token). The dock's own client plugin has no such call yet,
// and the dock holds no session at any host. Until it has, main.ts hands this file an `ask` that fails, and an
// account that lists a host is answered `unreachable`, which is true: its host was not asked.
//
// Nothing here touches the document, the network or a clock of its own: tested without a browser, against a played
// host (./host-relay.test.ts).
import type { IceServers, IceWhy } from "../../../CommonApi/common/packages/common-lib/src/dock";

/** How long an answer of the host's that gave no servers stands before the host is asked again. */
export const HOLD_MS = 30_000;
/** How long an app's question waits for the host. After it the app is told `unreachable` and goes on; the host's answer, when it comes, is kept for the next. */
export const WAIT_MS = 4000;
/** The wire's own figures (packages/local/XFiles/wire/src/lib.rs `ICE_MS`; the service's `/config`): a credential lasts an hour, and a host names at most eight addresses of at most 200 letters. */
export const ICE_MS = 3_600_000;
export const MAX_URLS = 8;
export const MAX_URL = 200;
/** The most letters of a credential's name and of its password. (As the wire makes them: about 60 and 28.) */
export const MAX_TEXT = 128;
/** The most bytes of an answer that is unpacked. (The largest the wire can make is under 2 KiB.) */
export const MAX_ANSWER = 4096;

/**
 * WHAT THE HOST ANSWERED AT `GET /v1/ice`, as the envelope of `POST /v1/as` hands it over (`wire::EnvelopedAnswer`):
 * the door's own status, its `X-Files-State` word ("" with none), and its body (for a 200: the packed record `Ice`).
 */
export type HostSaid = { status: number; state: string; body: Uint8Array };

/** The servers of one source: the host's, or the person's own. */
export type Servers = Pick<IceServers, "stun" | "turn">;
/** What the host's relay came to: its servers, or why there are none. */
export type FromHost = Servers & { why?: IceWhy };

/** The host's refusals that have a word of their own, by the door's status and its state word (`wire::state`): both must fit. */
const REFUSALS: ReadonlyMap<string, IceWhy> = new Map([
    ["404 no-relay", "no-relay"],
    ["503 no-relay-secret", "no-relay-secret"],
    ["503 locked", "locked"],
    ["429 too-often", "too-often"],
    ["429 over-allowance", "over-allowance"],
]);
/** Why a host that did not answer 200 gave no servers. ONLY ITS OWN 404 `no-relay` SAYS THERE IS NO RELAY: any other answer is a refusal. */
export const refusalOf = (status: number, state: string): IceWhy => REFUSALS.get(`${status} ${state}`) ?? "refused";

const whole = (n: unknown): number | undefined => (typeof n === "bigint" && n >= 0n && n <= BigInt(Number.MAX_SAFE_INTEGER) ? Number(n) : undefined);
const printable = (text: unknown, most: number): text is string => typeof text === "string" && text.length <= most && /^[\x21-\x7e]+$/.test(text);

/**
 * THE RECORD `Ice` AS PSIO READ IT, CHECKED: the servers it names, when its credential ends and how long before that
 * the host is asked again (milliseconds, the host's). Null: it is not one, and nothing of it is used. One to eight
 * addresses, each a relay's (`stun:`, `turn:`, `turns:`) in printable letters; a name and a password; two whole
 * numbers. The `stun:` addresses need no credential; the others share the one the record carries.
 */
export const serversOf = (read: unknown): (Servers & { expires_ms: number; refresh_ms: number }) | null => {
    const of = read as { urls?: unknown; username?: unknown; credential?: unknown; expires_ms?: unknown; refresh_ms?: unknown } | null;
    if (!of || typeof of !== "object") return null;
    const { urls, username, credential } = of;
    if (!Array.isArray(urls) || urls.length === 0 || urls.length > MAX_URLS) return null;
    if (!urls.every((url): url is string => printable(url, MAX_URL) && /^(stun|turns?):./.test(url))) return null;
    if (!printable(username, MAX_TEXT) || !printable(credential, MAX_TEXT)) return null;
    const expires_ms = whole(of.expires_ms);
    const refresh_ms = whole(of.refresh_ms);
    if (!expires_ms || refresh_ms === undefined) return null;
    const stun = urls.filter((url) => url.startsWith("stun:"));
    const relayed = urls.filter((url) => !url.startsWith("stun:"));
    return { stun, turn: relayed.length ? [{ urls: relayed, username, credential, expires: Math.floor(expires_ms / 1000) }] : [], expires_ms, refresh_ms };
};

/**
 * THE ONE PLACE WHERE WHAT THE HOST GAVE AND WHAT THE PERSON CONFIGURED THEMSELVES ARE JOINED: both are kept, the
 * host's first. `why` is about the host alone, and stays where the person's own servers fill the lists. (A page takes
 * at most sixteen of each kind, common-lib dock.ts: a host gives at most eight addresses and one credential.)
 */
export const joined = (host: FromHost, own: Servers): IceServers => ({ stun: [...host.stun, ...own.stun], turn: [...host.turn, ...own.turn], ...(host.why ? { why: host.why } : {}) });

export interface HostRelay {
    /** The servers for `account`, who is signed in: its host's and its own. Never rejects: where the host gave none, `why` says so. */
    servers(account: string): Promise<IceServers>;
    /** The account changed, or nobody is signed in: nothing of the last one is kept, and what is still on its way is kept for nobody. */
    reset(): void;
}

export const hostRelayOf = (deps: {
    /** The hosts the signed-in account lists as its own, in its order (the Hosts registry's `hosts_of`). Rejects: the list could not be read. */
    hosts(): Promise<string[]>;
    /** `GET /v1/ice` at `host` (the account of one of the person's own hosts), with the dock's session there: what the host answered. Rejects: it was not asked, or no answer came. Always settles. */
    ask(host: string): Promise<HostSaid>;
    /** The record `Ice` out of an answer's body, by psio (./host-relay-codec.ts). Null: the bytes are not one. */
    read(body: Uint8Array): Promise<unknown>;
    /** The servers the person configured themselves (issue 3024 part 3). */
    own(): Servers;
    now(): number;
    later(run: () => void, ms: number): () => void;
}): HostRelay => {
    type Held = { from: FromHost; until: number };
    type Question = { account: string; answer: Promise<FromHost> };
    /** What the host's relay came to for `account`, and until when it is handed out without asking the host. */
    let kept: (Held & { account: string }) | undefined;
    /** The one question to a host that is under way. */
    let asking: Question | undefined;
    /** Each account's things are its own: what was asked for the last one is kept for nobody and handed to nobody. */
    let era = 0;

    const none = (why: IceWhy): Held => ({ from: { stun: [], turn: [], why }, until: deps.now() + HOLD_MS });

    /** The account's own host is asked, once. Never rejects. */
    const fromHost = async (): Promise<Held> => {
        let hosts: string[];
        try {
            hosts = await deps.hosts();
        } catch {
            // (A list that could not be read is not a list with nothing in it.)
            return none("unreachable");
        }
        const host = hosts[0];
        if (host === undefined) return none("no-host");
        const asked = deps.now();
        let said: HostSaid;
        try {
            said = await deps.ask(host);
        } catch {
            return none("unreachable");
        }
        if (!said || typeof said.status !== "number" || typeof said.state !== "string") return none("unreadable");
        if (said.status !== 200) return none(refusalOf(said.status, said.state));
        if (!(said.body instanceof Uint8Array) || said.body.length > MAX_ANSWER) return none("unreadable");
        let read: unknown;
        try {
            read = await deps.read(said.body);
        } catch {
            return none("unreadable");
        }
        const given = serversOf(read);
        if (!given) return none("unreadable");
        // UNTIL WHEN IT IS HANDED OUT: the host's own time to ask again, and never later than an hour less that
        // time after the question by THIS device's clock (a host whose clock is ahead of the device's cannot have
        // a credential handed out past its end).
        return { from: { stun: given.stun, turn: given.turn }, until: Math.min(given.expires_ms, asked + ICE_MS) - given.refresh_ms };
    };

    /** The host is asked for `account`: the one question under way. What it comes to is kept, in this account's time only. */
    const begin = (account: string): Question => {
        const mine = era;
        const question: Question = {
            account,
            answer: fromHost().then((got) => {
                // (The account changed meanwhile: nothing of the last one's is kept, or handed to who still waits.)
                if (mine !== era) return { stun: [], turn: [], why: "unreachable" };
                if (asking === question) asking = undefined;
                // (Kept until `until`. What is already due to be asked again as it arrives is handed to who waits
                // and to nobody after.)
                kept = { account, ...got };
                return got.from;
            }),
        };
        return (asking = question);
    };

    return {
        servers(account) {
            if (kept && kept.account === account && deps.now() < kept.until) return Promise.resolve(joined(kept.from, deps.own()));
            const question = asking?.account === account ? asking : begin(account);
            return new Promise<IceServers>((resolve) => {
                let over = false;
                const say = (from: FromHost) => {
                    if (over) return;
                    over = true;
                    stop();
                    resolve(joined(from, deps.own()));
                };
                // (The question goes on: the host's answer, when it comes after this, is kept for the next ask.)
                const stop = deps.later(() => say({ stun: [], turn: [], why: "unreachable" }), WAIT_MS);
                void question.answer.then(say);
            });
        },
        reset() {
            era++;
            kept = undefined;
            asking = undefined;
        },
    };
};
