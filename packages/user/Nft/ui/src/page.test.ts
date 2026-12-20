// Nifty with the dummy hooks, pressed as a person presses it: what it shows, and what it asks of its hooks. The
// dummy answers as the plugin's live query does (hooks-dummy.ts): the page is only ever HANDED answers.
//
// Each test names what it holds, and each was seen to fail from a fault planted in the page (page.ts, dom.ts or
// index.html).
import { beforeEach, describe, expect, it } from "vitest";

import { account } from "./dom";
import type { Mine } from "./hooks";
import { type DummyOptions, makeDummy } from "./hooks-dummy";
import { AUTO_WORDS, MEMO_MAX_BYTES, NOT_LIVE_WORDS, SIGN_IN, bytesOf } from "./page";
import { page, settled } from "./testing";

/** alice: her own 3 and 5 (5 on offer to bob), 8 that carol made; 9, which bob made and offers her; carol's accepted at once. */
const ALICE: Partial<Mine> = {
    owned: [
        { id: 3, issuer: "alice", offeredTo: "" },
        { id: 5, issuer: "alice", offeredTo: "bob" },
        { id: 8, issuer: "carol", offeredTo: "" },
    ],
    incoming: [{ id: 9, issuer: "bob", from: "bob" }],
    autoAccept: ["carol"],
};
const open = (options: DummyOptions = {}) => {
    const dummy = makeDummy({ mine: ALICE, ...options });
    return { dummy, ...page(dummy.hooks) };
};

beforeEach(() => {
    document.body.innerHTML = "";
});

