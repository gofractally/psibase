// What a host is given, made from what any context of the supervisor's
// origin has: `fetch`, `WebSocket`, timers, IndexedDB. Nothing here touches
// `window`, a document or localStorage, so the same function serves a host
// in the supervisor's frame and a host in a worker. What only a document
// has (who is signed in, the key store) is passed in.
import { type NotTheCheckers, fetchCheckersBytes } from "../../../../CommonApi/common/packages/common-lib/src/checkers";
import { failedAnswer } from "../../../../CommonApi/common/packages/common-lib/src/refusal";
import { accountNumber } from "../sign-in/account-keys";
import { socketCodec } from "./codec";
import { door } from "./door";
import { failure } from "./events";
import { SIGN_IN_REFUSED } from "./failure";
import { AT_LEAST_BLOCK, WAITED, blockNumber } from "./floor";
import type { HostDeps, SubmitRequest, Submitted } from "./host";
import { notTaken as answerNotTaken } from "./not-taken";
import { OWN_NAMES, createPql } from "./pql";
import { QUERY_WORDS_SHOWN, refusedQuery } from "./refused-query";
import { createTableStore, indexedDbBackend, memoryBackend } from "./tables";
import { idbSubscribed, memorySubscribed } from "./subscribed";
import { idbOutside, memoryOutside } from "./outside-store";
import { idbBackground, memoryBackground } from "./background-store";
import type { OutsideRequest, OutsideResponse } from "./outside";
import type { AppKeyRequest, AppKeySaid } from "./app-keys";
import type { Channel } from "./host";
import { PLUGIN_PATH } from "./site-changed";
import { compileResponse } from "./wasm-module";

export type Environment = {
    user: string;
    /** While a role is in use (./acting.ts): the account the plugins are told. Their own tables are that account's. */
    told?: string;
    /** The user's token as it is now. */
    token(): string | undefined;
    /** The chain's id, hex. */
    chain: string;
    session: number;
    /** The address of `path` at `app`'s host on this network. */
    sibling(app: string, path: string): string;
    /** Signs and pushes: only a document of the supervisor's origin can. */
    submit(request: SubmitRequest): Promise<Submitted>;
    /** The node no longer takes the token. True: the frames were asked for it now (remote.ts `ask`). */
    refused?(): boolean | void;
    /** A request to a host outside the network, for the plugin of `via`, made through the `/host.html` frame of `channel` (outside.ts). */
    outside(request: OutsideRequest, channel: Channel, via: string): Promise<OutsideResponse>;
    /** Has the vault's frame use the user's key in an app (app-keys.ts), through one of this user's `/host.html` frames: the one that has the page `channel`, where one is named. */
    appKeys?(request: AppKeyRequest, channel?: Channel): Promise<AppKeySaid>;
    /** Has this host's pages make room for a Wasm memory (./room.ts). Only a host that is not in the page itself has it. */
    makeRoom?(): Promise<void>;
    log(line: string): void;
};

let broker: Promise<WebAssembly.Module> | undefined;

/**
 * `supervisor.wasm`, compiled: one for every host of this context, asked for
 * ONCE. It needs nobody's token (it is the supervisor's own file), so a
 * context asks for it as soon as it runs (worker.ts: before a frame has said
 * who the user is), and a host asks for an app's client plugin WHILE this is
 * on its way instead of after it: the two files cost one round trip, not two.
 */
export const loadBroker = (url: string): Promise<WebAssembly.Module> => {
    const loading = (broker ??= compileResponse(fetch(url)));
    // A load that failed is tried again by the next host.
    loading.catch(() => broker === loading && (broker = undefined));
    return loading;
};

/**
 * WHY THE LIST OF KEY CHECKERS WAS NOT HAD, as a client plugin is told (its `key_checkers`): a failure of the
 * kind `host` (the host could not get what was asked: the kind the terminal's host gives `account_of` where the
 * node could not be read), so that it is never taken for the plugin's own words. Not `refused`: that is said of
 * a query of the plugin's OWN service, which this is not. ONE KIND, AND THE WORDS TELL THE THREE APART. Which of
 * the three it is, is read from what the one reader carries as data (common-lib checkers.ts `NotTheCheckers`),
 * never from its words:
 *  - the node ANSWERED with another status (404: it has no such path): the status, and the node's own words as
 *    any refused query's are read (refused-query.ts);
 *  - it answered 200 as something that is not bytes: the content type it came as. One that is missing, empty
 *    or only spaces is said as `no content type`, never as `()`: a browser hands an empty header and a missing
 *    one alike, so no host tells them apart;
 *  - it was NOT REACHED (nothing is carried): why, in the words of what was thrown.
 */
