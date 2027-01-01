// @vitest-environment happy-dom
import { act } from "react";
import { type Root, createRoot } from "react-dom/client";
import { afterEach, beforeAll, beforeEach, describe, expect, it } from "vitest";

import { accountName, accountNumber } from "@psibase/common-lib";

import { KIND, VOTE } from "@/lib/plugin";
import { FakeHome, FakePlugin, acct, four, idOf, offer, one } from "@/test/fake-plugin";

import { App } from "./app";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root | undefined;

const settle = async (rounds = 8) => {
    for (let i = 0; i < rounds; i++) {
        await act(async () => {
            await new Promise((done) => setTimeout(done, 0));
        });
    }
};
const hide = async () => {
    await act(async () => root?.unmount());
    root = undefined;
    document.body.innerHTML = "";
};
const show = async (plugin: FakePlugin, at = "/", home = new FakeHome()) => {
    await hide();
    window.history.replaceState(null, "", at);
    const host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
    await act(async () => root!.render(<App plugin={plugin} home={home} />));
    await settle();
    return home;
};
const find = <T extends HTMLElement = HTMLElement>(id: string) => document.querySelector<T>(`[data-testid="${id}"]`);
const all = (id: string) => Array.from(document.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`));
const words = (el: Element | null | undefined) => (el?.textContent ?? "").replace(/\s+/g, " ").trim();
const said = (id: string) => words(find(id));
const row = (id: string, data: string) => document.querySelector<HTMLElement>(`[data-testid="${id}"][data-row="${data}"]`);
const rows = (id: string) => all(id).map((one) => one.dataset.row);
const view = () => document.querySelector<HTMLElement>("[data-view]")?.dataset.view;
const at = () => window.location.pathname;
const mains = () => Array.from(document.querySelectorAll<HTMLElement>("[data-main]"), (one) => one.dataset.testid);
const buttons = () => Array.from(document.querySelectorAll<HTMLButtonElement>("main button"), (one) => one.dataset.testid ?? "");
const press = async (el: Element | null | undefined) => {
    expect(el).toBeTruthy();
    await act(async () => {
        (el as HTMLElement).click();
    });
    await settle();
};
const type = async (id: string, text: string) => {
    const el = find<HTMLInputElement | HTMLTextAreaElement>(id);
    expect(el).toBeTruthy();
    const kind = el instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    await act(async () => {
        Object.getOwnPropertyDescriptor(kind, "value")!.set!.call(el, text);
        el!.dispatchEvent(new Event("input", { bubbles: true }));
    });
};
const choose = async (id: string, value: string) => {
    const el = find<HTMLSelectElement>(id);
    expect(el).toBeTruthy();
    await act(async () => {
        Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value")!.set!.call(el, value);
        el!.dispatchEvent(new Event("change", { bubbles: true }));
    });
    await settle();
};
const elsewhere = async (change: () => void) => {
    await act(async () => change());
    await settle();
};
const textsOf = (node: Node): string[] => (node.nodeType === 3 ? [node.textContent ?? ""] : Array.from(node.childNodes).flatMap((child) => textsOf(child)));
const reads = () =>
    [...textsOf(document.body), ...Array.from(document.querySelectorAll("[title], [aria-label], [placeholder]"), (el) => ["title", "aria-label", "placeholder"].map((name) => el.getAttribute(name) ?? "").join("\n"))].join("\n");
const CODE_WORD = /\b[a-z]+_[a-z_]+\b|\b[a-z]+[A-Z][A-Za-z]*\b|\b[A-Z]+_[A-Z_]+\b|\bkind [0-9]/;
const doneSays = () => ({ ok: find("view-done")?.dataset.ok, title: said("title"), lines: all("done-line").map(words), state: said("decision-state"), next: said("done-next") });

const VECTOR = idOf(0x00, 0x44, 0x32, 0x14, 0xc7, 0x42, 0x54, 0xbf);
const SIGNS = /^[0-9A-HJKMNP-TV-Z]{4}-[0-9A-HJKMNP-TV-Z]{4}-[0-9A-HJKMNP-TV-Z]{4}$/;

beforeEach(() => {
    window.scrollTo = () => undefined;
});
afterEach(hide);

describe("the names the tests use", () => {
    it("are accounts' names that read back as written", () => {
        for (const name of ["alice", "bob", "carol", "dave", "erin", "frank", "grace", "zoe", "mallory", "spammer", "accounts", "tokens"]) expect(accountName(accountNumber(name))).toBe(name);
    });
});

describe("a network with no producer yet", () => {
    it("says so, shows no row, and offers a visitor the one step of offering a node", async () => {
        await show(new FakePlugin("zoe"));
        expect(view()).toBe("overview");
        expect(said("no-producers")).toBe("No producer is in force yet.");
        expect(rows("producer-row")).toEqual([]);
        expect(said("tile-producers")).toBe("Producers0at most 21");
        expect(said("tile-needed")).toContain("–");
        expect(mains()).toEqual(["offer-a-node"]);
    });
});

describe("a network with one producer", () => {
    it("shows the one, what a change needs, and that nothing is to be done alone", async () => {
        const plugin = one();
        plugin.seats[0].keyId = VECTOR;
        await show(plugin);
        expect(rows("producer-row")).toEqual(["alice"]);
        expect(said("tile-producers")).toBe("Producers1at most 21");
        expect(said("tile-form")).toContain("CFT");
        expect(said("tile-needed")).toContain("1 of 1");
        expect(words(row("producer-row", "alice"))).toContain("0123-4567-89AB");
        expect(words(row("producer-row", "alice"))).toContain("psi.alice.example");
        expect(said("next-alone")).toContain("You are the only producer.");
        expect(mains()).toEqual([]);
        expect(said("whoami")).toBe("@alice · producer");
    });

    it("shows an offer made elsewhere at once, and the only producer's proposal makes the change as it is sent", async () => {
        const plugin = one();
        await show(plugin);
        await elsewhere(() => {
            plugin.offers.push(offer("erin", 0x50));
            plugin.tell();
        });
        expect(said("next-offer")).toContain("@erin has offered a node.");
        expect(mains()).toEqual(["next-open"]);
        expect(plugin.calls).toEqual([]);
        await press(find("next-open"));
        expect(at()).toBe("/producer/erin");
        expect(mains()).toEqual(["propose-admit"]);
        await press(find("propose-admit"));
        expect(plugin.calls).toEqual([{ method: "propose_account", args: { kind: KIND.ADMIT, account: "erin" } }]);
        expect(at()).toBe("/done");
        expect(doneSays()).toEqual({ ok: "yes", title: "Proposed", lines: ["Admit @erin as a producer"], state: "Decision 1 is closed: made, with 1 yes and 0 no.", next: "Open the decision" });
    });
});

describe("an open decision the signed-in producer has not voted on", () => {
    it("is the one next step of the overview, and counts beside Decisions", async () => {
        await show(four("alice"));
        expect(said("waiting-count")).toBe("2");
        expect(said("next-vote")).toContain("Waiting for your vote · 2 in all");
        expect(said("next-vote")).toContain("Admit @erin as a producer");
        expect(said("tile-needed")).toContain("3 of 4");
        expect(said("tile-open")).toContain("2 wait for you");
        expect(mains()).toEqual(["next-open"]);
        await press(find("next-open"));
        expect(at()).toBe("/decision/12");
    });

    it("is listed first, with the one main button on the first that waits", async () => {
        await show(four("alice"), "/decisions");
        expect(rows("decision-row")).toEqual(["12", "13", "14"]);
        expect(words(row("decision-row", "12"))).toContain("waits for you");
        expect(words(row("decision-row", "14"))).toContain("you voted yes");
        expect(mains()).toEqual(["open-decision"]);
        expect(row("decision-row", "12")?.querySelector("[data-main]")).not.toBeNull();
    });

    it("shows what changes and who voted, and sends the producer's yes as its account's one call", async () => {
        const plugin = four("alice");
        await show(plugin, "/decision/12");
        expect(said("title")).toBe("Admit @erin as a producer");
        expect(said("what-changes")).toContain("@alice, @bob, @carol, @dave, @erin");
        expect(said("tally")).toContain("2 of the 3 needed · 4 producers");
        expect([said("voted-yes"), said("voted-no"), said("voted-not")]).toEqual(["yes @bob, @carol", "no –", "not yet @alice, @dave"]);
        expect(said("vote-yes")).toBe("Vote yes and make the change");
        expect(said("would-decide")).toBe("Yours would be vote 3 of the 3 needed: the change is made as you vote.");
        expect(find("vote-none")).toBeNull();
        expect(find("withdraw")).toBeNull();
        expect(mains()).toEqual(["vote-yes"]);
        await press(find("vote-yes"));
        expect(plugin.calls).toEqual([{ method: "vote", args: { id: 12, vote: VOTE.YES } }]);
        expect(at()).toBe("/done");
        expect(doneSays()).toEqual({ ok: "yes", title: "Your yes is counted", lines: ["Admit @erin as a producer"], state: "Decision 12 is closed: made, with 3 yes and 0 no.", next: "Open the decision" });
        expect(mains()).toEqual(["done-next"]);
        await press(find("done-next"));
        expect(at()).toBe("/decision/12");
        expect(said("closed")).toBe("This decision is closed: made, with 3 yes and 0 no, at block 1,204,300 (27 Dec 2026, 19:33 UTC).");
    });

    it("sends a no as a no", async () => {
        const plugin = four("alice");
        await show(plugin, "/decision/13");
        expect(said("vote-yes")).toBe("Vote yes");
        await press(find("vote-no"));
        expect(plugin.calls).toEqual([{ method: "vote", args: { id: 13, vote: VOTE.NO } }]);
        expect(doneSays().title).toBe("Your no is counted");
    });

    it("sends once when the button is pressed twice", async () => {
        const plugin = four("alice");
        await show(plugin, "/decision/13");
        await act(async () => {
            find("vote-yes")!.click();
            find("vote-yes")!.click();
        });
        await settle();
        expect(plugin.calls).toHaveLength(1);
    });
});

describe("an open decision the signed-in producer has voted on", () => {
    it("says the vote, offers no second yes, and takes the vote back as one call", async () => {
        const plugin = four("bob");
        await show(plugin, "/decision/12");
        expect(said("you-voted")).toBe("you voted yes");
        expect(find("vote-yes")).toBeNull();
        expect(find("vote-no")).not.toBeNull();
        expect(mains()).toEqual([]);
        await press(find("vote-none"));
        expect(plugin.calls).toEqual([{ method: "vote", args: { id: 12, vote: VOTE.NONE } }]);
        expect(doneSays()).toEqual({ ok: "yes", title: "Your vote is taken back", lines: ["Admit @erin as a producer"], state: "Decision 12 is open: 1 of the 3 needed so far.", next: "Open the decision" });
    });

    it("is closed by its proposer alone", async () => {
        const plugin = four("alice");
        await show(plugin, "/decision/14");
        expect(said("you-voted")).toBe("you voted yes");
        await press(find("withdraw"));
        expect(plugin.calls).toEqual([{ method: "withdraw", args: { id: 14 } }]);
        expect(doneSays()).toMatchObject({ ok: "yes", title: "Closed", next: "Decisions" });
        await show(four("bob"), "/decision/14");
        expect(find("withdraw")).toBeNull();
    });

    it("that holds the number after the producers changed is counted again with the vote as it stands", async () => {
        const holds = (user: string) => {
            const plugin = four(user);
            plugin.decisions[0].yes = [acct("bob"), acct("carol"), acct("dave")];
            return plugin;
        };
        const alice = holds("alice");
        await show(alice, "/decision/12");
        expect(find("holds-the-number")).not.toBeNull();
        expect(mains()).toEqual(["vote-yes"]);
        await press(find("count-again"));
        expect(alice.calls).toEqual([{ method: "vote", args: { id: 12, vote: VOTE.NONE } }]);
        expect(doneSays()).toMatchObject({ title: "Counted again", state: "Decision 12 is closed: made, with 3 yes and 0 no." });
        const bob = holds("bob");
        await show(bob, "/decision/12");
        expect(mains()).toEqual(["count-again"]);
        await press(find("count-again"));
        expect(bob.calls).toEqual([{ method: "vote", args: { id: 12, vote: VOTE.YES } }]);
    });
});

describe("a change of a kind the page has no words for", () => {
    it("is said so, with no number for its kind, open and closed", async () => {
        const plugin = four("alice");
        const decision = plugin.proposes(77, {}, "bob");
        await show(plugin, `/decision/${decision.id}`);
        expect(said("title")).toBe("A change this page has no words for");
        expect(reads()).not.toContain("77");
        await elsewhere(() => {
            plugin.ends(decision.id, 9);
            plugin.tell();
        });
        expect(said("title")).toBe("A change this page has no words for");
        expect(said("closed")).toContain("This decision is closed: ended, with 1 yes and 0 no");
        expect(reads()).not.toContain("77");
    });
});

describe("a decision that was decided", () => {
    it("says how it ended and offers no vote", async () => {
        const plugin = four("alice");
        await show(plugin, "/decision/11");
        expect(said("title")).toBe("A snapshot every 24 hours");
        expect(said("closed")).toContain("This decision is closed: made, with 3 yes and 0 no, at block");
        expect(buttons()).toEqual([]);
        await show(plugin, "/decision/9");
        expect(said("closed")).toContain("refused, with 1 yes and 3 no");
        await show(plugin, "/decision/99");
        expect(said("no-such")).toContain("No decision of the number 99 is open");
        expect(plugin.calls).toEqual([]);
    });

    it("is read by anybody at its address, though open decisions are for the producers", async () => {
        await show(four("zoe"), "/decision/11");
        expect(said("closed")).toContain("This decision is closed: made, with 3 yes and 0 no");
        expect(find("for-producers")).toBeNull();
    });

    it("is listed under Past with its outcome and its count", async () => {
        await show(four("zoe"), "/past");
        expect(rows("past-row")).toEqual(["11", "10", "9", "8", "7", "5"]);
        expect(words(row("past-row", "9"))).toContain("At most 21 producers");
        expect(words(row("past-row", "9"))).toContain("refused");
        expect(words(row("past-row", "7"))).toContain("ran out of time");
        expect(words(row("past-row", "8"))).toContain("Freeze the account @spammer");
        expect(words(row("past-row", "5"))).toContain("what each account ran before");
    });

    it("has nothing to list where nothing was decided", async () => {
        await show(one(), "/past");
        expect(said("nothing-decided")).toBe("Nothing has been decided yet.");
    });
});

describe("a frozen account", () => {
    it("is listed while the chain says it is frozen, and leaves the list when it is unfrozen elsewhere", async () => {
        const plugin = four("alice");
        await show(plugin, "/settings");
        expect(rows("frozen-row")).toEqual(["spammer"]);
        expect(find("to-unfreeze")).not.toBeNull();
        const opened = plugin.opened.length;
        await elsewhere(() => {
            plugin.frozen.delete("spammer");
            plugin.tell();
        });
        expect(rows("frozen-row")).toEqual([]);
        expect(plugin.opened.length).toBe(opened);
        expect(plugin.calls).toEqual([]);
    });

    it("is shown as frozen on its own page, where a producer proposes to unfreeze it", async () => {
        const plugin = four("alice");
        await show(plugin, "/service/spammer");
        expect(said("frozen")).toBe("frozen by a decision");
        await press(find("propose-unfreeze"));
        expect(plugin.calls).toEqual([{ method: "propose_account", args: { kind: KIND.UNFREEZE, account: "spammer" } }]);
    });

    it("is listed for a visitor with nothing to press", async () => {
        await show(four("zoe"), "/settings");
        expect(rows("frozen-row")).toEqual(["spammer"]);
        expect(find("to-unfreeze")).toBeNull();
        expect(find("change")).toBeNull();
    });
});

describe("a release that is offered", () => {
    it("is listed by its label and twelve signs, with who named it", async () => {
        await show(four("alice"), "/releases");
        expect(rows("release-row")).toEqual(["CDEFGHJKMNPQ"]);
        expect(words(row("release-row", "CDEFGHJKMNPQ"))).toContain("0.30.1 CDEF-GHJK-MNPQ");
        expect(words(row("release-row", "CDEFGHJKMNPQ"))).toContain("@carol");
        expect(words(row("release-row", "CDEFGHJKMNPQ"))).toContain("deciding");
        expect(rows("upgrade-row")).toEqual(["5"]);
        expect(said("naming-not-here")).toBe("This page lists the releases that are named. It does not name one yet.");
    });

    it("leads to its open decision where there is one", async () => {
        await show(four("alice"), "/release/CDEFGHJKMNPQ");
        expect(rows("release-account")).toEqual(["accounts"]);
        expect(said("release-needs")).toContain("Needs node software 0.30.1 or later: 3 of 4 producers say theirs is (@alice, @bob, @carol).");
        expect(mains()).toEqual(["open-decision"]);
        await press(find("open-decision"));
        expect(at()).toBe("/decision/13");
        expect(said("release-card")).toContain("0.30.1 CDEF-GHJK-MNPQ");
    });

    it("is proposed with its id as the bytes that were answered, never as text", async () => {
        const plugin = four("alice");
        plugin.decisions = plugin.decisions.filter((decision) => decision.kind !== KIND.UPGRADE);
        await show(plugin, "/release/CDEFGHJKMNPQ");
        expect(mains()).toEqual(["propose-upgrade"]);
        await press(find("propose-upgrade"));
        expect(plugin.calls.map((call) => call.method)).toEqual(["propose_upgrade"]);
        const release = plugin.calls[0].args.release;
        expect(release).toBeInstanceOf(Uint8Array);
        expect(Array.from(release as Uint8Array)).toEqual(Array.from(plugin.releases[0].id));
        expect(doneSays()).toMatchObject({ ok: "yes", title: "Proposed", state: "Decision 15 is open: 1 of the 3 needed so far." });
        await press(find("done-next"));
        expect(at()).toBe("/decision/15");
    });

    it("that is not named has no page of its own", async () => {
        await show(four("alice"), "/release/000000000000");
        expect(find("no-release")).not.toBeNull();
        expect(buttons()).toEqual([]);
    });

    it("was made as an upgrade a producer can propose to go back from", async () => {
        const plugin = four("alice");
        await show(plugin, "/upgrade/5");
        expect(rows("before-row")).toEqual(["accounts", "tokens"]);
        expect(words(row("before-row", "tokens"))).toContain("nothing to go back to");
        await press(find("propose-go-back"));
        expect(plugin.calls).toEqual([{ method: "propose_number", args: { kind: KIND.GO_BACK, value: 5 } }]);
    });
});

describe("a visitor", () => {
    it("who is not signed in is asked to sign in through Home, and nothing is asked of the plugin", async () => {
        const plugin = four("");
        const home = await show(plugin, "/decision/12");
        expect(view()).toBe("sign-in");
        expect(find("nav")).toBeNull();
        expect(mains()).toEqual(["sign-in"]);
        expect(plugin.opened).toEqual([]);
        await press(find("sign-in"));
        expect(home.signInsAsked).toBe(1);
        expect(plugin.calls).toEqual([]);
        expect(plugin.opened).toEqual([]);
    });

    it("who is signed in and no producer is told that open decisions are for the producers", async () => {
        const plugin = four("zoe");
        await show(plugin, "/decisions");
        expect(find("for-producers")).not.toBeNull();
        await show(plugin, "/decision/12");
        expect(find("for-producers")).not.toBeNull();
        expect(find("vote-yes")).toBeNull();
        await show(plugin, "/propose/snapshots");
        expect(said("only-producers")).toBe("Only a producer in force opens a decision.");
        expect(find("propose-this")).toBeNull();
        expect(plugin.asked("decisions")).toEqual([]);
        expect(plugin.calls).toEqual([]);
    });

    it("whom a decision would admit reads that decision and has no vote", async () => {
        const plugin = four("erin");
        await show(plugin, "/decision/12");
        expect(said("title")).toBe("Admit @erin as a producer");
        expect(said("tally")).toContain("2 of the 3 needed");
        expect(said("only-producers-vote")).toBe("Only the producers vote.");
        expect(buttons().filter((id) => id !== "info")).toEqual([]);
        expect(said("whoami")).toBe("@erin · offered a node");
    });

    it("offers its own node with the text its node gives, and is shown the key that was read as twelve signs", async () => {
        const plugin = four("zoe");
        await show(plugin, "/node");
        expect(view()).toBe("offer");
        expect(find<HTMLButtonElement>("offer-node")?.disabled).toBe(true);
        await type("endpoint", "node.zoe.example");
        await type("node-text", "what the node gave");
        expect(find<HTMLButtonElement>("offer-node")?.disabled).toBe(false);
        await press(find("offer-node"));
        expect(plugin.calls).toEqual([{ method: "offer", args: { endpoint: "node.zoe.example", peer: "", text: "what the node gave" } }]);
        expect(doneSays()).toMatchObject({ ok: "yes", title: "Your node is offered", next: "My node" });
        expect(doneSays().lines[0]).toBe("Read from your node's text: the key MNPQ-RSTV-WXYZ.");
        await press(find("done-next"));
        expect(view()).toBe("my-node");
        expect(find<HTMLInputElement>("endpoint")?.value).toBe("node.zoe.example");
        expect(said("key")).toBe("MNPQ-RSTV-WXYZ");
        expect(said("whoami")).toBe("@zoe · offered a node");
    });
});

const ADDRESSES = [
    "/",
    "/decisions",
    "/decision/12",
    "/decision/13",
    "/decision/14",
    "/decision/11",
    "/decision/99",
    "/propose",
    "/propose/admit",
    "/propose/admit/frank",
    "/propose/remove",
    "/propose/set",
    "/propose/most",
    "/propose/snapshots",
    "/propose/limit",
    "/propose/limit/calls",
    "/propose/freeze",
    "/propose/unfreeze/spammer",
    "/producers",
    "/producer/alice",
    "/producer/dave",
    "/producer/erin",
    "/producer/frank",
    "/producer/zoe",
    "/node",
    "/node/key",
    "/node/leave",
    "/releases",
    "/release/CDEFGHJKMNPQ",
    "/release/000000000000",
    "/upgrade/5",
    "/upgrade/6",
    "/service/accounts",
    "/service/spammer",
    "/settings",
    "/repair",
    "/past",
    "/done",
    "/about",
    "/about/keys",
    "/nothing",
];
const ROLES = ["alice", "bob", "erin", "zoe", ""];

describe("every address, for a producer, an account that offers a node, a visitor and nobody", () => {
    type Seen = { who: string; at: string; view: string | undefined; mains: number; calls: number; text: string; reads: string; buttons: string[]; keys: string[]; asked: string[]; reading: boolean };
    const seen: Seen[] = [];
    const where = (one: Seen) => `${one.who || "nobody"} ${one.at}`;

    beforeAll(async () => {
        window.scrollTo = () => undefined;
        for (const who of ROLES) {
            for (const address of ADDRESSES) {
                const plugin = four(who);
                await show(plugin, address);
                seen.push({
                    who,
                    at: address,
                    view: view(),
                    mains: mains().length,
                    calls: plugin.calls.length,
                    text: document.body.textContent ?? "",
                    reads: reads(),
                    buttons: buttons(),
                    keys: all("key").map(words),
                    asked: plugin.opened.map((query) => query.name),
                    reading: find("reading") !== null || find("unread") !== null,
                });
            }
        }
        await hide();
    }, 120000);

    it("shows a view that was read whole", () => {
        expect(seen).toHaveLength(ADDRESSES.length * ROLES.length);
        expect(seen.filter((one) => one.view === undefined || one.reading).map(where)).toEqual([]);
    });

    it("has at most one main button", () => {
        expect(seen.filter((one) => one.mains > 1).map(where)).toEqual([]);
    });

    it("sends nothing on arrival", () => {
        expect(seen.filter((one) => one.calls > 0).map(where)).toEqual([]);
    });

    it("shows a key as twelve signs and nowhere a run of hex", () => {
        expect(seen.filter((one) => /[0-9a-fA-F]{16,}/.test(one.text)).map(where)).toEqual([]);
        expect(seen.flatMap((one) => one.keys.filter((key) => key !== "no key" && !SIGNS.test(key)).map((key) => `${where(one)}: ${key}`))).toEqual([]);
        expect(seen.some((one) => one.keys.length > 0)).toBe(true);
    });

    it("says nothing by a method's name, a kind's number or another word of the code", () => {
        expect(seen.flatMap((one) => (CODE_WORD.exec(one.reads) ?? []).map((word) => `${where(one)}: ${word}`))).toEqual([]);
        expect(CODE_WORD.test("propose_account")).toBe(true);
        expect(CODE_WORD.test("setAuthServ")).toBe(true);
        expect(CODE_WORD.test("MAX_UI_EVENTS")).toBe(true);
        expect(CODE_WORD.test("a change of kind 10")).toBe(true);
        expect(seen.every((one) => one.reads.length > 0)).toBe(true);
    });

    it("selects the view by the address", () => {
        const of = (who: string) => Object.fromEntries(seen.filter((one) => one.who === who).map((one) => [one.at, one.view]));
        expect(of("alice")).toEqual({
            "/": "overview",
            "/decisions": "decisions",
            "/decision/12": "decision",
            "/decision/13": "decision",
            "/decision/14": "decision",
            "/decision/11": "decision",
            "/decision/99": "decision",
            "/propose": "propose",
            "/propose/admit": "propose-admit",
            "/propose/admit/frank": "propose-admit",
            "/propose/remove": "propose-remove",
            "/propose/set": "propose-set",
            "/propose/most": "propose-most",
            "/propose/snapshots": "propose-snapshots",
            "/propose/limit": "propose-limit",
            "/propose/limit/calls": "propose-limit",
            "/propose/freeze": "propose-freeze",
            "/propose/unfreeze/spammer": "propose-unfreeze",
            "/producers": "producers",
            "/producer/alice": "producer",
            "/producer/dave": "producer",
            "/producer/erin": "producer",
            "/producer/frank": "producer",
            "/producer/zoe": "producer",
            "/node": "my-node",
            "/node/key": "my-key",
            "/node/leave": "leave",
            "/releases": "releases",
            "/release/CDEFGHJKMNPQ": "release",
            "/release/000000000000": "release",
            "/upgrade/5": "upgrade",
            "/upgrade/6": "upgrade",
            "/service/accounts": "service",
            "/service/spammer": "service",
            "/settings": "settings",
            "/repair": "repair",
            "/past": "past",
            "/done": "overview",
            "/about": "about",
            "/about/keys": "about",
            "/nothing": "overview",
        });
        expect(new Set(Object.values(of("")))).toEqual(new Set(["sign-in"]));
        expect(of("zoe")["/node"]).toBe("offer");
        expect(of("erin")["/node"]).toBe("my-node");
    });

    it("gives a visitor no button that sends, but the offer of its own node", () => {
        const quiet = ["info", "show-service", "look-up", "more-offers"];
        const sends = Object.fromEntries(
            seen
                .filter((one) => one.who === "zoe")
                .map((one) => [one.at, one.buttons.filter((id) => !quiet.includes(id))] as const)
                .filter(([, ids]) => ids.length > 0),
        );
        expect(sends).toEqual({ "/node": ["offer-node"], "/node/key": ["offer-node"], "/node/leave": ["offer-node"] });
    });

    it("gives an account that offers a node its own node's buttons and no producer's", () => {
        const quiet = ["info", "show-service", "look-up", "more-offers"];
        const sends = Object.fromEntries(
            seen
                .filter((one) => one.who === "erin")
                .map((one) => [one.at, one.buttons.filter((id) => !quiet.includes(id))] as const)
                .filter(([, ids]) => ids.length > 0),
        );
        expect(sends).toEqual({ "/node": ["save-node"], "/node/key": ["read-key"], "/node/leave": ["take-offer-back"] });
    });

    it("asks the open decisions only as a producer, and nothing as nobody", () => {
        expect(seen.filter((one) => (one.who === "zoe" || one.who === "erin") && one.asked.includes("decisions")).map(where)).toEqual([]);
        expect(seen.filter((one) => one.who === "" && one.asked.length > 0).map(where)).toEqual([]);
        expect(seen.filter((one) => one.who === "alice" && one.at === "/decisions" && one.asked.includes("decisions")).map(where)).toEqual(["alice /decisions"]);
    });
});

describe("moving within the page", () => {
    it("writes the address at each move, returns with Back, and shows the place Home names", async () => {
        const plugin = four("alice");
        const home = await show(plugin, "/");
        await press(find("nav-decisions"));
        expect([at(), view()]).toEqual(["/decisions", "decisions"]);
        await press(row("decision-row", "12")?.querySelector('[data-testid="open-decision"]'));
        expect([at(), view(), said("title")]).toEqual(["/decision/12", "decision", "Admit @erin as a producer"]);
        await act(async () => {
            window.history.replaceState(null, "", "/decisions");
            window.dispatchEvent(new PopStateEvent("popstate"));
        });
        await settle();
        expect([at(), view()]).toEqual(["/decisions", "decisions"]);
        await act(async () => home.names("/past"));
        await settle();
        expect([at(), view()]).toEqual(["/past", "past"]);
        await act(async () => home.names("/decision/13"));
        await settle();
        expect([at(), view(), said("title")]).toEqual(["/decision/13", "decision", "Upgrade to the release 0.30.1 CDEF-GHJK-MNPQ"]);
        expect(plugin.calls).toEqual([]);
    });

    it("opens what a figure means beside it, with the way to the page that says more", async () => {
        await show(four("alice"), "/");
        expect(find("info-note")).toBeNull();
        await press(find("tile-form")?.querySelector('[data-testid="info"]'));
        expect(said("info-note")).toContain("BFT: the chain stays right even if fewer than a third of the producers lie or fail.");
        await press(find("info-note")?.querySelector("a"));
        expect([at(), view()]).toEqual(["/about/form", "about"]);
        expect(all("about-section").map((one) => one.dataset.section)).toContain("form");
    });
});

describe("what changes elsewhere", () => {
    it("shows on an open decision with nothing pressed, nothing called and no query opened", async () => {
        const plugin = four("alice");
        await show(plugin, "/decision/13");
        expect(said("tally")).toContain("1 of the 3 needed");
        const opened = plugin.opened.length;
        await elsewhere(() => {
            plugin.votes(13, "bob", VOTE.YES);
            plugin.tell();
        });
        expect(said("tally")).toContain("2 of the 3 needed");
        expect(said("voted-yes")).toBe("yes @carol, @bob");
        expect(said("vote-yes")).toBe("Vote yes and make the change");
        expect(plugin.calls).toEqual([]);
        expect(plugin.opened.length).toBe(opened);
    });

    it("shows in the count beside Decisions and in the list of offered nodes", async () => {
        const plugin = four("bob");
        await show(plugin, "/producers");
        expect(said("waiting-count")).toBe("2");
        expect(new Set(rows("offer-row"))).toEqual(new Set(["erin", "frank"]));
        await elsewhere(() => {
            plugin.proposes(KIND.FREEZE, { account: acct("mallory") }, "carol");
            plugin.offers.push(offer("grace", 0x70));
            plugin.tell();
        });
        expect(said("waiting-count")).toBe("3");
        expect(new Set(rows("offer-row"))).toEqual(new Set(["erin", "frank", "grace"]));
        expect(plugin.calls).toEqual([]);
    });

    it("shows more offered nodes only when asked, each page a live query of its own", async () => {
        const plugin = four("alice");
        plugin.pageSize = 2;
        await show(plugin, "/producers");
        expect(plugin.asked("candidatesAfter")).toEqual([]);
        for (let i = 0; i < 6 && find("more-offers"); i++) await press(find("more-offers"));
        expect(find("more-offers")).toBeNull();
        expect(new Set(rows("offer-row"))).toEqual(new Set(["erin", "frank"]));
        expect(plugin.asked("candidatesAfter").length).toBe(2);
        expect(plugin.calls).toEqual([]);
    });
});

describe("a send that fails", () => {
    it("is said on a page of its own in the refusal's words, with the way back", async () => {
        const plugin = four("alice");
        plugin.refuses = "this decision is closed.";
        await show(plugin, "/decision/12");
        await press(find("vote-yes"));
        expect(at()).toBe("/done");
        expect(doneSays()).toEqual({ ok: "no", title: "Not done", lines: ["It was refused: this decision is closed.", "Nothing was changed."], state: "", next: "Back" });
        expect(mains()).toEqual(["done-next"]);
        await press(find("done-next"));
        expect([at(), view()]).toEqual(["/decision/12", "decision"]);
        expect(said("tally")).toContain("2 of the 3 needed");
    });

    it("is not said to have changed nothing when no answer came", async () => {
        const plugin = four("alice");
        plugin.lost = "timeout";
        await show(plugin, "/decision/12");
        await press(find("vote-yes"));
        expect(doneSays().lines).toEqual(["No answer came: the plugin did not answer in time.", "Whether it was done is not known. Look before you send it again."]);
    });

    it("is said in the service's sentence, without the word that names the kind of failure", async () => {
        const plugin = four("alice");
        plugin.fails = { source: "plugin", message: "chain: this decision is closed" };
        await show(plugin, "/decision/12");
        await press(find("vote-yes"));
        expect(doneSays().lines).toEqual(["It was refused: this decision is closed.", "Nothing was changed."]);
    });

    it("is not said to have changed nothing when the plugin says that what became of it is unknown", async () => {
        const plugin = four("alice");
        plugin.fails = { source: "plugin", code: "timeout", message: "unknown-outcome: the page that was signing this closed" };
        await show(plugin, "/decision/12");
        await press(find("vote-yes"));
        expect(doneSays().lines).toEqual(["No answer came: the page that was signing this closed.", "Whether it was done is not known. Look before you send it again."]);
    });

    it("never names the method that was called, whatever the host says of it", async () => {
        const plugin = four("alice");
        plugin.fails = { source: "host", code: "no-method", message: "no such method: propose_account" };
        await show(plugin, "/propose/freeze/mallory");
        await press(find("propose-this"));
        expect(plugin.calls).toHaveLength(1);
        expect(doneSays().lines).toEqual(["It was refused: this page and the app do not fit together; load the page again.", "Nothing was changed."]);
        expect(CODE_WORD.exec(reads())).toBeNull();
    });

    it("leaves the service to say whether an account the address names can be admitted", async () => {
        const plugin = four("alice");
        plugin.refuses = "its key is not proven";
        await show(plugin, "/propose/admit/frank");
        expect(find<HTMLSelectElement>("pick-account")?.value).toBe("frank");
        await press(find("propose-this"));
        expect(plugin.calls).toEqual([{ method: "propose_account", args: { kind: KIND.ADMIT, account: "frank" } }]);
        expect(doneSays().lines[0]).toBe("It was refused: its key is not proven.");
    });
});

describe("what cannot be read", () => {
    it("says why with the one press that tries again, and tries nothing by itself", async () => {
        const plugin = four("zoe");
        plugin.failing.results = "the node is busy";
        await show(plugin, "/past");
        expect(said("unread")).toContain("The last decisions could not be read: the node is busy");
        const opened = plugin.opened.length;
        plugin.failing = {};
        await settle();
        expect(find("unread")).not.toBeNull();
        expect(plugin.opened.length).toBe(opened);
        await press(find("try-again"));
        expect(rows("past-row")).toHaveLength(6);
    });

    it("says why when the plugin cannot be started, and shows the page once it has", async () => {
        const plugin = four("alice");
        plugin.unreachable = "Producers could not be started";
        await show(plugin, "/");
        expect(said("unread")).toContain("Producers could not be read: Producers could not be started");
        expect(find("whoami")).toBeNull();
        await elsewhere(() => plugin.starts());
        expect(view()).toBe("overview");
        expect(said("whoami")).toBe("@alice · producer");
    });

    it("shows nothing of the last send to another account that signs in", async () => {
        const plugin = four("alice");
        await show(plugin, "/decision/13");
        await press(find("vote-yes"));
        expect(doneSays().title).toBe("Your yes is counted");
        await elsewhere(() => plugin.signsIn("zoe"));
        expect(find("view-done")).toBeNull();
        expect([at(), view()]).toEqual(["/", "overview"]);
        expect(said("whoami")).toBe("@zoe · signed in");
        expect(find("waiting-count")).toBeNull();
    });
});

describe("proposing a change", () => {
    const proposes = async (address: string, fill: () => Promise<void>) => {
        const plugin = four("alice");
        await show(plugin, address);
        await fill();
        expect(mains()).toEqual(["propose-this"]);
        await press(find("propose-this"));
        expect(doneSays()).toMatchObject({ ok: "yes", title: "Proposed", state: "Decision 15 is open: 1 of the 3 needed so far." });
        return plugin.calls;
    };

    it("says that it counts as the proposer's yes", async () => {
        await show(four("alice"), "/propose/snapshots");
        expect(said("counts-as-yes")).toBe("Counts as your yes: 1 of the 3 needed.");
    });

    it("lists the kinds, each a way to its form", async () => {
        await show(four("alice"), "/propose");
        expect(find("kinds")?.querySelectorAll("a")).toHaveLength(9);
        expect(mains()).toEqual([]);
    });

    it("admits an offered node whose key is proven, by the kind's number and the account's name", async () => {
        expect(
            await proposes("/propose/admit", async () => {
                expect(Array.from(find<HTMLSelectElement>("pick-account")!.options, (option) => option.value)).toEqual(["erin"]);
            }),
        ).toEqual([{ method: "propose_account", args: { kind: 0, account: "erin" } }]);
    });

    it("removes the producer that is chosen", async () => {
        expect(await proposes("/propose/remove", () => choose("pick-account", "dave"))).toEqual([{ method: "propose_account", args: { kind: 1, account: "dave" } }]);
    });

    it("sets the form and the whole set as chosen", async () => {
        expect(
            await proposes("/propose/set", async () => {
                expect(all("pick-producer").map((box) => [box.dataset.account, (box as HTMLInputElement).checked])).toEqual([
                    ["alice", true],
                    ["bob", true],
                    ["carol", true],
                    ["dave", true],
                    ["erin", false],
                ]);
                await press(document.querySelector('[data-testid="pick-producer"][data-account="erin"]'));
                await press(document.querySelector('[data-testid="pick-producer"][data-account="dave"]'));
                await choose("pick-form", "cft");
            }),
        ).toEqual([{ method: "propose_set", args: { bft: false, producers: ["alice", "bob", "carol", "erin"] } }]);
    });

    it("sets the most producers to a number that was typed, and to nothing else", async () => {
        const plugin = four("alice");
        await show(plugin, "/propose/most");
        expect(document.body.textContent).toContain("now 21; from 1 to 128");
        expect(find<HTMLButtonElement>("propose-this")?.disabled).toBe(true);
        await type("number", "thirty");
        expect(find<HTMLButtonElement>("propose-this")?.disabled).toBe(true);
        await type("number", "30");
        await press(find("propose-this"));
        expect(plugin.calls).toEqual([{ method: "propose_number", args: { kind: 3, value: 30 } }]);
    });

    it("sets how often a snapshot is made", async () => {
        expect(await proposes("/propose/snapshots", () => choose("pick-interval", "3600"))).toEqual([{ method: "propose_number", args: { kind: 4, value: 3600 } }]);
    });

    it("sets each limit by its own kind", async () => {
        expect(await proposes("/propose/limit", () => type("number", "2097152"))).toEqual([{ method: "propose_number", args: { kind: 7, value: 2097152 } }]);
        expect(await proposes("/propose/limit/calls", () => type("number", "8"))).toEqual([{ method: "propose_number", args: { kind: 8, value: 8 } }]);
        expect(await proposes("/propose/limit/services", () => type("number", "64"))).toEqual([{ method: "propose_number", args: { kind: 9, value: 64 } }]);
        expect(await proposes("/propose/limit/events", () => type("number", "128"))).toEqual([{ method: "propose_number", args: { kind: 10, value: 128 } }]);
    });

    it("moves to another limit's address when another limit is chosen", async () => {
        await show(four("alice"), "/propose/limit");
        await choose("pick-limit", "events");
        expect(at()).toBe("/propose/limit/events");
        expect(document.body.textContent).toContain("from 0 to 1,024");
    });

    it("freezes and unfreezes an account by its name", async () => {
        expect(await proposes("/propose/freeze", () => type("account", "mallory"))).toEqual([{ method: "propose_account", args: { kind: 11, account: "mallory" } }]);
        expect(await proposes("/propose/unfreeze/spammer", async () => undefined)).toEqual([{ method: "propose_account", args: { kind: 12, account: "spammer" } }]);
    });

    it("is offered on an offered node's page only while its key is proven and no decision is open for it", async () => {
        const plugin = four("alice");
        await show(plugin, "/producer/frank");
        expect(said("not-proven")).toBe("its key is not proven yet");
        expect(find("propose-admit")).toBeNull();
        await show(plugin, "/producer/erin");
        expect(mains()).toEqual(["open-decision"]);
        plugin.decisions = [];
        await show(plugin, "/producer/erin");
        expect(mains()).toEqual(["propose-admit"]);
        await show(plugin, "/producer/dave");
        await press(find("propose-remove"));
        expect(plugin.calls).toEqual([{ method: "propose_account", args: { kind: 1, account: "dave" } }]);
    });
});

describe("a producer's own node", () => {
    it("is saved with its key as the bytes that were answered", async () => {
        const plugin = four("alice");
        await show(plugin, "/node");
        expect(view()).toBe("my-node");
        expect(find<HTMLInputElement>("endpoint")?.value).toBe("psi.alice.example");
        expect(mains()).toEqual(["save-node"]);
        await type("operator", "Alice Co");
        await press(find("save-node"));
        expect(plugin.calls.map((call) => call.method)).toEqual(["keep"]);
        const { endpoint, key, key_verifier: verifier, says } = plugin.calls[0].args as { endpoint: string; key: unknown; key_verifier: unknown; says: Record<string, string> };
        expect(endpoint).toBe("psi.alice.example");
        expect(key).toBeInstanceOf(Uint8Array);
        expect(verifier).toBeInstanceOf(Uint8Array);
        expect(Array.from(key as Uint8Array)).toEqual(Array.from(plugin.seats[0].key));
        expect(says).toEqual({ peer: "p2p.alice.example:8090", operator: "Alice Co", country: "IS", site: "", contact: "", software: "0.30.1" });
        expect(doneSays()).toMatchObject({ ok: "yes", title: "Saved", next: "My node" });
    });

    it("takes a new block key in two steps: the node's text is read, then the producer puts the key in force", async () => {
        const plugin = four("alice");
        plugin.ownKeyNotBefore = 1798650300;
        await show(plugin, "/node/key");
        expect(view()).toBe("my-key");
        expect(find("registered-key")).toBeNull();
        expect(mains()).toEqual(["read-key"]);
        await type("node-text", "what the node gave");
        await press(find("read-key"));
        expect(plugin.calls).toEqual([{ method: "offer", args: { endpoint: "psi.alice.example", peer: "", text: "what the node gave" } }]);
        expect(doneSays().lines).toEqual(["Read from your node's text: the key MNPQ-RSTV-WXYZ.", "It is not in force yet. Put it in force under My block key."]);
        await press(find("done-next"));
        expect(at()).toBe("/node/key");
        expect(said("registered-key")).toBe("New keyMNPQ-RSTV-WXYZ proven");
        expect(said("not-before")).toBe("not before 30 Dec 2026, 17:05 UTC");
        expect(mains()).toEqual(["take-key"]);
        await press(find("take-key"));
        expect(plugin.calls.map((call) => call.method)).toEqual(["offer", "take_key"]);
        expect(doneSays().title).toBe("Your new key is in force");
    });

    it("leaves by a decision of the others, and an offer is taken back by its account alone", async () => {
        const alice = four("alice");
        await show(alice, "/node/leave");
        await press(find("propose-my-removal"));
        expect(alice.calls).toEqual([{ method: "propose_account", args: { kind: 1, account: "alice" } }]);
        const erin = four("erin");
        await show(erin, "/node/leave");
        await press(find("take-offer-back"));
        expect(erin.calls).toEqual([{ method: "leave", args: {} }]);
        expect(doneSays()).toMatchObject({ ok: "yes", title: "Your offer is taken back", next: "Overview" });
        await press(find("done-next"));
        expect(said("whoami")).toBe("@erin · signed in");
    });
});
