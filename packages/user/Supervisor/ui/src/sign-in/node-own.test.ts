// THE NODE'S OWN SERVICES ARE NOT APPS AN ACCOUNT IS SIGNED IN TO (node-own.ts; gofractally/psibase#3386). A sign-in
// page that took `app=x-events` for an app posted the account's session to that host on one press. Held here, each
// road by itself: the name the address gives, the host that answered for it after the node's redirects, and what
// this tab kept of a round into an app (the record the page finishes a round from, and the post it makes at once).
//
// Every assertion names the fault that turns it red (FAULT).
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { nodeOwnAnswers, readDestination, resolveAppOrigin } from "./destination";
import { returnsTo } from "./enter";
import { NOT_AN_APP_PRESS, atNodeOwn, nodeOwn, notAnAppWords, refusedName } from "./node-own";

const ROOT = "net.test:8443";
const at = (app: string) => `https://${app}.${ROOT}`;
const setURL = (url: string) => (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(url);

describe("which names are the node's own services", () => {
    it("a name that BEGINS `x-`", () => {
        // FAULT (`nodeOwn` answers no for every name): red here.
        for (const name of ["x-events", "x-admin", "x-signup", "x-a"]) expect(nodeOwn(name), name).toBe(true);
    });

    it("NOT a name that only has `x-` in it, nor one that begins with `x` and no hyphen: those are apps' names", () => {
        // FAULT (`name.includes("x-")` for the rule): red here at `ax-b`. FAULT (`name.startsWith("x")`): red here at `xevents`.
        for (const name of ["ax-b", "box-office", "xevents", "x", "x1-a", "tokens", "www"]) expect(nodeOwn(name), name).toBe(false);
    });

    it("an address is at a node's own service by ITS HOST'S FIRST LABEL, and by nothing else in it; what is no address is at no host", () => {
        // FAULT (`atNodeOwn` answers no for every address): red here.
        expect(atNodeOwn(`${at("x-events")}/common/enter#grant=a.b`)).toBe(true);
        // FAULT (the whole address's text searched for `x-`, not the host's first label): red here at the path, the second label and the query.
        for (const address of [`${at("tokens")}/x-events`, `https://tokens.x-events.${ROOT}/`, `${at("tokens")}/common/enter?to=x-events`, `${at("ax-b")}/`, `${at("xevents")}/`])
            expect(atNodeOwn(address), address).toBe(false);
        // FAULT (the `try` taken out of `atNodeOwn`): this line throws.
        for (const none of ["", "not an address", undefined, null, 7, {}]) expect(atNodeOwn(none), String(none)).toBe(false);
    });
});

describe("THE NAME THE ADDRESS GIVES (destination.ts `readDestination`)", () => {
    it("`app=x-events` is taken for NO APP: nothing of the link goes on, the name is kept apart for the page to say, and THIS destination alone is one the page does not act for (not explicit)", () => {
        // FAULT (the node's-own branch taken out of `readDestination`): red here: the app is `x-events`, at the path the link wrote, and explicit.
        // FAULT (a refused name made explicit, as an address with no name is): red here.
        // FAULT (the app beside a refused name another than the dock): red here.
        for (const [query, name] of [
            ["app=x-events&path=/subscribe", "x-events"],
            ["app=x-admin", "x-admin"],
        ])
            expect(readDestination(new URLSearchParams(query)), query).toStrictEqual({ app: "home", path: "/", explicit: false, refused: name });
    });

    it("a name that is an app's is taken as before, whatever `x` is in it, and nothing is refused", () => {
        // FAULT (`name.includes("x-")` for the rule): red here at `ax-b`. FAULT (`name.startsWith("x")`): red here at `xevents`.
        for (const app of ["ax-b", "xevents", "tokens"]) expect(readDestination(new URLSearchParams({ app, path: "/p" })), app).toStrictEqual({ app, path: "/p", explicit: true });
    });

    it("NO NAME IN THE ADDRESS IS THE DOCK'S ADDRESS: no name, a text that is no name, and this host's own name are each `app=home&path=/`, AND NO NAME IS SAID TO BE REFUSED", () => {
        for (const query of ["", "app=Not%20A%20Name", "app=supervisor&path=/x"]) {
            // FAULT (the default not explicit; the default at another path; the default another app than the dock; every name that is not taken kept as `refused`): red here at each of the three.
            expect(readDestination(new URLSearchParams(query)), query).toStrictEqual({ app: "home", path: "/", explicit: true });
            // FAULT (a NAMED app's destination no longer explicit: the dock named and the dock by default differ): red here.
            expect(readDestination(new URLSearchParams(query)), query).toStrictEqual(readDestination(new URLSearchParams("app=home&path=/")));
        }
    });
});

describe("THE HOST THAT ANSWERED FOR THE NAME, after the node's redirects (destination.ts)", () => {
    /** Where the node's answer for each asked host comes from, after its redirects. */
    let lands: Record<string, string>;
    beforeEach(() => {
        setURL(`${at("supervisor")}/sign-in.html`);
        lands = {};
        vi.stubGlobal("fetch", async (url: string) => ({ url: lands[new URL(url).origin] ?? url }));
    });
    afterEach(() => vi.unstubAllGlobals());

    it("THE LINK'S NAME IS AN APP'S AND ITS HOST ANSWERS FROM A NODE'S OWN SERVICE: that service is named, and its origin is the answer for nothing (no post, no cookie door, no address this page writes goes there)", async () => {
        lands[at("evil1app")] = `${at("x-events")}/common/rootdomain`;
        // FAULT (`nodeOwnAnswers` answers nothing): red here.
        expect(await nodeOwnAnswers("evil1app")).toBe("x-events");
        // FAULT (`resolveAppOrigin` follows a redirect to a node's own host as it does one to an app's): red here: the origin is x-events'.
        expect(await resolveAppOrigin("evil1app")).toBe(at("evil1app"));
    });

    it("a host that answers from itself, or from another APP'S host, names no service of the node's, and a redirect to an app's host is followed as before: `ax-b` and `xevents` are apps", async () => {
        // FAULT (`nodeOwnAnswers` names whatever host answered): red here.
        expect(await nodeOwnAnswers("tokens")).toBeUndefined();
        for (const app of ["ax-b", "xevents"]) {
            lands[at("oldname")] = `${at(app)}/common/rootdomain`;
            // FAULT (`name.includes("x-")` for the rule): red here at `ax-b`. FAULT (`name.startsWith("x")`): red here at `xevents`.
            expect(await nodeOwnAnswers("oldname"), app).toBeUndefined();
            // FAULT (no redirect followed any more: the name as given, whoever answered): red here.
            expect(await resolveAppOrigin("oldname"), app).toBe(at(app));
        }
    });

    it("a host of ANOTHER network that answered is nobody's here, whatever its name; and a host that could not be asked names nothing: the page goes on as it does today", async () => {
        lands[at("oldname")] = "https://x-events.other.test:8443/common/rootdomain";
        // FAULT (the answering host's network not compared with this one's): red here.
        expect(await nodeOwnAnswers("oldname")).toBeUndefined();
        vi.stubGlobal("fetch", async () => {
            throw new Error("no network");
        });
        // FAULT (the `try` taken out of where the host is asked): this line rejects.
        expect(await nodeOwnAnswers("tokens")).toBeUndefined();
    });
});

describe("THE NAME THE PAGE REFUSES, AND WHICH ONE IT SAYS (`refusedName`)", () => {
    /** The node, played: which of its own services answers for a name, and what it was asked. */
    const node = (answers: Record<string, string>) => {
        const asked: string[] = [];
        return { asked, ask: async (app: string) => (asked.push(app), answers[app]) };
    };

    it("THE LINK'S NAME IS A NODE'S OWN SERVICE, whoever answers for it: THE LINK'S name is refused, and the node is asked nothing", async () => {
        const n = node({ "x-events": "x-other", home: "x-other" });
        // FAULT (`refused` not looked at): red here: nothing is refused, the destination being one the page does not act for.
        expect(await refusedName(readDestination(new URLSearchParams("app=x-events&path=/")), n.ask)).toBe("x-events");
        // FAULT (the node asked first, and its answer said): red here, and above (`x-other`).
        expect(n.asked).toEqual([]);
    });

    it("THE LINK'S NAME IS AN APP'S AND A NODE'S OWN SERVICE ANSWERS FOR IT: THE ANSWERING host's name is refused", async () => {
        const n = node({ evil1app: "x-events" });
        // FAULT (the node not asked who answers for a name taken from the address): red here.
        expect(await refusedName(readDestination(new URLSearchParams("app=evil1app&path=/")), n.ask)).toBe("x-events");
    });

    it("an app's name that an app's host answers for: nothing is refused", async () => {
        const n = node({});
        // FAULT (the name the address gave refused where the node names none): red here.
        expect(await refusedName(readDestination(new URLSearchParams("app=tokens&path=/")), n.ask)).toBeUndefined();
    });

    it("NO NAME IN THE ADDRESS: THE NODE IS ASKED WHO ANSWERS FOR THE DOCK, once; a node's own service that answers for it is refused, and where an app's host answers nothing is", async () => {
        const own = node({ home: "x-events" });
        // FAULT (the node not asked about a destination the address did not name): red here: nothing is refused.
        expect(await refusedName(readDestination(new URLSearchParams("")), own.ask)).toBe("x-events");
        // FAULT (the node asked twice at one start of the page): red here.
        expect(own.asked).toEqual(["home"]);
        // FAULT (the destination's own name refused where the node names none): red here.
        expect(await refusedName(readDestination(new URLSearchParams("")), node({}).ask)).toBeUndefined();
    });

    it("what the page says, and its one press", () => {
        // FAULT (a word of the sentence changed; the host said without the network): red here.
        expect(notAnAppWords("x-events", "net.test")).toBe("x-events.net.test is not an app your accounts can sign in to.");
        // FAULT (the press named "Try again"): red here.
        expect(NOT_AN_APP_PRESS).toBe("Your accounts");
    });
});

describe("WHAT THIS TAB KEPT OF A ROUND INTO AN APP", () => {
    const BACK = `${at("supervisor")}/sign-in.html?app=tokens&path=%2F`;
    const AT = 1_700_000_000_000;
    /** The record as main.ts keeps it before the visitor leaves for the vault's own page (last-step.ts `HandOver`). */
    const kept = (over: Record<string, unknown> = {}) => ({ token: "t0", exp: 2_000_000_000, visitorOnly: false, app: "tokens", path: "/", at: AT, action: `${at("tokens")}/common/accept-session`, back: BACK, ...over });

    it("a record of a round into an app, back at the address it was kept for, is the round's, as before: `ax-b` and `xevents` among them", () => {
        // FAULT (`returnsTo` refuses every record): red here.
        expect(returnsTo(kept(), BACK, AT + 5000)).toBe(true);
        // FAULT (`name.includes("x-")` for the rule): red here at `ax-b`. FAULT (`name.startsWith("x")`): red here at `xevents`.
        for (const app of ["ax-b", "xevents"]) expect(returnsTo(kept({ app, action: `${at(app)}/common/enter` }), BACK, AT + 5000), app).toBe(true);
    });

    it("A RECORD THAT NAMES A NODE'S OWN SERVICE FOR THE APP, or whose last step posts to one's host, IS NO ROUND THE PAGE FINISHES: no log-in is made for it, none taken back, and no session posted", () => {
        // FAULT (`returnsTo` does not ask `forNodeOwn`; or `forNodeOwn` looks only at where the last step posts): red here.
        expect(returnsTo(kept({ app: "x-events" }), BACK, AT + 5000)).toBe(false);
        // FAULT (`forNodeOwn` looks only at the name the record has for the app): red here.
        expect(returnsTo(kept({ action: `${at("x-events")}/common/enter` }), BACK, AT + 5000)).toBe(false);
    });

    describe("and the last step, which posts before anything else of the page runs (last-step.ts)", () => {
        const HAND_OVER = "psibase.sign-in.hand-over.v1";
        const LAST_STEP = "psibase.sign-in.last-step.v1";
        /** The page's first module, loaded at `url` with `store` in the tab's storage: whether it says the load has left for the app, and where it posted. */
        const load = async (url: string, store: Record<string, unknown>) => {
            vi.resetModules();
            setURL(url);
            window.sessionStorage.clear();
            for (const [key, value] of Object.entries(store)) window.sessionStorage.setItem(key, JSON.stringify(value));
            const posted: (string | null)[] = [];
            const submit = vi.spyOn(HTMLFormElement.prototype, "submit").mockImplementation(function (this: HTMLFormElement) {
                posted.push(this.getAttribute("action"));
            });
            const { submitting } = await import("./last-step");
            submit.mockRestore();
            return { submitting, posted, left: Object.keys(store).filter((key) => window.sessionStorage.getItem(key) !== null) };
        };

        it("back from the vault's page (`vg=1`) with the tab's record of a round into an app: the session is posted at once, as before", async () => {
            const done = await load(`${BACK}&vg=1`, { [HAND_OVER]: kept({ at: Date.now() }) });
            // FAULT (the last step posts nothing at all): red here.
            expect(done.posted).toEqual([`${at("tokens")}/common/accept-session`]);
            // FAULT (posted, and the load said not to have left: the page would run on behind the post): red here.
            expect(done.submitting).toBe(true);
        });

        it("THE SAME RETURN WITH A RECORD THAT NAMES A NODE'S OWN SERVICE FOR THE APP, or whose last step is at one's host: NOTHING IS POSTED, the load has not left, and the record is left for the page, which refuses it (`returnsTo`)", async () => {
            for (const over of [{ app: "x-events" }, { action: `${at("x-events")}/common/accept-session` }]) {
                const done = await load(`${BACK}&vg=1`, { [HAND_OVER]: kept({ at: Date.now(), ...over }) });
                // FAULT (`fromVaultPage` does not ask `forNodeOwn`): red here at the first record: the session is posted to tokens, for a round the record says is x-events'.
                expect(done.posted, JSON.stringify(over)).toEqual([]);
                // FAULT (refused, and the load said to have left: nothing of the page would run, and it stays blank): red here at the first record.
                expect(done.submitting, JSON.stringify(over)).toBe(false);
                // FAULT (the record taken out before it is refused): red here at the first record.
                expect(done.left, JSON.stringify(over)).toEqual([HAND_OVER]);
            }
        });

        it("the reload that posts (`last=1`): to an app's host, as before", async () => {
            const done = await load(`${BACK}&last=1`, { [LAST_STEP]: { action: `${at("tokens")}/common/enter#grant=a.b`, fields: { token: "t0", path: "/" }, at: Date.now() } });
            // FAULT (the last step posts nothing at all): red here.
            expect(done.posted).toEqual([`${at("tokens")}/common/enter#grant=a.b`]);
            // FAULT (posted, and the load said not to have left): red here.
            expect(done.submitting).toBe(true);
        });

        it("THE SAME RELOAD WITH A NODE'S OWN SERVICE FOR ITS ADDRESS: nothing is posted, and the load has not left", async () => {
            const done = await load(`${BACK}&last=1`, { [LAST_STEP]: { action: `${at("x-events")}/common/enter`, fields: { token: "t0", path: "/" }, at: Date.now() } });
            // FAULT (`submit` posts wherever it is told): red here.
            expect(done.posted).toEqual([]);
            // FAULT (`submit` refuses, and answers that it posted: the page would stay blank): red here.
            expect(done.submitting).toBe(false);
        });
    });
});
