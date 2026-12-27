// AN APP'S PAGE NEEDS ANOTHER APP'S DECISION (the supervisor's `dock-present`; main.ts, "ASKING"): WHAT THE DOCK DOES
// WITH THE REQUEST. One function, with everything it does handed in, so that it is tested without a page
// (ask-waits.test.ts). The rules it goes by are arrive.ts's.
//
// A REQUEST IS RULED ON AT ONCE, as it always was (`askRuling`): the asker is blocked; the owning app's page goes
// up; one is up already; or it is refused, with the dock's bar where the one reason is that the owning app is not
// one of the account's.
//
// OR IT WAITS (gofractally/psibase#3417). Whether one of the network's own pages may be framed rests on two answers:
// the store's, whether it lists the app, and the chain's, where its account stands. The dock used to have them only
// once the person had opened a page of that account, so a question from the accounts service was refused, with
// "is not one of your apps", unless its page had been opened first. Where not having asked is the ONE reason
// (`approvalAsksFirst`), the dock now asks: the store first, then the chain, the same two questions in the same order
// as for a page, each kept as for a page. Meanwhile the request is neither shown nor answered; the supervisor holds
// the call as it does while a page is up, and cannot tell the two apart. With the answers the request is ruled on
// AGAIN, by things as they are then.
//
//   ONE AT A TIME. While a request waits, the same request said again is the waiting one's; any other is ruled on as
//   if a window were up, and nothing is asked for it. So one question is on its way at most, and each app is asked
//   about once for an account and a load of the dock (what is kept is main.ts's: `storeAskedOf`, `standings`).
//   THE PERSON HAS GONE ELSEWHERE when the answer comes (`askerStillThere`): `undecided`, and nothing said.
//   THE DOCK COULD NOT ASK: nothing is concluded and nothing kept; refused with the bar that says only that.
//   THE PLUGIN SAYS IT IS DECIDED while the request waits (`dismissed`): nobody waits; nothing shown, nothing said.
//   ANOTHER ACCOUNT, OR NOBODY (`clear`): nobody waits, and an answer that comes late is kept for nobody.
import { type AskState, type AskerAt, approvalAsksFirst, askRuling, askerStillThere, refusedForNotInstalled, waitedRuling } from "./arrive";

/** A request as the supervisor says it (carry.ts `Asked`): whose plugin needs the decision and its own id for it; the page whose call waits, by its app and its channel. */
export type AskRequest = { app: string; askerApp: string; request: string; channel: string };

/** What `askWaits` is handed. `S`: the store's answer about one app; `C`: the chain's about one account. */
export type AskDoings<R extends AskRequest, S, C> = {
    /** What the rules read, as it is NOW (arrive.ts `AskState`). */
    state(): AskState;
    /** Where the person is NOW, for the page that asked (arrive.ts `askerStillThere`). */
    where(asked: R): AskerAt;
    /** THE STORE IS ASKED whether it lists `app`. `{ answer }`, which may be "it does not"; undefined: it could not be asked. One asking, whoever else wants it (arrive.ts `sharedAsking`). */
    askStore(app: string): Promise<{ answer: S } | undefined>;
    /** The store's answer is kept, as a page's asking keeps it. */
    keepStore(app: string, answer: S): void;
    /** THE CHAIN IS ASKED where the account of `app` stands. Undefined: it could not be asked. */
    askChain(app: string): Promise<{ answer: C } | undefined>;
    keepChain(app: string, answer: C): void;
    /** The owning app's approval page goes up. */
    show(asked: R): void;
    /** The dock's bar says why the owning app was not asked: it is not one of the account's, or ("unchecked") the dock could not check. */
    refused(asked: R, why: "not-installed" | "unchecked"): void;
    /** The dock's bar offers to block the app that asked again at once. */
    offer(askerApp: string): void;
    /** When the app's page last had an approval put up or refused (arrive.ts `askRuling`, `waitedRuling`). */
    noted(askerApp: string, at: number): void;
    /** The supervisor is told that nothing was decided: the call that waited is answered with the owning app's own refusal. */
    undecided(asked: R): void;
    draw(): void;
};