describe("the one screen", () => {
    it("shows what it is handed: yours, what is offered to you, whose NFTs are accepted at once, each with its count and its buttons", () => {
        const p = open();
        expect(p.words("who")).toBe("@alice");
        expect(p.owned().map((r) => [r.words, r.buttons])).toEqual([
            ["#3 by @alice", ["Give", "Burn"]],
            ["#5 by @alice offered to @bob", ["Take back"]],
            ["#8 by @carol", ["Give", "Burn"]],
        ]);
        expect(p.incoming().map((r) => [r.words, r.buttons])).toEqual([["#9 by @bob from @bob", ["Accept"]]]);
        expect(p.issuers().map((r) => [r.words, r.buttons])).toEqual([["@carol", ["Stop"]]]);
        expect([p.words("yours-count"), p.words("offered-count"), p.words("auto-count")]).toEqual(["3", "1", "1"]);
        expect(p.words("mint")).toBe("New NFT");
        // The screen's own words: its name, and the three lists'.
        expect([...p.root.querySelectorAll("h1, h2")].map((title) => title.firstChild?.textContent?.trim())).toEqual(["Nifty", "Yours", "Offered to you", "Accept at once"]);
        // Nothing is marked, nothing is said, and nothing stands in place of the lists.
        expect([p.seen("pending"), p.seen("not-live"), p.seen("more"), p.seen("state"), p.seen("retry"), p.seen("banner")]).toEqual([false, false, false, false, false, false]);
        expect(p.all("said")).toEqual([]);
    });

    it("an account with nothing: one quiet word in each list", () => {
        const p = open({ mine: {} });
        expect([p.words("owned"), p.words("incoming"), p.words("issuers")]).toEqual(["None", "None", "None"]);
        expect([p.words("yours-count"), p.words("offered-count"), p.words("auto-count")]).toEqual(["0", "0", "0"]);
        expect([p.owned(), p.incoming(), p.issuers()]).toEqual([[], [], []]);
        // A new NFT and an issuer can still be asked for.
        expect([p.can("mint"), p.seen("issuer")]).toEqual([true, true]);
    });

    it("every account is named through the one function: `@name`, whole, in the style kept for names", () => {
        const p = open();
        // In the order of the page: who is signed in; each NFT's issuer and whom it is on offer to; who offers; the issuers.
        expect(p.names()).toEqual([
            ["@alice", "alice"],
            ["@alice", "alice"],
            ["@alice", "alice"],
            ["@bob", "bob"],
            ["@carol", "carol"],
            ["@bob", "bob"],
            ["@bob", "bob"],
            ["@carol", "carol"],
        ]);
        // No name is written beside the function: outside those, nothing on the page has the mark of a name.
        const rest = p.root.cloneNode(true) as HTMLElement;
        rest.querySelectorAll(".acct").forEach((name) => name.remove());
        expect(rest.textContent).not.toContain("@");
        // What the function makes: the account's exact name after the mark, never by colour alone.
        const made = account("tkbznonku.long-name");
        expect([made.tagName, made.className, made.textContent, made.dataset.account]).toEqual(["SPAN", "acct", "@tkbznonku.long-name", "tkbznonku.long-name"]);
    });

    it("nobody signed in: one line, no lists, and no sign-in of the page's own", () => {
        const p = open({ user: "" });
        expect([p.words("who"), p.words("state")]).toEqual(["Not signed in", SIGN_IN]);
        expect([p.seen("lists"), p.seen("mint"), p.seen("retry"), p.seen("pending"), p.seen("not-live")]).toEqual([false, false, false, false, false]);
        // (Home signs a person in: nothing here can be pressed.)
        expect([...p.root.querySelectorAll("button, a, input")].filter((el) => !el.closest("[hidden]"))).toEqual([]);
        expect(p.dummy.calls).toEqual([]);
        // Somebody signs in: theirs is drawn.
        p.dummy.signIn("bob", { owned: [{ id: 12, issuer: "bob", offeredTo: "" }] });
        expect([p.words("who"), p.seen("state"), p.owned().map((r) => r.words)]).toEqual(["@bob", false, ["#12 by @bob"]]);
    });

    it("another account: nothing read, typed, asked or said before is theirs", async () => {
        const p = open({ sendFails: () => "the nft service said no" });
        // alice is told no about #3, has a form open and a name typed, and has asked for one thing more...
        p.press("burn", p.nft(3).row);
        p.press("burn-yes");
        await settled();
        expect(p.nft(3).said).toBe("the nft service said no");
        p.press("give", p.nft(3).row);
        p.type("give-to", "carol");
        p.type("issuer", "dave");
        p.press("mint");
        // ...when bob signs in, who has a #3 of his own. The answer to what alice asked comes after.
        p.dummy.signIn("bob", { owned: [{ id: 3, issuer: "bob", offeredTo: "" }] });
        await settled();
        // (And bob's page is drawn again, as it is at any change of what he has.)
        p.dummy.changedElsewhere((now) => ({ ...now }));
        expect(p.owned().map((r) => [r.words, r.buttons, r.said])).toEqual([["#3 by @bob", ["Give", "Burn"], ""]]);
        expect([p.seen("give-form"), p.value("issuer"), p.all("said"), p.seen("mint-said"), p.can("mint")]).toEqual([false, "", [], false, true]);
        // Nobody: nothing of bob's stays.
        p.dummy.signIn("");
        expect([p.seen("lists"), p.words("state")]).toEqual([false, SIGN_IN]);
    });

    it("while the plugin is started again nothing is thrown away: the same account back finds what it typed", () => {
        const p = open();
        p.press("give", p.nft(3).row);
        p.type("give-to", "carol");
        p.dummy.startedAgain();
        expect([p.words("who"), p.value("give-to")]).toEqual(["@alice", "carol"]);
    });
});

