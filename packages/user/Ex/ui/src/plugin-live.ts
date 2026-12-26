// THE EXCHANGE PLUGIN'S LIVE QUERIES AND INTENTS, for this page (as packages/system/Accounts/ui/src/plugin-live.ts).
//
// Each query was prepared when the page was built (queries/*.graphql, pql-prepared.vite.ts): at run time it is
// constant bytes and its variables handed to `clientPlugin().live`, and each answer's bytes are read with the
// reader made for that query (psio's `loadPrepared`). Nothing here is compiled, nothing is read once, and nothing
// is asked for on a timer: a watch is answered now and again whenever the plugin says what it selects changed.
//
// A watch follows the session: it is opened when the plugin is up, and opened anew when the account changes or
// the plugin is started again (what was said is void then). The public picture is answered with nobody signed
// in; a person's part then says `not-signed-in`, and the watch hands on what the hook says is shown for nobody.
//
// The method names and the records are the plugin's (ex_client_api, and its `live` schema: camelCase names,
// 64-bit numbers as numbers where they fit one and as decimal text where not). `shape` turns an answer into the
// page's contract (hooks.ts: the schema's own snake_case names, amounts as bigint, a printed price as the exact
// fraction it is).
import { type ClientPlugin, type ClientPluginState, clientPlugin } from "@psibase/common-lib";

import { type PqlArtifact, loadPrepared } from "../../../../../external/psio/js/src/pql-prepared";
import type { Receipt, Stamp } from "./hooks";
import { pxRatio, shape } from "./lib/shape";

/** A 64-bit amount as the plugin's methods take it: decimal text. */
type U64 = string;
type RatioArg = { quote: U64; base: U64 };
type OrderArg = { market: number; mode: string; side: string; amount: U64; limit: RatioArg; kind: string; expires: number | null; auto: boolean };
type StopArg = { market: number; side: string; trigger: RatioArg; amount: U64; worst_price: RatioArg; at_least: U64; auto: boolean };

/** WHAT THE PERSON DOES, and nothing else: the plugin has no call that reads. */
export type Methods = {
    request_read: { args: Record<string, never>; result: Receipt };
    deposit: { args: { token: number; amount: U64; target: string; market: number | null; standing: boolean }; result: Receipt };
    withdraw: { args: { token: number; amount: U64 }; result: Receipt };
    create_market: { args: { base: number; quote: number; base_amount: U64; quote_amount: U64; fee_ppm: number; base_name?: string; quote_name?: string }; result: Receipt };
    place_limit: { args: { order: OrderArg }; result: Receipt };
    take: { args: { market: number; side: string; amount: U64; worst_price: RatioArg; at_least: U64; mode: string }; result: Receipt };
    cancel: { args: { order: U64 }; result: Receipt };
    cancel_all: { args: { market: number }; result: Receipt };
    claim: { args: { order: U64 }; result: Receipt };
    set_expiry: { args: { order: U64; expires: number | null; auto: boolean }; result: Receipt };
    place_stop: { args: { stop: StopArg }; result: Receipt };
    cancel_stop: { args: { id: string }; result: Receipt };
    send_stop: { args: { id: string }; result: Receipt };
    dismiss_stop: { args: { id: string }; result: Receipt };
    tick: { args: Record<string, never>; result: boolean };
    allow_auto: { args: Record<string, never>; result: boolean };
    enter_pool: { args: { market: number; base: U64; quote: U64; at_least: U64 }; result: Receipt };
    exit_pool: { args: { market: number; shares: U64; at_least_base: U64; at_least_quote: U64 }; result: Receipt };
    forget_history: { args: Record<string, never>; result: boolean };
    refresh: { args: Record<string, never>; result: boolean };
    to_margin: { args: { market: number; token: number; amount: U64 }; result: Receipt };
    to_spot: { args: { market: number; token: number; amount: U64 }; result: Receipt };
    withdraw_margin: { args: { market: number; token: number; amount: U64 }; result: Receipt };
};

/** The plugin, as much of it as this module uses (the tests hand in their own). */
export type Plugin = Pick<ClientPlugin<Methods, Record<string, never>>, "live" | "call" | "state" | "onState" | "onSession">;

// (Made when first asked for.)
let made: Plugin | undefined;
export const plugin = (): Plugin => (made ??= clientPlugin<Methods, Record<string, never>>());
/** For the tests: the plugin the module talks to. */
export const setPlugin = (other: Plugin | undefined) => void (made = other);

// ------------------------------------------------------------------ an answer in the page's shapes

// (The reading itself has no part of the plugin in it: lib/shape.ts.)
export { pxRatio, shape };

// ------------------------------------------------------------------ a watch