export const askWaits = <R extends AskRequest, S, C>(d: AskDoings<R, S, C>) => {
    /** The one request that waits for the store's or the chain's answer. */
    let waiting: R | undefined;
    /**
     * THE REQUEST IS RULED ON, by things as they are now. `waited`: it waited for an answer first (`waitedRuling`: it
     * counts for the offer now that it ends); `unchecked`: and the dock could not ask.
     */
    const rule = (asked: R, waited?: { unchecked: boolean }): void => {
        const state = d.state();
        // (ONE AT A TIME: a request that waits is in the way of any other, as a window that is up is.)
        const now = { ...state, asking: state.asking || !!waiting, last: state.last(asked.askerApp) };
        const ruling = waited ? waitedRuling(asked, now) : askRuling(asked, now);
        if (ruling.does === "blocked") return d.undecided(asked);
        if (ruling.does !== "no" || waited) d.noted(asked.askerApp, now.at);
        // IT ASKED AGAIN AT ONCE: the dock's own small bar offers to block it. The request itself is treated as any
        // other is.
        if (ruling.offer) d.offer(asked.askerApp);
        if (ruling.does === "show") return d.show(asked);
        // THE PERSON IS TOLD where the one reason is that the app is not installed, or that the dock could not check:
        // the asking app's call fails with the owning app's refusal, and without a word they would not know why.
        const told = refusedForNotInstalled(asked, now);
        if (told) d.refused(asked, waited?.unchecked ? "unchecked" : "not-installed");
        if (told || ruling.offer) d.draw();
        d.undecided(asked);
    };
    /**
     * ONE QUESTION, and its answer kept. "over": the request does not wait any more (the plugin said it is decided, or
     * the dock started anew), or the account is another: the answer is kept for nobody and nothing is said.
     * "unanswered": it could not be asked, and nothing is kept.
     */
    const put = async <A>(mine: R, was: AskerAt, ask: () => Promise<{ answer: A } | undefined>, keep: (answer: A) => void): Promise<"kept" | "unanswered" | "over"> => {
        let said: { answer: A } | undefined;
        try {
            said = await ask();
        } catch {
            said = undefined;
        }
        if (waiting !== mine) return "over";
        if (d.where(mine).who !== was.who) {
            waiting = undefined;
            return "over";
        }
        if (!said) return "unanswered";
        // (Kept also where the person has gone elsewhere since: it is the network's word about the account, not the request's.)
        keep(said.answer);
        return "kept";
    };
    const waitFor = async (mine: R, first: "store" | "chain"): Promise<void> => {
        const was = d.where(mine);
        // THE STORE, THEN THE CHAIN: at most the two questions, whatever is kept of the answers. `ask`: the question
        // that is still open.
        let ask: "store" | "chain" | undefined = first;
        for (let asked = 0; ask && asked < 2; asked++) {
            const got =
                ask === "store"
                    ? await put(mine, was, () => d.askStore(mine.app), (answer) => d.keepStore(mine.app, answer))
                    : await put(mine, was, () => d.askChain(mine.app), (answer) => d.keepChain(mine.app, answer));
            if (got === "over") return;
            if (got === "unanswered" || !askerStillThere(mine, was, d.where(mine))) break;
            ask = approvalAsksFirst(mine, { ...d.state(), waiting: false });
        }
        waiting = undefined;
        // THE PERSON HAS GONE ELSEWHERE: the call is answered, and nothing is said or kept of the request.
        if (!askerStillThere(mine, was, d.where(mine))) return d.undecided(mine);
        // (A question still open: the dock could not ask. Nothing is concluded.)
        rule(mine, { unchecked: !!ask });
    };
    return {
        /** The supervisor says a request (`dock-present`). */
        take: (asked: R): void => {
            // THE SAME REQUEST, SAID AGAIN while it waits, is the waiting one's, as it is a page's that is up (main.ts
            // `ask`): an app that asks for many things at once has each of its calls held for the ONE decision.
            if (waiting && waiting.app === asked.app && waiting.request === asked.request && waiting.channel === asked.channel) return;
            const first = approvalAsksFirst(asked, { ...d.state(), waiting: !!waiting });
            if (!first) return rule(asked);
            waiting = asked;
            void waitFor(asked, first);
        },
        /** The owning app's plugin says the request is decided (`dock-dismiss`): where it is the one that waits, nobody waits. */
        dismissed: (app: string, request: string): void => {
            if (waiting && waiting.app === app && waiting.request === request) waiting = undefined;
        },
        /** Another account, or nobody. */
        clear: (): void => {
            waiting = undefined;
        },
    };
};