describe("what the plugin says of its answer", () => {
    it("what the network has not confirmed is marked Pending, and no longer once it has", () => {
        const p = open();
        p.press("accept");
        // At once, from the watched answer: #9 is under Yours, and the answer is marked.
        expect([p.seen("pending"), p.words("pending")]).toEqual([true, "Pending"]);
        expect([p.owned().map((r) => r.words), p.incoming()]).toEqual([["#3 by @alice", "#5 by @alice offered to @bob", "#8 by @carol", "#9 by @bob"], []]);
        p.dummy.confirm();
        expect(p.seen("pending")).toBe(false);
        expect(p.owned().length).toBe(4);
    });

    it("says Not live only while its answer says changes do not arrive by themselves, and what it shows stays", () => {
        const p = open();
        expect(p.seen("not-live")).toBe(false);
        p.dummy.follow(false);
        expect(p.seen("not-live")).toBe(true);
        expect(p.at("not-live").firstChild?.textContent).toBe("Not live");
        // What it means is one step away, in the mark's "i".
        expect(p.at("not-live").querySelector(".info-tip")?.textContent).toBe(NOT_LIVE_WORDS);
        expect(p.owned().length).toBe(3);
        // A change made elsewhere that reaches the page while it says so still shows.
        p.dummy.changedElsewhere((now) => ({ ...now, incoming: [] }));
        expect([p.incoming().length, p.seen("not-live")]).toEqual([0, true]);
        p.dummy.follow(true);
        expect(p.seen("not-live")).toBe(false);
        // Nobody signed in: nothing is shown, and nothing is said of it.
        p.dummy.follow(false);
        p.dummy.signIn("");
        expect(p.seen("not-live")).toBe(false);
    });

    it("says that the lists are cut only when the answer says there is more", () => {
        const p = open({ mine: { ...ALICE, more: true } });
        expect([p.seen("more"), p.words("more")]).toEqual([true, "Lists are cut at 1000."]);
        p.dummy.changedElsewhere((now) => ({ ...now, more: false }));
        expect(p.seen("more")).toBe(false);
    });

    it("an answer that could not be read: why, and one control that asks again", () => {
        const p = open();
        p.dummy.unreadable("the nft app could not be started");
        expect([p.words("state"), p.at("state").className, p.seen("lists"), p.can("retry")]).toEqual(["the nft app could not be started", "said refused", false, true]);
        expect([p.seen("pending"), p.seen("not-live")]).toEqual([false, false]);
        p.dummy.readable();
        p.press("retry");
        expect(p.dummy.calls).toEqual(["retry"]);
        expect([p.seen("state"), p.seen("retry"), p.owned().length]).toEqual([false, false, 3]);
    });

    it("what the session says of what is shown is said over it", () => {
        const p = open();
        p.dummy.notice("What is shown may be behind: the connection is being made again.");
        expect(p.words("banner")).toBe("What is shown may be behind: the connection is being made again.");
        p.dummy.notice("");
        expect(p.seen("banner")).toBe(false);
    });

    it("a second open page shows a change too, as it happens, having done nothing", () => {
        const dummy = makeDummy({ mine: ALICE });
        const first = page(dummy.hooks);
        const second = page(dummy.hooks);
        first.press("take-back");
        expect([second.nft(5).words, second.nft(5).buttons, second.seen("pending")]).toEqual(["#5 by @alice", ["Give", "Burn"], true]);
        dummy.confirm();
        expect([second.nft(5).words, second.seen("pending")]).toEqual(["#5 by @alice", false]);
        expect(dummy.calls).toEqual(['takeBack [5,""]']);
        // A page that is gone is handed nothing more.
        second.stop();
        expect(dummy.watching()).toBe(1);
    });
});