const checkersNotRead = (e: unknown): string => {
    const not = "the node did not say which code checks a key";
    const answered = e as Partial<NotTheCheckers> | null | undefined;
    if (typeof answered?.status !== "number") return failure("host", `${not}: it was not reached (${String((e as Error)?.message ?? e)})`);
    if (answered.status === 200) return failure("host", `${not}: its answer is not bytes (${answered.type?.trim() ? answered.type : "no content type"})`);
    const words = Array.from(failedAnswer(answered.status, answered.said ?? "").words).slice(0, QUERY_WORDS_SHOWN).join("");
    return failure("host", `${not} (${answered.status})${words ? `: ${words}` : ""}`);
};

export const makeDeps = async (env: Environment): Promise<HostDeps> => {
    const { user, chain } = env;
    let tables;
    try {
        tables = createTableStore(env.told ?? user, indexedDbBackend(chain, env.told ?? user));
    } catch {
        tables = createTableStore(env.told ?? user, memoryBackend());
    }
    const authorized = (): Record<string, string> => {
        const token = env.token();
        return token ? { Authorization: `Bearer ${token}` } : {};
    };
    // WHETHER AN ANSWER SAYS THAT THE SIGN-IN IS NOT TAKEN: the one rule (./not-taken.ts). ONLY THE NODE'S SIGN SAYS
    // IT, on whatever answer the request got; the status does not. (Read by the status, an app's service that
    // refuses one read of its own plugin with a 403 would have the token asked for again; where the key store has no
    // other, the session would end on every page of every app, under a token the node took.)
    // A REQUEST THAT CARRIED NO TOKEN (`under`, the headers it left with, has no `Authorization`) can get no sign:
    // there the node's 401 says "sign in", and a 403 is the answerer's own word there too.
    // Every answer read here is of a host of this network (`env.sibling`). An outside host's never comes this way:
    // the host is handed its status, content type and body, and no header (host.ts `outside`).
    const notTaken = (res: Response, under: Record<string, string>): boolean => answerNotTaken(res, "Authorization" in under);
    // THE FLOOR (floor.ts): "answer at this block or later if you can". A node that knows the header waits
    // for the block, for a bounded time; one that does not answers at once, as it always did. No new
    // preflight comes of it: these requests are preflighted already (their content type, the token), and
    // the node allows whatever header a preflight asks for.
    const floor = (atLeast: number | undefined): Record<string, string> => (blockNumber(atLeast) ? { [AT_LEAST_BLOCK]: String(atLeast) } : {});
    // THE REQUEST ITSELF FAILED: a failure of the kind `host` (the host could not do what was asked of it), the
    // sentence of what was thrown after it as it is. A sentence with no kind before it is read by a client plugin as
    // the answering module's own word (rust/psibase_client_plugin `failure_parts`), and the browser's "the network is
    // away" is no word of a service. WHICH FAILURES ARE THESE is decided by where the request ended, never by a word
    // of the sentence: the two awaits of `send` that are the request (the node was not reached: `fetch` threw; a
    // 200's body broke off while it came). An answer of the node is not one, whatever its status. THE FAILURE CARRIES
    // THE MARK OF ONE (failure.ts `failedAsRequest`), for those that put words of their own over a failed read of an
    // answer.
    const requestFailed = (e: unknown) => Object.assign(new Error(failure("host", String((e as Error)?.message ?? e))), { requestFailed: true });
    // A query AS IT IS, to the door of its content type. (What a plugin or the host asks goes through
    // `post` below, which compiles GraphQL text for a service that takes pql.)
    const send = async (app: string, contentType: string, body: Uint8Array, tellRefused: boolean, atLeast?: number) => {
        // GraphQL text to `/graphql`, as ever; a pql request to `/pql` and the pql schema from
        // `/pql-schema` (door.ts): the same session, the same floor, the same stamp of the answer.
        const to = door(contentType);
        if (to?.method === "GET" && body.length > 0) throw new Error(failure("host", `a query for ${contentType} has no body`));
        const under = authorized();
        const res = await fetch(
            env.sibling(app, to?.path ?? "/graphql"),
            to?.method === "GET"
                ? { method: "GET", headers: { ...under, ...floor(atLeast) } }
                : {
                      method: "POST",
                      headers: { "Content-Type": to?.contentType ?? contentType, ...under, ...floor(atLeast) },
                      body: body as BodyInit,
                  },
        ).catch((e: unknown) => {
            throw requestFailed(e);
        });
        // THE SIGN-IN IS NOT TAKEN (`notTaken`): what came with the answer, a 200's body too, was made for nobody
        // and is not handed on.
        if (notTaken(res, under)) {
            if (tellRefused) env.refused?.();
            throw new Error(SIGN_IN_REFUSED);
        }
        // ANY OTHER ANSWER THAT IS NOT OK, a 401 and a 403 too, is the service's own word about this query: the
        // query fails in the service's words, and nothing of the sign-in's follows.
        if (!res.ok)
            throw new Error(refusedQuery(res.status, await res.text().catch(() => "")));
        // The block the answer is as of, where the node says it (gofractally/psibase#2357).
        // (Both are exposed to a page of another origin by the node's Access-Control-Expose-Headers.)
        const block = Number(res.headers.get("Psibase-Block") ?? 0);
        const id = res.headers.get("Psibase-Block-Id") ?? "";
        // A parked request's answer says for how long (`Psibase-Waited`); where the header cannot be read
        // (a node that does not expose it) the answer reads as not waited for, which only asks again sooner.
        const waited = res.headers.get(WAITED);
        return {
            ...(waited !== null && /^[0-9]{1,9}$/.test(waited.trim()) ? { waited: Number(waited.trim()) } : {}),
            body: new Uint8Array(
                await res.arrayBuffer().catch((e: unknown) => {
                    throw requestFailed(e);
                }),
            ),
            block: Number.isSafeInteger(block) && block > 0 ? block : 0,
            id: /^[0-9a-fA-F]{64}$/.test(id) ? id.toLowerCase() : "",
        };
    };
    // GraphQL text is compiled HERE for a service that publishes a pql schema, and goes to its `/pql`
    // (pql.ts): one compiler and one set of schemas for every app. Whether a service has one is asked
    // once: found, not found, or (a node that refuses this caller the path: a guest) not said.
    const pql = createPql({
        post: send,
        schema: async (app) => {
            const res = await fetch(env.sibling(app, "/pql-schema"), { headers: authorized() });
            if (res.status === 401 || res.status === 403) return "unasked";
            return res.ok ? new Uint8Array(await res.arrayBuffer()) : undefined;
        },
    });
    const post = pql.post;
    /**
     * THE SIGN-IN IS NOT TAKEN (`notTaken`), AT A FILE OF AN APP'S SITE (its client plugin, its terminal view): the
     * answer is NO ANSWER ABOUT THE FILE, WHATEVER ITS STATUS. It is not the file (a 2xx), and it is not "the app has
     * none" (a 404). A site's stored file is the same for everyone and never carries the node's sign; an answer at a
     * file's path that does came from a server that is told who asks, and it was told "nobody". So this is read
     * FIRST, before the status, as at a query (`send`): the frames are asked for the token again, and the asking
     * FAILS, so that the next page that asks tries again.
     */
    const signInNotTaken = () => {
        env.refused?.();
        return new Error(SIGN_IN_REFUSED);
    };
    /**
     * Why a file of an app's site (`what`) was not had, for an answer that is neither the file nor "not there" and
     * says nothing of the sign-in: a 401 or a 403 with no sign, to a request that carried a token, is the answerer's
     * own word about the file, said with its status like any other.
     */
    const notGiven = (app: string, what: string, res: Response) => new Error(failure("refused", `the node did not give ${app}'s ${what} (${res.status})`));
    return {
        user,
        ...(env.told ? { told: env.told } : {}),
        chain,
        pql,
        token: env.token,
        // (For what the host finds out by itself: the node closed its event socket for the token. events.ts.)
        refused: env.refused,
        session: env.session,
        broker: () => loadBroker(env.sibling("supervisor", "/supervisor.wasm")),
        loadPlugin: async (app) => {
            // A network that lets nobody in unidentified asks who this is
            // for an app's files too.
            const under = authorized();
            const res = await fetch(env.sibling(app, PLUGIN_PATH), { headers: under });
            // A token the node no longer takes (the user signed out of an app a moment ago: the token
            // was retired, and this host has not been told the new one yet; the node's sign is on the
            // answer, `notTaken`) is a REFUSAL, as for a query, whatever the answer's status
            // (`signInNotTaken`): this load FAILS, so that the next page that asks tries again.
            if (notTaken(res, under)) throw signInNotTaken();
            if (res.ok) return res;
            // ONLY "not there" says the app has no client plugin (the host keeps that answer until
            // it asks again: host.ts `fresh`). Any other answer fails the load too (the node is busy,
            // or cannot say, or the answerer refuses in words of its own): what could not be asked is
            // not "there is none".
            if (res.status === 404) return undefined;
            throw notGiven(app, "client plugin", res);
        },
        pluginAgain: async (app, tag, atLeast) => {
            // CONDITIONALLY: "not if it is still the file of this content id". A request that states
            // its own condition goes to the node whatever the browser's cache holds, and the node's
            // "not modified" comes back as it is. The block is a request to wait, as for a query.
            const under = authorized();
            const res = await fetch(env.sibling(app, PLUGIN_PATH), {
                headers: { ...under, ...(tag === undefined ? {} : { "If-None-Match": tag }), ...floor(atLeast) },
            });
            // (The node stamps no 304: it stands for an answer that may be of long before.)
            const block = blockNumber(Number(res.headers.get("Psibase-Block") ?? 0));
            if (res.status === 304) return { file: "same", block };
            // (The node puts its sign on no 304. An answer that carries it says nothing about the file: `signInNotTaken`.)
            if (notTaken(res, under)) throw signInNotTaken();
            if (res.ok) {
                // A node that answers a conditional request with the whole file: the content id says whether it is the same.
                if (tag === undefined || res.headers.get("ETag") !== tag) return { file: res, block };
                void res.body?.cancel().catch(() => undefined);
                return { file: "same", block };
            }
            if (res.status === 404) return { file: "none", block };
            throw notGiven(app, "client plugin", res);
        },
        loadView: async (app) => {
            // The app's terminal view, for the network's terminal page: the app's own site's file, asked
            // for as the user and read as its client plugin is above: the sign-in's refusal first
            // (`signInNotTaken`), and "not there" is the only "it has none".
            const under = authorized();
            const res = await fetch(env.sibling(app, "/cli/cli.wasm"), { headers: under });
            if (notTaken(res, under)) throw signInNotTaken();
            if (res.ok) return new Uint8Array(await res.arrayBuffer());
            if (res.status === 404) return undefined;
            throw notGiven(app, "terminal view", res);
        },
        // WHOSE PART OF THE ACCOUNT NAMES an answer is read with (pql.ts, `namesOf`): `read` is a plugin's
        // read of its own service, and uses that app's; `query` and `stamped` are the host's own questions
        // (host.ts makes no plugin's read with them), and use the host's own, which no app shares.
        query: async (app, contentType, body, atLeast) => (await post(app, contentType, body, true, atLeast, OWN_NAMES)).body,
        read: (app, contentType, body, atLeast) => post(app, contentType, body, true, atLeast),
        // The host's own question (the network's name): a refusal of it fails that question and
        // does not put the user's sign-in in doubt (a guest without a token is refused it).
        stamped: (app, contentType, body, atLeast) => post(app, contentType, body, false, atLeast, OWN_NAMES),
        // The node stamps every answer with its head (`Psibase-Block`): the chain id at the supervisor's
        // own origin is the smallest there is, needs nobody's token and, from here, no preflight.
        // (It carries no floor: it is asked to learn where the node IS.)
        headStamp: async (chain) => {
            const res = await fetch(env.sibling("supervisor", "/common/chainid"), { cache: "no-store" });
            const block = Number(res.headers.get("Psibase-Block") ?? 0);
            if (res.ok && chain) chain(await res.text().catch(() => ""));
            return res.ok && Number.isSafeInteger(block) && block > 0 ? block : 0;
        },
        // WHICH CODE CHECKS A KEY, for a plugin's `key_checkers` (host.ts): the body of `GET /common/checkers` as
        // transact's host gives it, through the ONE request path there is for it (common-lib checkers.ts: for
        // bytes, never out of a cache), UNREAD. AS NOBODY: no token goes with it, whoever is signed in (every
        // host answers the list to anybody), so an answer that refuses it says nothing about the user's sign-in.
        // NOTHING IS KEPT: each asking is a request. Whatever is not the list, as bytes, fails in words.
        keyCheckers: () =>
            fetchCheckersBytes(env.sibling("transact", "/")).catch((e: unknown) => {
                throw new Error(checkersNotRead(e));
            }),
        submit: env.submit,
        socket: {
            codec: socketCodec,
            accountNumber,
            connect: () => new WebSocket(env.sibling("x-events", "/subscribe").replace(/^http/, "ws")) as any,
        },
        tables,
        subscribed: typeof indexedDB !== "undefined" ? idbSubscribed(indexedDB, chain) : memorySubscribed(),
        // (No IndexedDB: no host is on the list in this context, and none is contacted.)
        outsideStore: typeof indexedDB !== "undefined" ? idbOutside(indexedDB) : memoryOutside(),
        // (No IndexedDB: no switch is on in this context, and nothing is sent in the background.)
        backgroundStore: typeof indexedDB !== "undefined" ? idbBackground(indexedDB) : memoryBackground(),
        outside: env.outside,
        appKeys: env.appKeys,
        ...(env.makeRoom ? { makeRoom: env.makeRoom } : {}),
        now: () => Date.now(),
        setTimeout: (run, ms) => setTimeout(run, ms),
        clearTimeout: (handle) => clearTimeout(handle as ReturnType<typeof setTimeout>),
        log: env.log,
    };
};