/**
 * Keeps one prepared query open. `pick` takes what the hook answers out of the answer's data; undefined: the
 * answer does not have it (a field failed: nobody is signed in, the market is not there), and `nobody` is handed
 * on if the hook has one. `followed` is the answer's own word, the library's: the node sends the plugin its
 * events (false: "not live"). `failed`: the hook has something of its own to hand on where the answer does not
 * have it, WHATEVER failed (a field, the whole request, an answer that cannot be read), with the words of whoever
 * failed it; nothing here reads those words. Returns the stop.
 * EVERY ANSWER IS HANDED ON WITH ITS STAMP: the block the plugin stamped it with, and `followed` as `live`.
 */
export const watch = <Variables extends object, Data, T>(
    artifact: PqlArtifact,
    variables: Variables,
    pick: (data: Data, followed: boolean) => T | undefined,
    onValue: (value: T, stamp: Stamp) => void,
    nobody?: T,
    failed?: (why: string) => T,
): (() => void) => {
    const prepared = loadPrepared<Variables, Data>(artifact);
    let stop: (() => void) | undefined;
    let up = false;
    const open = () => {
        stop?.();
        stop = plugin().live(
            prepared.request(variables),
            (item) => {
                let picked: T | undefined, why = ""; // prettier-ignore
                try {
                    const answer = prepared.read(item.answer);
                    picked = answer.data ? pick(answer.data, item.followed) : undefined;
                    if (picked === undefined) why = (answer.errors ?? []).map((e) => e.message).join("; ");
                } catch (e) {
                    picked = undefined;
                    why = text(e);
                }
                const stamp: Stamp = { block: item.block, live: item.followed };
                if (picked !== undefined) onValue(picked, stamp);
                else if (failed) onValue(failed(why), stamp);
                else if (nobody !== undefined) onValue(nobody, stamp);
            },
            // (It is over: nothing arrives by itself any more. What was shown stays; the stamp says "not live".)
            () => undefined,
        );
    };
    const follow = (state: ClientPluginState) => {
        const now = state.status !== "starting";
        if (now === up) return;
        up = now;
        stop?.();
        stop = undefined;
        if (up) open();
    };
    const stops = [
        plugin().onState(follow),
        // The plugin was started again, or the account changed: what was said is void, and it is asked anew.
        plugin().onSession((state) => {
            up = false;
            follow(state);
        }),
    ];
    return () => {
        for (const end of stops) end();
        stop?.();
    };
};

// ------------------------------------------------------------------ an intent

const text = (e: unknown) => (e instanceof Error ? e.message : typeof e === "object" && e !== null && "message" in e ? String((e as { message: unknown }).message) : String(e));

/**
 * An intent: the plugin's receipt; where no answer could be had, a refusal with the reason. Never rejects.
 * (Where the wallet needs the person first, Home shows the wallet's page over this one and the plugin's call waits
 * there: Supervisor/DOCK-APPS.md 5. This page is never the top of its tab: main.tsx.)
 */
export const intent = <K extends keyof Methods & string>(method: K, args: Methods[K]["args"]): Promise<Receipt> =>
    (plugin().call as (method: K, args: Methods[K]["args"]) => Promise<Receipt>)(method, args).then(
        // (`more`: only where the plugin said it, which is after an applied `cancel_all`. `kind`: only of a refusal the plugin
        // knows by kind. `block`: only where the plugin named the block the action was applied in. `collected`: only of a
        // collection only. `outcome`: only where the plugin said what the action's own answer says became of it.)
        (r) => ({ state: r.state, id: r.id ?? null, refused: r.refused ?? null, ...(typeof r.more === "boolean" ? { more: r.more } : {}), ...(typeof r.kind === "string" && r.kind ? { kind: r.kind } : {}), ...(typeof r.block === "number" ? { block: r.block } : {}), ...(typeof r.collected === "number" ? { collected: r.collected } : {}), ...(r.outcome === "DONE" || r.outcome === "UNREAD" ? { outcome: r.outcome } : {}) }),
        // HOW THE WALLET'S QUESTION ENDED, where it ended with no answer, is not read here yet: the common library says
        // it from PR 2891 on (`undecidedHow(e)`), which this tree does not have. AT THE MERGE-UP the next line gets
        // `undecided: undecidedHow(e) ?? undefined` and this file the import; nothing else changes. Until then such an
        // ending says one plain line (`lib/failure.ts`).
        (e) => ({ state: "REFUSED" as const, id: null, refused: text(e) }),
    );

/** A call that answers yes or no; false where no answer could be had. */
export const flag = (method: "tick" | "forget_history" | "refresh" | "allow_auto"): Promise<boolean> =>
    (plugin().call as (method: string, args: Record<string, never>) => Promise<boolean>)(method, {}).then(
        (r) => r === true,
        () => false,
    );