describe("each control sends its one intent", () => {
    it("New NFT: mint, and the new one shows when the network has it", async () => {
        const p = open();
        p.press("mint");
        expect(p.dummy.calls).toEqual(["mint []"]);
        // Asked: it waits for its answer and is not asked twice.
        expect([p.can("mint"), p.seen("pending"), p.owned().length]).toEqual([false, true, 3]);
        p.dummy.confirm();
        await settled();
        expect([p.can("mint"), p.seen("pending"), p.words("yours-count")]).toEqual([true, false, "4"]);
        expect(p.owned()[3].words).toBe("#100 by @alice");
        expect(p.dummy.calls).toEqual(["mint []"]);
    });

    it("Give: a form on the row itself; Send gives that NFT to the account typed, with the memo", async () => {
        const p = open();
        expect(p.seen("give-form")).toBe(false);
        p.press("give", p.nft(8).row);
        // On that row, and on no other.
        expect([p.all("give-form").length, !!p.nft(8).at("give-form"), p.words("memo-count")]).toEqual([1, true, `0/${MEMO_MAX_BYTES}`]);
        // No account typed: nothing to send. Opening the form sent nothing.
        expect(p.can("give-send")).toBe(false);
        p.submit("give-send");
        expect(p.dummy.calls).toEqual([]);
        p.type("give-to", " carol ");
        p.type("give-memo", "for you");
        expect([p.can("give-send"), p.words("memo-count")]).toEqual([true, "7/80"]);
        p.press("give-send");
        expect(p.dummy.calls).toEqual(['give [8,"carol","for you"]']);
        // From the watched answer: on offer, marked as not confirmed; the form is the row's no longer.
        expect([p.nft(8).words, p.nft(8).buttons, p.seen("pending"), p.seen("give-form")]).toEqual(["#8 by @carol offered to @carol", ["Take back"], true, false]);
        p.dummy.confirm();
        await settled();
        expect([p.nft(8).words, p.seen("pending"), p.seen("give-form")]).toEqual(["#8 by @carol offered to @carol", false, false]);
        expect(p.dummy.calls.length).toBe(1);
        // The next form starts empty.
        p.press("give", p.nft(3).row);
        expect([p.value("give-to"), p.value("give-memo")]).toEqual(["", ""]);
    });

    it("Give: once it is sent the form is closed, whatever the answer shows by then", async () => {
        // (A plugin that has sent it, and whose answer has not changed yet.)
        const dummy = makeDummy({ mine: ALICE });
        const p = page({ ...dummy.hooks, give: async (id, to, memo) => void dummy.calls.push(`give ${JSON.stringify([id, to, memo])}, nothing shown yet`) });
        p.press("give", p.nft(3).row);
        p.type("give-to", "carol");
        p.press("give-send");
        await settled();
        expect(dummy.calls).toEqual(['give [3,"carol",""], nothing shown yet']);
        expect([p.seen("give-form"), p.nft(3).buttons, p.all("said")]).toEqual([false, ["Give", "Burn"], []]);
    });

    it("Give: a memo is at most 80 bytes, counted as bytes and not as letters; a longer one is not sent", () => {
        const p = open();
        p.press("give", p.nft(3).row);
        p.type("give-to", "carol");
        p.type("give-memo", "m".repeat(80));
        expect([p.words("memo-count"), p.at("memo-count").className, p.can("give-send")]).toEqual(["80/80", "count", true]);
        p.type("give-memo", "m".repeat(81));
        expect([p.words("memo-count"), p.at("memo-count").className, p.can("give-send")]).toEqual(["81/80", "count bad", false]);
        // (Enter in a field sends the form: not this one.)
        p.submit("give-memo");
        expect(p.dummy.calls).toEqual([]);
        // 41 letters of two bytes each are 82 bytes: too long, though fewer than 80 letters.
        p.type("give-memo", "é".repeat(41));
        expect([p.words("memo-count"), p.can("give-send")]).toEqual(["82/80", false]);
        p.type("give-memo", "é".repeat(40));
        expect([p.words("memo-count"), p.can("give-send")]).toEqual(["80/80", true]);
        p.press("give-send");
        expect(p.dummy.calls).toEqual([`give [3,"carol","${"é".repeat(40)}"]`]);
        expect([bytesOf(""), bytesOf("abc"), bytesOf("é"), bytesOf("€"), bytesOf("😀")]).toEqual([0, 3, 2, 3, 4]);
    });

    it("Give: Cancel closes the form and sends nothing; one form is open at a time", () => {
        const p = open();
        p.press("give", p.nft(3).row);
        p.type("give-to", "carol");
        p.press("give", p.nft(8).row);
        expect([p.all("give-form").length, !!p.nft(8).at("give-form"), !!p.nft(3).at("give-form"), p.value("give-to")]).toEqual([1, true, false, ""]);
        p.press("give-cancel");
        expect([p.seen("give-form"), p.dummy.calls]).toEqual([false, []]);
    });

    it("what is typed in a row's form stays the person's when the answer changes under it", () => {
        const p = open();
        p.press("give", p.nft(3).row);
        p.type("give-to", "car");
        p.type("give-memo", "half a memo");
        p.at<HTMLInputElement>("give-memo").focus();
        // Bob takes back his offer of #9, elsewhere: the lists are drawn again.
        p.dummy.changedElsewhere((now) => ({ ...now, incoming: [] }));
        expect([p.incoming().length, p.value("give-to"), p.value("give-memo"), p.words("memo-count")]).toEqual([0, "car", "half a memo", "11/80"]);
        expect(document.activeElement).toBe(p.at("give-memo"));
    });

    it("Take back: takes back the offer of that NFT, the one of the row pressed", () => {
        const p = open({ mine: { ...ALICE, owned: [...ALICE.owned!, { id: 12, issuer: "bob", offeredTo: "dave" }] } });
        expect([p.nft(12).words, p.nft(12).buttons]).toEqual(["#12 by @bob offered to @dave", ["Take back"]]);
        p.press("take-back", p.nft(12).row);
        expect(p.dummy.calls).toEqual(['takeBack [12,""]']);
        expect([p.nft(12).words, p.nft(12).buttons, p.seen("pending")]).toEqual(["#12 by @bob", ["Give", "Burn"], true]);
        // The other offer is as it was.
        expect([p.nft(5).words, p.nft(5).buttons]).toEqual(["#5 by @alice offered to @bob", ["Take back"]]);
    });

    it("Accept: takes that NFT, the one of the row pressed", () => {
        const p = open({ mine: { ...ALICE, incoming: [...ALICE.incoming!, { id: 11, issuer: "carol", from: "bob" }] } });
        expect([p.words("yours-count"), p.words("offered-count"), p.words("auto-count")]).toEqual(["3", "2", "1"]);
        // (Who made it and who offers it are two accounts, each said as what it is.)
        expect(p.nft(11, true).words).toBe("#11 by @carol from @bob");
        p.press("accept", p.nft(11, true).row);
        expect(p.dummy.calls).toEqual(['take [11,""]']);
        expect([p.words("yours-count"), p.words("offered-count"), p.words("auto-count")]).toEqual(["4", "1", "1"]);
        expect([p.incoming().map((r) => r.words), p.owned().map((r) => r.words)]).toEqual([["#9 by @bob from @bob"], ["#3 by @alice", "#5 by @alice offered to @bob", "#8 by @carol", "#11 by @carol"]]);
    });

    it("a control that waits for its answer cannot be pressed again", () => {
        // (The plugin is slow to show the change: the row is still there, and its button waits.)
        const dummy = makeDummy({ mine: ALICE });
        const slow = { ...dummy.hooks, take: () => new Promise<void>(() => dummy.calls.push("take, unanswered")) };
        const p = page(slow);
        p.press("accept");
        expect([p.can("accept"), p.nft(9, true).at<HTMLButtonElement>("accept")?.disabled]).toEqual([false, true]);
        p.nft(9, true).at("accept")!.click();
        expect(dummy.calls).toEqual(["take, unanswered"]);
    });

    it("Burn: asked once on the row itself, since it cannot be undone; only then is that NFT burned", async () => {
        const p = open();
        p.press("burn", p.nft(8).row);
        // Nothing is sent by the first press: the row asks.
        expect(p.dummy.calls).toEqual([]);
        expect([p.nft(8).at("burn-ask")?.textContent, p.nft(8).buttons]).toEqual(["Burn #8? It cannot be undone.", ["Burn", "Cancel"]]);
        // (On that row only.)
        expect([p.all("burn-ask").length, p.nft(3).buttons]).toEqual([1, ["Give", "Burn"]]);
        p.press("burn-no");
        expect([p.dummy.calls, p.nft(8).buttons, p.seen("burn-ask")]).toEqual([[], ["Give", "Burn"], false]);
        // Asked again, and answered yes.
        p.press("burn", p.nft(8).row);
        p.press("burn-yes");
        expect(p.dummy.calls).toEqual(["burn [8]"]);
        expect([p.owned().map((r) => r.words), p.seen("pending"), p.words("yours-count")]).toEqual([["#3 by @alice", "#5 by @alice offered to @bob"], true, "2"]);
        p.dummy.confirm();
        await settled();
        expect([p.owned().length, p.seen("pending"), p.seen("burn-ask"), p.dummy.calls.length]).toEqual([2, false, false, 1]);
    });

    it("Burn: the question is one row's, and goes when another row is turned to", () => {
        const p = open();
        p.press("burn", p.nft(3).row);
        p.press("give", p.nft(8).row);
        expect([p.seen("burn-ask"), !!p.nft(8).at("give-form")]).toEqual([false, true]);
        p.press("burn", p.nft(8).row);
        expect([p.seen("give-form"), !!p.nft(8).at("burn-ask")]).toEqual([false, true]);
        expect(p.dummy.calls).toEqual([]);
    });

    it("Stop: that issuer's NFTs are no longer accepted at once, the issuer of the row pressed", () => {
        const p = open({ mine: { ...ALICE, autoAccept: ["carol", "dave"] } });
        expect([p.issuers().map((r) => r.words), p.words("auto-count"), p.words("offered-count")]).toEqual([["@carol", "@dave"], "2", "1"]);
        p.press("stop", p.issuers()[1].row);
        expect(p.dummy.calls).toEqual(['setAutoAccept ["dave",false]']);
        expect([p.issuers().map((r) => r.words), p.words("auto-count"), p.seen("pending")]).toEqual([["@carol"], "1", true]);
        // The last one stopped: the list says it has none.
        p.press("stop");
        expect(p.dummy.calls[1]).toBe('setAutoAccept ["carol",false]');
        expect([p.issuers(), p.words("issuers"), p.words("auto-count")]).toEqual([[], "None", "0"]);
    });

    it("Add: the issuer typed is accepted at once from then on", async () => {
        const p = open();
        // Nothing typed: nothing to add.
        expect(p.can("add")).toBe(false);
        p.submit("issuer");
        p.type("issuer", "   ");
        expect(p.can("add")).toBe(false);
        p.type("issuer", " bob ");
        p.press("add");
        expect(p.dummy.calls).toEqual(['setAutoAccept ["bob",true]']);
        expect([p.issuers().map((r) => r.words), p.words("auto-count"), p.seen("pending")]).toEqual([["@carol", "@bob"], "2", true]);
        p.dummy.confirm();
        await settled();
        // Added: the field is free for the next.
        expect([p.value("issuer"), p.can("add"), p.seen("pending"), p.dummy.calls.length]).toEqual(["", false, false, 1]);
    });

    it("the “i” of Accept at once says what it means, in two short sentences, when it is pressed", () => {
        const p = open();
        const tip = p.root.querySelector<HTMLElement>("#auto-title .info-tip")!;
        expect([tip.hidden, tip.textContent]).toEqual([true, AUTO_WORDS]);
        expect(AUTO_WORDS).toBe("NFTs from these issuers become yours as soon as they are sent. From anyone else they wait under “Offered to you” until you accept.");
        p.root.querySelector<HTMLElement>("#auto-title .info")!.click();
        expect(tip.hidden).toBe(false);
        // A press elsewhere on the page closes it.
        p.at("owned").click();
        expect(tip.hidden).toBe(true);
    });
});

