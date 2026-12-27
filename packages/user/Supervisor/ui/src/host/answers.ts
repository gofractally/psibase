// WHAT A PLUGIN IS HANDED OF ITS OWN ACTIONS' ANSWERS (`Applied.answers`, rust/psibase_client_plugin/src/host.rs;
// ../../../SHARED-TRANSACTION.md). Two steps, each ALL OR NONE: every entry, or no list at all. Never a part of
// one, never a shifted one.
//
//   1. `answersOfPushReply`, where the push's reply is read (supervisor.ts `pushAnswered`): what EVERY action of
//      the pushed transaction answered, in the transaction's order.
//   2. `ownAnswers`, where the plugin is answered (host.ts `submit`): of those, the entries of the actions the
//      SUBMITTING plugin itself added, by the broker's record of their places (`Submit.own`) and by nothing else.
//      The whole list never reaches a plugin: "apps never see the whole transaction".
//
// WHOSE EXECUTION (packages/system/Transact/PUSH-LEVELS.md; RTransact.cpp `onTrx`, `sendApplied`): a reply at the
// level `block` or `final` whose outcome is `ok` carries the trace of the transaction AS IT WAS APPLIED IN ITS
// BLOCK ("what block production saw, never the trial's"). The trial's trace goes out only at the level
// `speculative`, and an action may answer otherwise once other transactions came before it: nothing is read from
// such a reply.
//
// WHERE THE ANSWERS ARE. The trace's top-level action traces are not the transaction's actions. There is ONE root,
// the node's own call of the transaction service (its action has NO sender and the service `transact`; the method
// is not matched), and the transaction's actions run inside it, among the service's own calls. The root's OWN
// return value is the packed list (pssz, a list of byte strings) of what each action of the transaction returned,
// in order, empty where an action returned nothing (Transact.cpp `processTransaction`; service-rs `lib.rs`). Inner
// traces are never walked for an answer.
//   - NO ACTION RETURNED ANYTHING: the service then sets no return value at all. That is knowledge, not absence:
//     every entry is empty.
//   - A TRACE THAT IS NOT ALL THERE has no such root: one too large or nested too deep is replaced by a note in
//     the push service's own name (RTransact.cpp `reducedTrace`), and one that could not be packed by a note in
//     nobody's name (rust/psibase/src/trace.rs `cut`). No root, or more than one: nothing is said.
import * as psio from "../../../../../../external/psio/js/src/index";

/** The service whose call is the root of a transaction's trace. */
const ROOT_SERVICE = "transact";
/** What the root returns: one byte string for each action of the transaction. */
const Answers = psio.list(psio.bytes);

/**
 * What each action of a pushed transaction answered, in the transaction's order, as the node's reply to the push
 * says it; undefined: the reply does not say (see above). `body`: the reply's JSON text, or its bytes. `pushed`:
 * how many actions the transaction that was pushed has; a list of any other length is not this transaction's.
 */
export const answersOfPushReply = (body: unknown, pushed: number): Uint8Array[] | undefined => {
    try {
        const text = typeof body === "string" ? body : body instanceof Uint8Array ? new TextDecoder().decode(body) : "";
        const reply = JSON.parse(text) as {
            level?: unknown;
            outcome?: unknown;
            trace?: { actionTraces?: { action?: { sender?: unknown; service?: unknown }; rawRetval?: unknown }[] } | null;
        };
        if (reply.outcome !== "ok" || (reply.level !== "block" && reply.level !== "final")) return undefined;
        const traces = reply.trace?.actionTraces;
        if (!Array.isArray(traces)) return undefined;
        const roots = traces.filter((trace) => trace?.action?.sender === "" && trace?.action?.service === ROOT_SERVICE);
        if (roots.length !== 1) return undefined;
        const returned = roots[0].rawRetval;
        if (typeof returned !== "string") return undefined;
        // No action returned anything: an empty entry for each.
        if (returned === "") return Array.from({ length: pushed }, () => new Uint8Array(0));
        const list = Answers.view(psio.fromHex(returned));
        if (list.length !== pushed) return undefined;
        // Visit every offset now. The transaction owns the packed buffer until
        // ownAnswers selects the entries the caller is allowed to see.
        return Array.from(list);
    } catch {
        return undefined;
    }
};

/**
 * The entries of the actions the SUBMITTING plugin itself added, in the order it added them; undefined: none are
 * handed on.
 *
 * `answers`: what every action of the pushed transaction answered (`answersOfPushReply`), as whoever signed and
 * pushed it handed that on. `own`: THE BROKER'S RECORD (`Submit.own`) of which actions the submitting plugin added:
 * their places in the list of actions the broker handed over (what the broker itself put first for fuel is
 * counted), in the order the plugin added them; a broker that does not say hands none. Who added what is the
 * broker's to know and is read from nothing else: not from an action's service, not from where the fuel ends.
 * `handed`: how many actions the broker handed over; a place outside them names no action of the broker's list.
 * `pushed`: how many the transaction had when it was pushed: the broker's, then what the host added AFTER them
 * (host.ts, the publication suffix), which is why a place in the broker's list is the same place in the pushed
 * transaction.
 */
export const ownAnswers = (answers: unknown, own: unknown, handed: number, pushed: number): Uint8Array[] | undefined => {
    if (!Array.isArray(own) || !Array.isArray(answers)) return undefined;
    if (answers.length !== pushed || !Number.isSafeInteger(handed) || handed < 0 || handed > pushed) return undefined;
    for (const entry of answers) if (!(entry instanceof Uint8Array)) return undefined;
    const named = new Set<number>();
    for (const place of own) {
        if (!Number.isSafeInteger(place) || place < 0 || place >= handed || named.has(place)) return undefined;
        named.add(place);
    }
    // A slice backed by the entire list would expose other actions via .buffer.
    return (own as number[]).map((place) => new Uint8Array(answers[place] as Uint8Array));
};