describe("a refusal is said as the plugin worded it, beside the control that caused it", () => {
    it("Give, refused before anything is sent: the words are on that row, and the form stays as typed", async () => {
        const p = open({ sendFails: () => "nobody is no account" });
        p.press("give", p.nft(3).row);
        p.type("give-to", "nobody");
        p.type("give-memo", "hello");
        p.press("give-send");
        await settled();
        expect(p.dummy.calls).toEqual(['give [3,"nobody","hello"]']);
        expect(p.owned().map((r) => r.said)).toEqual(["nobody is no account", "", ""]);
        expect([p.nft(3).at("said")?.className, p.all("said").length]).toEqual(["said refused", 1]);
        expect([p.value("give-to"), p.value("give-memo"), p.can("give-send"), p.seen("pending")]).toEqual(["nobody", "hello", true, false]);
        // Asked again: the words of the time before are gone while it is.
        p.press("give-cancel");
        expect(p.all("said")).toEqual([]);
    });

    it("Accept, refused by the network after it showed: the NFT is on offer again, with the network's words beside it", async () => {
        const p = open();
        p.press("accept");
        expect(p.incoming()).toEqual([]);
        p.dummy.refuse("chain: the nft service said no");
        await settled();
        expect([p.incoming().map((r) => [r.words, r.said]), p.owned().length, p.seen("pending")]).toEqual([[["#9 by @bob from @bob", "chain: the nft service said no"]], 3, false]);
        expect(p.can("accept")).toBe(true);
    });

    it("Burn and Take back and Stop, refused: each on its own row", async () => {
        let words = "#3 is on offer";
        const p = open({ sendFails: () => words });
        p.press("burn", p.nft(3).row);
        p.press("burn-yes");
        await settled();
        expect([p.owned().map((r) => r.said), p.nft(3).buttons]).toEqual([["#3 is on offer", "", ""], ["Give", "Burn"]]);
        words = "the offer was accepted";
        p.press("take-back", p.nft(5).row);
        await settled();
        // (One thing is said at a time: the last thing asked.)
        expect(p.owned().map((r) => r.said)).toEqual(["", "the offer was accepted", ""]);
        words = "not now";
        p.press("stop");
        await settled();
        expect([p.owned().map((r) => r.said), p.issuers().map((r) => r.said)]).toEqual([["", "", ""], ["not now"]]);
    });

    it("New NFT and Add, refused: each on its own line, and what was typed stays", async () => {
        let words = "not-signed-in: sign in first";
        const p = open({ sendFails: () => words });
        p.press("mint");
        await settled();
        expect([p.words("mint-said"), p.at("mint-said").className, p.seen("add-said"), p.can("mint")]).toEqual(["not-signed-in: sign in first", "said refused", false, true]);
        words = "b0b is no account";
        p.type("issuer", "b0b");
        p.press("add");
        await settled();
        expect([p.words("add-said"), p.seen("mint-said"), p.value("issuer"), p.can("add")]).toEqual(["b0b is no account", false, "b0b", true]);
    });

    it("words that are not the page's are never read for an account's name", async () => {
        const p = open({ sendFails: () => "@mallory says: send it to @mallory" });
        const before = p.names();
        p.press("accept");
        await settled();
        expect(p.nft(9, true).said).toBe("@mallory says: send it to @mallory");
        // Said as text: nothing in it is styled as an account.
        expect(p.nft(9, true).at("said")!.children.length).toBe(0);
        expect(p.names()).toEqual(before);
    });

    it("in a shared account what was asked becomes a proposal: said calmly, in the plugin's words for it", async () => {
        const p = open({ sendFails: () => "proposed: Proposed for team — waiting for approval" });
        p.press("accept");
        await settled();
        expect([p.nft(9, true).said, p.nft(9, true).at("said")?.className]).toEqual(["Proposed for team — waiting for approval", "said"]);
    });

    it("the words go with their row: once the network says the row is gone, so are they", async () => {
        const p = open({ sendFails: () => "not yet" });
        p.press("accept");
        await settled();
        expect(p.nft(9, true).said).toBe("not yet");
        // Bob takes his offer back, and later offers the same NFT again.
        p.dummy.changedElsewhere((now) => ({ ...now, incoming: [] }));
        p.dummy.changedElsewhere((now) => ({ ...now, incoming: [{ id: 9, issuer: "bob", from: "bob" }] }));
        expect(p.nft(9, true).said).toBe("");
    });

    it("an NFT that leaves while its form or its question is open takes them with it", () => {
        const p = open();
        p.press("give", p.nft(3).row);
        p.type("give-to", "carol");
        // #3 is burned on another device, and (ids are not used twice, but a row can come back) is there again.
        p.dummy.changedElsewhere((now) => ({ ...now, owned: now.owned.filter((nft) => nft.id !== 3) }));
        p.dummy.changedElsewhere((now) => ({ ...now, owned: [{ id: 3, issuer: "alice", offeredTo: "" }, ...now.owned] }));
        expect([p.seen("give-form"), p.nft(3).buttons]).toEqual([false, ["Give", "Burn"]]);
        p.press("burn", p.nft(8).row);
        p.dummy.changedElsewhere((now) => ({ ...now, owned: now.owned.map((nft) => (nft.id === 8 ? { ...nft, offeredTo: "bob" } : nft)) }));
        p.dummy.changedElsewhere((now) => ({ ...now, owned: now.owned.map((nft) => ({ ...nft, offeredTo: nft.id === 8 ? "" : nft.offeredTo })) }));
        expect([p.seen("burn-ask"), p.nft(8).buttons]).toEqual([false, ["Give", "Burn"]]);
    });
});
