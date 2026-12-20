// The page as it is drawn (happy-dom), from the bytes the plugin's own tests
// wrote: what it shows of each answer, what a press becomes as a call of the
// plugin, and when it asks about a later time. No browser, no plugin, no node.
import fs from "node:fs";
import path from "node:path";
import { beforeEach, describe, expect, it } from "vitest";

import { btcQuoteQuery } from "./generated/btcQuote.pql";
import { dueQuery } from "./generated/due.pql";
import { publicQuery } from "./generated/public.pql";
import { NOT_FOLLOWED, NOT_STARTED, SIGN_IN, SIGN_IN_ACCEPT, SIGN_IN_SUPPLY } from "./model";
import { mount } from "./page";
import { fixture, hex, stub } from "./testing";

const BODY = /<body>([\s\S]*)<script type="module"/.exec(fs.readFileSync(path.resolve(__dirname, "../index.html"), "utf8"))![1];

const settled = () => new Promise((done) => setTimeout(done, 0));

/** The page, opened at `place` by `user` at the time 12,350, with the plugin played. */
const open = async (place = "", user = "alice") => {
    document.body.innerHTML = BODY;
    window.location.hash = place;
    // (The document tells of the new place a moment later: before the page is there to hear it.)
    await settled();
    const played = stub(user);
    const clock = { now: 12350, tick: () => undefined as void };
    const { go, unmount } = mount(document, {
        plugin: played.plugin,
        now: () => clock.now,
        every: (_ms, work) => {
            clock.tick = work;
            return () => undefined;
        },
    });
    const page = Object.assign(played, {
        unmount,
        /** The page's clock says `now`. */
        at: (now: number) => {
            clock.now = now;
            clock.tick();
        },
        /** Every query's first answer, as recorded. */
        answered: () => {
            played.say("public");
            played.say("due");
            if (user) played.say("mine");
            played.say("days");
            played.say("pools");
        },
        go: async (to: string) => {
            window.location.hash = to;
            await settled();
        },
        /** The dock names a place of the page. */
        route: go,
    });
    return page;
};
const tidy = (text: string | null) => (text ?? "").replace(/\s+/g, " ").trim();
const text = (selector: string) => [...document.querySelectorAll(selector)].map((node) => tidy(node.textContent));
/** A table's rows, each as its cells' text. */
const rows = (selector: string) => [...document.querySelectorAll(`${selector} tbody tr`)].map((row) => [...row.children].map((cell) => tidy(cell.textContent)));
const button = (words: string, within: ParentNode = document) => {
    const found = [...within.querySelectorAll("button")].filter((b) => tidy(b.textContent) === words);
    if (found.length !== 1) throw new Error(`${found.length} buttons say "${words}"`);
    return found[0] as HTMLButtonElement;
};
const type = (words: string) => {
    const input = document.getElementById("pay-amount") as HTMLInputElement;
    input.value = words;
    input.dispatchEvent(new Event("input"));
};
let page: Awaited<ReturnType<typeof open>> | undefined;
beforeEach(() => {
    page?.unmount();
    page = undefined;
});

describe("Auctions", () => {
    // THE FAULTS THIS CATCHES: a figure of the page's own making where the plugin's stands; a pool at one psi a
    // bond still offered; the person's own part left out of its pool.
    it("shows the open closing's pools, the day's btc pool and the person's part of each", async () => {
        page = await open();
        page.answered();
        expect(text(".eyebrow")[0]).toContain("Bond pools close · closing 3");
        expect(text(".hero-figure")).toEqual(["in 10m 50s"]);
        expect(rows("table.markets")).toEqual([
            // (The yield is the plugin's figure, written as a percentage: on the played calendar a moon is 1,000 seconds.)
            ["1 moonmatures 1970-01-01 03:53 UTC", "1,000.0000", "250.0000of 1,000.0000", "0.2500", "≥1,000,000.00%", "nothing", "Pay in"],
            ["3 moonsmatures 1970-01-01 04:26 UTC", "1,000.0000", "0.0000of 1,000.0000", "none yet", "–", "nothing", "Pay in"],
            ["6 moonsmatures 1970-01-01 05:16 UTC", "1,000.0000", "0.0000of 1,000.0000", "none yet", "–", "nothing", "Pay in"],
            ["12 moonsmatures 1970-01-01 06:56 UTC", "1,000.0000", "400.0000of 1,000.0000", "0.4000", "≥1,000,000.00%", "100.0000≈ 250.0000 bonds", "Pay in"],
            ["24 moonsmatures 1970-01-01 10:16 UTC", "1,000.0000", "0.0000of 1,000.0000", "none yet", "–", "nothing", "Pay in"],
            ["60 moonsmatures 1970-01-01 20:16 UTC", "1,000.0000", "999.9000of 1,000.0000", "0.9999", "5.40%", "nothing", "Pay in"],
            ["120 moonsmatures 1970-01-02 12:56 UTC", "1,000.0000", "1,000.0000full", "1.0000", "0.00%", "nothing", "Full"],
        ]);
        // (Nothing rolled over into any of them.)
        expect(document.querySelector(".rolled")).toBeNull();
        expect(button("Full").disabled).toBe(true);
        expect(text(".pool .fact")).toEqual(["Closesin 50s1970-01-01 03:26 UTC", "For sale700.0000 psi", "In the pool0.00004000 btc", "Price now0.00000005 btca psi"]);
        expect(text(".pool .yours")).toEqual(["Yours: 0.00001000 btc ≈ 175.0000 psi"]);
        // The 30 days as columns: one a day, the three that took a payment drawn.
        expect(document.querySelectorAll(".chart path.bar").length).toBe(30);
        expect([...document.querySelectorAll(".chart path.bar")].filter((bar) => bar.getAttribute("d")).length).toBe(3);
        expect(text("#who")).toEqual(["@alice"]);
        expect(text("#standing")).toEqual([""]);
    });

    // THE FAULTS THIS CATCHES: what a pool has for sale said as one closing's where earlier closings sold none of
    // its term; what rolled over not said, or said where nothing did; the pool's room measured against one
    // closing's bonds; the day's psi said without what rolled over.
    it("says what each pool has for sale with what rolled over into it", async () => {
        page = await open();
        page.say("public", "public.rolled");
        const shown = rows("table.markets").map((row) => row.slice(0, 3));
        expect(shown).toEqual([
            ["1 moonmatures 1970-01-01 03:53 UTC", "1,000.0000", "250.0000of 1,000.0000"],
            ["3 moonsmatures 1970-01-01 04:26 UTC", "3,000.00002,000.0000 rolled over", "0.0000of 3,000.0000"],
            ["6 moonsmatures 1970-01-01 05:16 UTC", "4,000.00003,000.0000 rolled over", "0.0000of 4,000.0000"],
            ["12 moonsmatures 1970-01-01 06:56 UTC", "1,000.0000", "0.0000of 1,000.0000"],
            ["24 moonsmatures 1970-01-01 10:16 UTC", "1,000.0000", "0.0000of 1,000.0000"],
            ["60 moonsmatures 1970-01-01 20:16 UTC", "1,000.0000", "0.0000of 1,000.0000"],
            ["120 moonsmatures 1970-01-02 12:56 UTC", "1,000.0000", "0.0000of 1,000.0000"],
        ]);
        expect(text(".pool .fact")[1]).toBe("For sale2,100.0000 psi1,400.0000 rolled over");
    });

    // THE FAULTS THIS CATCHES (the owner's pool, 2026-12-19: 10 psi alone in a pool of 260,000 bonds read "Price
    // 0.0000, Yield a year –"): a price that is something and under the token's smallest unit written as nothing;
    // the cheapest pool, which earns the most, shown with no yield; the most that is said of a yield written as
    // if it were the yield. Which case a figure is, is the plugin's word; the page writes it.
    it("says a price under the smallest unit as less than it, and the most that is said of a yield as at least that", async () => {
        page = await open();
        page.say("public", "public.small");
        page.say("due");
        page.say("mine");
        page.say("days", "days.small");
        page.say("pools", "pools.small");
        const first = rows("table.markets")[0];
        expect(first.slice(1, 5)).toEqual(["260,000.0000259,000.0000 rolled over", "10.0000of 260,000.0000", "<0.0001", "≥1,000,000.00%"]);
        // (A pool nobody paid into has no price, which is not a small one.)
        expect(rows("table.markets")[1].slice(3, 5)).toEqual(["none yet", "–"]);
        // 3 of btc's smallest unit for 70,000 psi.
        expect(text(".pool .fact")[3]).toBe("Price now<0.00000001 btca psi");
        // 5 psi more: still under the unit, and what it buys is the plugin's figure.
        button("Pay in", document.querySelectorAll("table.markets tbody tr")[0]).click();
        type("5");
        page.say("quote.small");
        expect(text(".estimate")).toEqual(["As the pool stands: ≈ 86,666.6666 bonds at <0.0001 psi a bond, at least 1,000,000.00% a year."]);
        button("Close").click();
        button("Pay in btc").click();
        type("0.00000002");
        page.say("btcQuote.small");
        expect(text(".estimate")).toEqual(["As the pool stands: ≈ 28,000.0000 psi at <0.00000001 btc a psi."]);
        // History: the pool that sold as cheaply at the closing before, and yesterday's btc.
        await page.go("#history");
        const tables = [...document.querySelectorAll("table.rtable")];
        const cells = (table: Element) => [...table.querySelectorAll("tbody tr")].map((row) => [...row.children].map((cell) => tidy(cell.textContent)));
        expect(cells(tables[0])[0].slice(0, 2)).toEqual(["1970-01-01 03:20 UTC", "<0.0001≥1,000,000.00% a year"]);
        expect(cells(tables[1]).map((row) => row[3])).toEqual(["<0.00000001", "<0.00000001"]);
        // The chart's own words for that closing say the same (its point is drawn at the foot, where such a price is).
        (document.querySelector("#prices .chart") as HTMLElement).dispatchEvent(new FocusEvent("focus"));
        const tip = [...document.querySelectorAll("#prices .tip > *")].map((row) => tidy([...row.children].map((part) => part.textContent).join(" ") || row.textContent));
        expect(tip.slice(1, 3)).toEqual(["<0.0001 psi a bond of 1 moon", "at least 1,000,000.00% a year"]);
    });

    // THE FAULTS THIS CATCHES: the moon drawn from the network's own period (it would differ with every closing
    // and every opening of the page, and race on a test network); a test network's calendar taken for the moon's
    // (the owner, 2026-12-19, read "in 4m 17s" beside the real moon over a small grey line: "test mode?").
    it("draws the moon of the clock alone, and says where the closings are not the moon's", async () => {
        page = await open();
        page.answered();
        const moon = () => document.querySelector(".moon .moon-dark")!.getAttribute("d");
        const first = moon();
        // The closing after is asked about and answered while the clock stands: the moon is the same.
        page.say("public", "public.later");
        expect(text(".eyebrow")[0]).toContain("closing 4");
        expect(moon()).toBe(first);
        // (The played chain closes every 1,000 seconds and its day is 100: said first in the hero, as a badge, a
        // short sentence, and an "i" with the rest and the way to the write-up.)
        expect(document.querySelector(".hero > div")!.firstElementChild!.id).toBe("test-calendar");
        expect(text("#test-calendar .badge")).toEqual(["Test calendar"]);
        expect(text("#test-calendar .words")).toEqual(["a closing every 16.67 minutes, not at the full moon"]);
        expect(text("#test-calendar .info-box span")).toEqual(["A real network closes its bond pools at each full moon. This one was started with a calendar of its own, for testing. A day here is 100 seconds."]);
        expect(document.querySelector("#test-calendar .info-tip a")!.getAttribute("href")).toBe("#how/auctions");
    });

    // THE FAULTS THIS CATCHES: a payment sent with another amount or term than the button said; something that
    // is no amount sent; the panel left open, or the page reading again, after it was sent.
    it("pays what the button says into the pool it was opened on", async () => {
        page = await open();
        page.answered();
        const asked = page.opened.length;
        button("Pay in", document.querySelectorAll("table.markets tbody tr")[0]).click();
        expect(text(".panel label")).toEqual(["psi into the 1 moon pool"]);
        expect(document.activeElement?.id).toBe("pay-amount");
        expect(button("Pay in", document.querySelector(".panel")!).disabled).toBe(true);
        type("2.50001");
        expect(text(".estimate")).toEqual(["An amount of psi, to 4 decimal places at most."]);
        expect(button("Pay in", document.querySelector(".panel")!).disabled).toBe(true);
        type("25");
        button("Pay 25.0000 psi").click();
        expect(page.calls).toEqual([{ method: "bid", args: { term: 1, amount: 250000 } }]);
        // While it is on its way nothing else can be pressed, and what the plugin says meanwhile is drawn.
        expect([...document.querySelectorAll("button.primary")].every((b) => (b as HTMLButtonElement).disabled)).toBe(true);
        page.say("public", "public.paid", { pending: true });
        page.say("mine", "mine.paid", { pending: true });
        expect(rows("table.markets")[0].slice(2, 6)).toEqual(["275.0000of 1,000.0000", "0.2750", "≥1,000,000.00%", "25.0000≈ 90.9090 bonds"]);
        expect(text("#pending")).toEqual(["Sent. Not yet confirmed by the chain."]);
        await settled();
        expect(text("#said")).toEqual(["Paid in."]);
        expect(document.querySelector(".panel")).toBeNull();
        // Nothing was read again: the answers came by themselves. The one question more was what the 25 typed
        // would buy, and it is let go with the panel.
        expect(page.opened.length).toBe(asked + 1);
        expect([hex(page.opened[asked].query), page.opened[asked].stopped]).toEqual([hex(fixture("quote.request")), true]);
    });

    // THE FAULTS THIS CATCHES: a figure of the page's own making beside the amount; the answer to another amount
    // left standing beside what is typed now; a payment the pool has no room for offered; what is being typed
    // lost when the answer comes; the question left open once the panel is gone.
    it("says what the amount typed would buy as the plugin answers it, and again when the pool is paid into", async () => {
        page = await open();
        page.answered();
        const asked = page.opened.length;
        button("Pay in", document.querySelectorAll("table.markets tbody tr")[0]).click();
        // Nothing typed, and something that is no amount: nothing is asked.
        type("2.50001");
        expect(page.opened.length).toBe(asked);
        // 25 psi into the pool of 1 moon at the time the page means: the question the plugin's tests made.
        type("25");
        const first = page.of("quote");
        expect([page.opened.length, text(".estimate"), button("Pay 25.0000 psi").disabled]).toEqual([asked + 1, [""], false]);
        page.say("quote");
        expect(text(".estimate")).toEqual(["As the pool stands: ≈ 90.9090 bonds at 0.2750 psi a bond, at least 1,000,000.00% a year."]);
        // Somebody pays into the pool meanwhile: the plugin answers again, and the line says it. What is being
        // typed stays as it is, with the cursor in it.
        page.say("quote", "quote.paid", { pending: true });
        expect(text(".estimate")).toEqual(["As the pool stands: ≈ 83.3333 bonds at 0.3000 psi a bond, at least 1,000,000.00% a year."]);
        expect([document.activeElement?.id, (document.getElementById("pay-amount") as HTMLInputElement).value]).toEqual(["pay-amount", "25"]);
        // The page is drawn again, later by its clock (the pools changed): the line stands, and it is the same question.
        page.at(12360);
        page.say("public", "public.paid", { pending: true });
        expect(text(".estimate")).toEqual(["As the pool stands: ≈ 83.3333 bonds at 0.3000 psi a bond, at least 1,000,000.00% a year."]);
        expect([first.stopped, page.opened.length]).toEqual([false, asked + 1]);

        // Another amount is another question: the first is let go, and its answer does not stand beside this one.
        type("750.0001");
        expect([first.stopped, page.opened.length, text(".estimate")]).toEqual([true, asked + 2, [""]]);
        first.onItem({ block: 41, pending: false, followed: true, answer: fixture("quote.answer") });
        expect(text(".estimate")).toEqual([""]);
        // More than the pool has room for: the plugin says so, and it cannot be sent.
        page.say("quote.much");
        expect(text(".estimate")).toEqual(["The pool has room for 750.0000 psi."]);
        expect(button("Pay 750.0001 psi").disabled).toBe(true);
        button("Pay 750.0001 psi").click();
        expect(page.calls).toEqual([]);

        // No amount: no question. The same amount again: asked anew, and nothing said until it is answered.
        const much = page.of("quote.much");
        type("");
        expect([much.stopped, page.opened.length, text(".estimate")]).toEqual([true, asked + 2, [""]]);
        type("25");
        expect([page.opened.length, text(".estimate"), button("Pay 25.0000 psi").disabled]).toEqual([asked + 3, [""], false]);
        // The panel is closed: the question is let go.
        const last = page.of("quote");
        button("Close").click();
        expect([last.stopped, page.opened.length]).toEqual([true, asked + 3]);
    });

    // THE FAULTS THIS CATCHES: the amount asked of another pool than the one whose panel is open; the bonds worked
    // out by the page from the price (33.3333 over 0.4333 is 76.9289) where the plugin says them.
    it("asks of the pool whose panel is open, and says the bonds as the plugin says them", async () => {
        page = await open();
        page.answered();
        button("Pay in", document.querySelectorAll("table.markets tbody tr")[3]).click();
        type("33.3333");
        page.say("quote.odd");
        expect(text(".estimate")).toEqual(["As the pool stands: ≈ 76.9230 bonds at 0.4333 psi a bond, at least 1,000,000.00% a year."]);
    });

    // THE FAULT THIS CATCHES: the btc panel saying what psi would buy, or the bond pool's figures.
    it("says what btc typed would buy in the day's pool", async () => {
        page = await open();
        page.answered();
        button("Pay in btc").click();
        type("0.004");
        page.say("btcQuote");
        expect(text(".estimate")).toEqual(["As the pool stands: ≈ 693.0693 psi at 0.00000577 btc a psi."]);
        expect(button("Pay 0.00400000 btc").disabled).toBe(false);
        // Another section: the panel is not shown, and its question is let go.
        const quote = page.of("btcQuote");
        page.route("#budget");
        expect(quote.stopped).toBe(true);
    });

    // THE FAULT THIS CATCHES: a payment sent to another pool than the one whose panel it was typed in.
    it("pays into the pool of the row that was opened, whichever it is", async () => {
        page = await open();
        page.answered();
        button("Pay in", document.querySelectorAll("table.markets tbody tr")[3]).click();
        expect(text(".panel label")).toEqual(["psi into the 12 moons pool"]);
        type("3");
        button("Pay 3.0000 psi").click();
        expect(page.calls).toEqual([{ method: "bid", args: { term: 12, amount: 30000 } }]);
    });

    it("pays btc into the day's pool, and says the plugin's refusal as it is", async () => {
        page = await open();
        page.answered();
        page.answer = async () => {
            throw new Error("needs-user: tokens 1f: psi is asking tokens for something of yours");
        };
        button("Pay in btc").click();
        type("0.004");
        button("Pay 0.00400000 btc").click();
        expect(page.calls).toEqual([{ method: "bid_btc", args: { amount: 400000 } }]);
        await settled();
        expect(text("#said")).toEqual(["psi is asking tokens for something of yours"]);
        expect(document.getElementById("said")!.className).toBe("said refused");
        // What was typed is still there to send again.
        expect((document.getElementById("pay-amount") as HTMLInputElement).value).toBe("0.004");
    });
});

describe("the clock", () => {
    // THE FAULTS THIS CATCHES: the page counting on to a closing that is over; the question asked at every tick
    // while its answer is on its way; the plugin asked because time passed while no events arrive.
    it("counts down in place, and asks about the time it is once the day or the closing is over", async () => {
        page = await open();
        page.answered();
        const asked = page.opened.length;
        page.at(12360);
        expect(text(".hero-figure")).toEqual(["in 10m 40s"]);
        expect(page.opened.length).toBe(asked);
        // What the lines are due is asked about anew as time passes, while the chain's events arrive.
        const first = page.of("due");
        page.at(12364);
        expect(page.opened.length).toBe(asked);
        page.at(12365);
        expect([page.opened.length, first.stopped]).toEqual([asked + 1, true]);
        expect(hex(page.opened[asked].query)).toBe(hex(dueQuery.request({ now: 12365 })));
        // The day is over at 12,400: one question about the time it is, and none while its answer is on its way.
        page.at(12399);
        const before = page.opened.length;
        const old = page.of("public");
        page.at(12400);
        page.at(12401);
        expect([page.opened.length - before, old.stopped]).toEqual([1, true]);
        expect(hex(page.opened[before].query)).toBe(hex(publicQuery.request({ now: 12400 })));
        // The closing is over after 13,000 (a payment at that second is still for it): the question the plugin's tests made.
        page.at(13000);
        const at13000 = page.opened.filter((o) => !o.stopped).length;
        page.at(13001);
        expect(page.opened.filter((o) => !o.stopped).length).toBe(at13000);
        expect(page.of("public.later").stopped).toBe(false);
        page.say("public.later");
        expect(text(".eyebrow")[0]).toContain("closing 4");
    });

    // THE FAULT THIS CATCHES: an amount in an open panel still priced by the closing that is over.
    it("asks what the amount typed would buy of the closing that is open once the one before is over", async () => {
        page = await open();
        page.answered();
        button("Pay in", document.querySelectorAll("table.markets tbody tr")[0]).click();
        type("25");
        const first = page.of("quote");
        page.say("quote");
        page.at(13001);
        // (The page means the later time once it has asked what is open then: the amount is asked of it with that
        // answer. What was said of the closing before does not stand in the row of this one.)
        page.say("public.later");
        expect([first.stopped, page.of("quote.later").stopped, text(".estimate")]).toEqual([true, false, [""]]);
        expect((document.getElementById("pay-amount") as HTMLInputElement).value).toBe("25");
        // Nobody has paid into the fourth closing's pool: the 25 psi buy all its bonds.
        page.say("quote.later");
        expect(text(".estimate")).toEqual(["As the pool stands: ≈ 1,000.0000 bonds at 0.0250 psi a bond, at least 1,000,000.00% a year."]);
    });

    // THE FAULT THIS CATCHES: btc in an open panel still priced by the day that is over.
    it("asks what the btc typed would buy of the day that is open once the one before is over", async () => {
        page = await open();
        page.answered();
        button("Pay in btc").click();
        type("0.004");
        const first = page.of("btcQuote");
        page.say("btcQuote");
        expect(text(".estimate")).toEqual(["As the pool stands: ≈ 693.0693 psi at 0.00000577 btc a psi."]);
        page.at(13001);
        page.say("public.later");
        const standing = page.opened.filter((o) => !o.stopped).map((o) => hex(o.query));
        expect([first.stopped, standing.includes(hex(btcQuoteQuery.request({ now: 13001, amount: 400000n }))), text(".estimate")]).toEqual([true, true, [""]]);
    });

    it("does not ask what the lines are due as time passes while the node sends no events", async () => {
        page = await open();
        page.say("public", "public", { followed: false });
        page.say("due", "due", { followed: false });
        const asked = page.opened.length;
        page.at(12390);
        expect(page.opened.length).toBe(asked);
        expect(text("#standing .notice")).toEqual([NOT_FOLLOWED]);
    });
});

describe("Yours", () => {
    // THE FAULTS THIS CATCHES: a press the clock does not allow yet; a claim or a redemption sent for another
    // pool, bond or amount than its row.
    it("shows what is the person's own, with the press the clock allows for each", async () => {
        page = await open("#yours");
        page.answered();
        const [bonds, pools, held] = ["Bond", "Pool", "Token"].map((first) => [...document.querySelectorAll("table.rtable")].find((t) => tidy(t.querySelector("th")!.textContent) === first)!);
        expect([...bonds.querySelectorAll("tbody tr")].map((row) => [...row.children].map((cell) => tidy(cell.textContent)))).toEqual([
            ["b7001010320", "1970-01-01 03:20 UTC✓ Matured", "20.0000", "Redeem for 20.0000 psiTake out"],
            ["b7001010336", "1970-01-01 03:36 UTCin 10m 50s", "30.0000", "Take out"],
        ]);
        expect([...pools.querySelectorAll("tbody tr")].map((row) => [...row.children].map((cell) => tidy(cell.textContent)))).toEqual([
            ["1 moonclosed 1970-01-01 03:03 UTC", "20.0000 psi", "100.0000 bonds✓ Matured", "Redeem for 100.0000 psiTake the bonds"],
            ["1 moonclosed 1970-01-01 03:20 UTC", "50.0000 psi", "100.0000 bondsmature 1970-01-01 03:36 UTC", "Take the bonds"],
            ["12 moonscloses in 10m 50s", "100.0000 psi", "≈ 250.0000 bondsmature 1970-01-01 06:56 UTC", "not yet"],
            ["btc poolended 1970-01-01 03:25 UTC", "0.00001500 btc", "350.0000 psi", "Take the psi"],
            ["btc poolends in 50s", "0.00001000 btc", "≈ 175.0000 psi", "not yet"],
        ]);
        expect([...held.querySelectorAll("tbody tr")].map((row) => [...row.children].map((cell) => tidy(cell.textContent)))).toEqual([
            ["psi", "5.0000", "Take out"],
            ["btc", "0.02000000", "Take out"],
        ]);
        // (The "i" beside each heading: where a redeemed bond's psi goes, and what is kept at psi.)
        expect(text("h2 .info-box span")).toEqual([
            "A bond is a token named for the day it matures. From that day it is redeemed for one psi, sent to your own balance. If your Wallet asks before it lets psi in, the psi waits there until you accept it.",
            "A payment stays in its pool until the pool closes. Then you take its bonds, or, once they have matured, their psi.",
            "Bonds you took and a day's psi are kept for you at psi until you take them out to your own balance. A redeemed bond's psi is not kept here: it is sent to your balance.",
        ]);
        // (A redeemed bond's psi is sent to the person's own balance, where the Wallet lets it land or has it wait:
        // what is said is true of both, and never that it is held at psi.)
        const redeemed = "Redeemed: the psi is sent to your balance. If it waits in your Wallet, accept it there.";
        button("Redeem for 20.0000 psi").click();
        await settled();
        expect(text("#said")).toEqual([redeemed]);
        button("Take the bonds", pools.querySelectorAll("tbody tr")[1]).click();
        await settled();
        button("Redeem for 100.0000 psi").click();
        await settled();
        expect(text("#said")).toEqual([redeemed]);
        button("Take the psi").click();
        await settled();
        button("Take out", document.querySelectorAll("table.rtable")[2].querySelectorAll("tbody tr")[1]).click();
        await settled();
        expect(page.calls).toEqual([
            { method: "redeem_bonds", args: { maturity: 2, amount: 200000 } },
            { method: "claim", args: { closing: 2, term: 1 } },
            { method: "redeem", args: { closing: 1, term: 1 } },
            { method: "claim_day", args: { day: 122 } },
            { method: "take_out", args: { token: 4, amount: 2000000 } },
        ]);
        expect(text("#said")).toEqual(["Moved to your balance."]);
    });

    // THE FAULT THIS CATCHES: one account's own shown to the next, or asked for by nobody.
    it("is nobody's while nobody is signed in, and the next account's own is asked anew", async () => {
        page = await open("#yours", "");
        page.say("public");
        expect(text("#view .notice")).toEqual([SIGN_IN]);
        expect(text("#who")).toEqual(["not signed in"]);
        expect(page.opened.filter((o) => hex(o.query) === hex(page!.of("public").query)).length).toBe(1);
        expect(() => page!.of("mine")).toThrow();
        page.signIn("alice");
        page.say("mine");
        expect(text("#who")).toEqual(["@alice"]);
        expect(document.querySelectorAll("table.rtable").length).toBe(3);
        page.signIn("");
        expect(() => page!.of("mine")).toThrow();
        expect(text("#view .notice")).toEqual([SIGN_IN]);
        expect(document.querySelectorAll("table.rtable").length).toBe(0);
    });

    // THE FAULT THIS CATCHES: something to press shown as pressable to nobody (the plugin would refuse it, late).
    it("offers nothing to press while nobody is signed in", async () => {
        page = await open("#budget", "");
        page.say("public");
        expect([...document.querySelectorAll<HTMLButtonElement>("#view button.primary")].map((b) => [tidy(b.textContent), b.disabled])).toEqual([
            ["Pay it", true],
            ["Pay it", true],
        ]);
        await page.go("#auctions");
        const presses = [...document.querySelectorAll<HTMLButtonElement>("#view button.primary")];
        expect(presses.length).toBe(8);
        expect(presses.every((b) => b.disabled)).toBe(true);
        page.signIn("alice");
        expect([...document.querySelectorAll<HTMLButtonElement>("#view button.primary")].filter((b) => !b.disabled).map((b) => tidy(b.textContent))).toEqual(["Pay in", "Pay in", "Pay in", "Pay in", "Pay in", "Pay in", "Pay in btc"]);
    });
});

describe("History, Supply, Budget and the write-up", () => {
    it("shows what each closing came to and what each day took in", async () => {
        page = await open("#history");
        page.answered();
        const tables = [...document.querySelectorAll("table.rtable")];
        expect(text("table.rtable thead")[0]).toBe("Closing1 moon3 moons6 moons12 moons24 moons60 moons120 moons");
        expect([...tables[0].querySelectorAll("tbody tr")].map((row) => [...row.children].map((cell) => tidy(cell.textContent)))).toEqual([
            ["1970-01-01 03:20 UTC", "0.5000≥1,000,000.00% a year", "–", "–", "–", "–", "0.999069.25% a year", "1.00000.00% a year"],
            ["1970-01-01 03:03 UTC", "0.2000≥1,000,000.00% a year", "–", "–", "0.3000≥1,000,000.00% a year", "–", "–", "–"],
        ]);
        // Eight columns want room: the table of every term is in a box of its own, which is moved along where the
        // window has none, and "a year" is never broken in two.
        expect(tables[0].matches(".scroll > table.terms")).toBe(true);
        expect(tables[0].querySelector(".sub")!.textContent).toBe("≥1,000,000.00% a\u00a0year");
        expect([...tables[1].querySelectorAll("tbody tr")].map((row) => [...row.children].map((cell) => tidy(cell.textContent)))).toEqual([
            ["1970-01-01 03:25open", "0.00004000", "700.0000", "0.00000005"],
            ["1970-01-01 03:23", "0.00003000", "700.0000", "0.00000004"],
            ["1970-01-01 03:21", "0.00002000", "700.0000", "0.00000002"],
        ]);
    });

    // THE FAULTS THIS CATCHES: the chart about another term than the one said; a point where the term sold
    // nothing; a figure in the tooltip that is not the table's; a pick that draws the whole page again (the
    // press would lose the keyboard), or that is forgotten when the plugin answers again.
    it("draws what a bond of one term cost closing by closing, and another term's when it is picked", async () => {
        page = await open("#history");
        page.answered();
        const chart = () => document.querySelector("#prices .chart") as HTMLElement;
        const pressed = () => text(".chips button[aria-pressed=true]");
        const tip = () => [...document.querySelectorAll("#prices .tip > *")].map((row) => tidy([...row.children].map((part) => part.textContent).join(" ") || row.textContent));
        const drawn = () => ({ points: chart().querySelectorAll("circle.dot.main").length, lines: chart().querySelectorAll("path.line.main").length, behind: chart().querySelectorAll(".context").length });
        // Seven terms to pick from; the chart is about the shortest that sold: 1 moon, at both closings.
        expect(text(".chips button")).toEqual(["1 moon", "3 moons", "6 moons", "12 moons", "24 moons", "60 moons", "120 moons"]);
        expect(pressed()).toEqual(["1 moon"]);
        expect(text(".legend > span")).toEqual(["1 moon", "the other terms"]);
        expect(chart().querySelector("svg")!.getAttribute("aria-label")).toBe("What a bond of 1 moon cost at each of the last 3 closings, in psi; the other terms in gray");
        // Two points joined; behind them the three other pools that took a payment, each alone at its closing.
        expect(drawn()).toEqual({ points: 2, lines: 1, behind: 3 });
        // The closing nobody paid into has no mark on the axis; the other two have their time.
        expect(text("#prices text.tick").filter((tick) => tick.includes(":"))).toEqual(["03:03", "03:20"]);
        // What a place says is the table's row of that closing, for that term.
        chart().dispatchEvent(new FocusEvent("focus"));
        // (Its own term first; then the other terms that sold at that closing, as the gray lines stand there.)
        expect(tip()).toEqual(["1970-01-01 03:20 UTC", "0.5000 psi a bond of 1 moon", "at least 1,000,000.00% a year", "500.0000 psi paid in", "0.9990 60 moons", "1.0000 120 moons"]);
        chart().dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft" }));
        expect(tip()).toEqual(["1970-01-01 03:03 UTC", "0.2000 psi a bond of 1 moon", "at least 1,000,000.00% a year", "200.0000 psi paid in", "0.3000 12 moons"]);
        chart().dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft" }));
        expect(tip()[0]).toBe("1970-01-01 03:03 UTC");

        // Another term picked: the chart is drawn again in its box, and nothing else of the page is.
        const table = document.querySelector("table.rtable");
        const chip = button("12 moons");
        chip.click();
        expect(pressed()).toEqual(["12 moons"]);
        expect(text(".legend > span")).toEqual(["12 moons", "the other terms"]);
        // One point (it sold at one closing); behind it the 1 moon line and the two other pools alone.
        expect(drawn()).toEqual({ points: 1, lines: 0, behind: 3 });
        expect(document.querySelector("table.rtable")).toBe(table);
        expect(button("12 moons")).toBe(chip);
        chart().dispatchEvent(new FocusEvent("focus"));
        expect(tip()).toEqual(["1970-01-01 03:20 UTC", "– nobody paid into the 12 moons pool", "0.5000 1 moon", "0.9990 60 moons", "1.0000 120 moons"]);
        chart().dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft" }));
        expect(tip()).toEqual(["1970-01-01 03:03 UTC", "0.3000 psi a bond of 12 moons", "at least 1,000,000.00% a year", "300.0000 psi paid in", "0.2000 1 moon"]);

        // The plugin answers again (the page is drawn anew): the chart is still about the term picked.
        page.say("pools");
        expect(pressed()).toEqual(["12 moons"]);
        expect(drawn()).toEqual({ points: 1, lines: 0, behind: 3 });
    });

    // THE FAULT THIS CATCHES: a chart that was drawn over, or left for another section, still watching its box
    // (one more for every pick and every answer, for as long as the page is open).
    it("takes a chart down when it is drawn again and when its section is left", async () => {
        const was = globalThis.ResizeObserver;
        let watching = 0;
        globalThis.ResizeObserver = class {
            observe() {
                watching += 1;
            }
            unobserve() {}
            disconnect() {
                watching -= 1;
            }
        } as unknown as typeof ResizeObserver;
        try {
            page = await open("#history");
            page.answered();
            expect(watching).toBe(1);
            button("60 moons").click();
            expect(watching).toBe(1);
            page.say("pools");
            expect(watching).toBe(1);
            await page.go("#budget");
            expect(watching).toBe(0);
            await page.go("#supply");
            page.say("supply");
            expect(watching).toBe(1);
            // (The ring, and the columns of what falls due.)
            page.say("maturing");
            expect(watching).toBe(2);
            page.say("maturing", "maturing.sold");
            expect(watching).toBe(2);
            page.unmount();
            page = undefined;
            expect(watching).toBe(0);
        } finally {
            globalThis.ResizeObserver = was;
        }
    });

    // THE FAULTS THIS CATCHES: a part shown under another's name or colour, or left out; a share said of
    // another whole than the plugin's; the reserves drawn as a part; a figure the page worked out itself; the
    // ring kept as it was when the plugin answers again.
    it("draws where every psi is as the plugin says it, and again when the plugin says otherwise", async () => {
        page = await open("#supply");
        page.answered();
        // Nothing is said of it before the plugin has.
        expect(text("#ring")).toEqual(["…"]);
        page.say("supply");
        const part = () => rows("#ring table").map((row) => row.join(" | "));
        expect(part()).toEqual(["Liquid | 986,100.0000 | 98.2%", "In bonds | 4,900.0000 | 0.4%", "Retired | 13,000.0000 | 1.2%", "Issued or promised | 1,004,000.0000 | 100.0%"]);
        expect(text("#issued")).toEqual(["1,000,000.0000 psi ever issued · 987,000.0000 exist"]);
        // The ring: the three parts in that order from the top, each in its own colour, named beside it with its share.
        const ring = document.querySelector("#ring svg")!;
        expect(ring.getAttribute("aria-label")).toBe("Every psi issued or promised, 1,004,000.0000 in all, by where it is now");
        expect([...ring.querySelectorAll(".slice")].map((slice) => slice.getAttribute("class"))).toEqual(["slice liquid", "slice bonds", "slice retired"]);
        expect([...document.querySelectorAll("#ring tbody .swatch")].map((swatch) => swatch.className)).toEqual(["swatch liquid", "swatch bonds", "swatch retired"]);
        const beside = [...ring.querySelectorAll(".ring-name")].map((name) => `${name.textContent} ${name.nextElementSibling?.textContent}`);
        expect(beside.sort()).toEqual(["In bonds 0.4%", "Liquid 98.2%", "Retired 1.2%"]);
        // (The played window is a narrow one: the words in the ring's hole are on two lines.)
        expect(text("#ring .ring-figure, #ring .ring-caption")).toEqual(["1.0M psi", "issued or", "promised"]);
        // A part pointed at says its figures, with its own colour's key.
        ring.querySelectorAll(".slice")[1].dispatchEvent(new Event("pointerenter"));
        expect(text("#ring .tip")).toEqual(["In bonds4,900.0000psi0.4%of all issued or promised"]);
        expect(document.querySelector("#ring .tip .key")!.className).toBe("key fill bonds");
        // The reserves and what was paid out stand under it, as before.
        expect(text(".tile")[0]).toBe("Reserves900.0000 psi");

        // The wallet says more was issued and retired: the plugin answers again, and the page asked nothing.
        page.say("supply", "supply.more");
        expect(part()).toEqual(["Liquid | 986,500.0000 | 98.2%", "In bonds | 4,900.0000 | 0.4%", "Retired | 13,100.0000 | 1.3%", "Issued or promised | 1,004,500.0000 | 100.0%"]);
        expect(text("#issued")).toEqual(["1,000,500.0000 psi ever issued · 987,400.0000 exist"]);
        expect(page.opened.filter((o) => hex(o.query) === hex(fixture("supply.request"))).length).toBe(1);
    });

    // THE FAULTS THIS CATCHES: the wallet kept asked how much psi there is while nobody looks; what was said
    // before shown as current when the section is opened again; the query opened on every section.
    it("asks where every psi is only while the section is shown", async () => {
        page = await open("#supply");
        page.answered();
        page.say("supply");
        const first = page.of("supply");
        await page.go("#budget");
        expect(first.stopped).toBe(true);
        expect(() => page!.of("supply")).toThrow("0 open queries are supply");
        // A late answer of the query that was stopped changes nothing, and draws nothing.
        first.onItem({ block: 41, pending: false, followed: true, answer: fixture("supply.more.answer") });
        expect(document.getElementById("ring")).toBeNull();
        await page.go("#supply");
        expect(page.of("supply")).not.toBe(first);
        expect(text("#ring")).toEqual(["…"]);
        page.say("supply", "supply.more");
        expect(rows("#ring table")[2]).toEqual(["Retired", "13,100.0000", "1.3%"]);
    });

    // THE FAULTS THIS CATCHES: figures made up where the plugin said none; the plugin's word for "nobody is
    // signed in" shown as it is; another failure hidden behind "sign in".
    it("says why where every psi is cannot be said, and still shows psi's own figures", async () => {
        page = await open("#supply", "");
        page.say("public");
        page.say("supply", "supply.nobody");
        expect(text("#ring")).toEqual([SIGN_IN_SUPPLY]);
        expect(document.querySelector("#ring svg")).toBeNull();
        expect(text(".tile")[0]).toBe("Reserves900.0000 psi");
        page.say("supply", "supply.failed");
        expect(text("#ring")).toEqual(["the node could not be asked"]);
        page.end("supply", "psi stopped");
        expect(text("#ring")).toEqual(["psi stopped"]);
    });

    // THE FAULTS THIS CATCHES: bonds that have matured shown among those to come; a closing's figure under
    // another closing's date or bond; a column where nothing matures, or none where something does; a figure
    // the page worked out itself; what falls due kept as it was when a pool sells.
    it("shows what falls due closing by closing as the plugin says it, and again when a pool sells", async () => {
        page = await open("#supply");
        page.answered();
        // Nothing is said of it before the plugin has.
        expect(text("#due")).toEqual(["…"]);
        expect(document.getElementById("due-chart")).toBeNull();
        page.say("maturing");
        // 900 bonds matured at the closing before and wait to be redeemed; 4,000 mature at four closings to come.
        expect(text("#due .tile")).toEqual(["Matured, not redeemed900.0000 psican be redeemed now", "Still to mature4,000.0000 psiat 4 closings", "Next1,000.0000 psiin 10m 50s · 1970-01-01 03:36 UTC"]);
        const listed = () => rows("#due-table").map((row) => row.join(" | "));
        expect(listed()).toEqual([
            "1970-01-01 03:36 UTCin 10m 50s | b7001010336 | 1,000.0000",
            "1970-01-01 03:53 UTCin 27m 30s | b7001010353 | 1,000.0000",
            "1970-01-01 06:56 UTCin 3h 30m | b7001010656 | 1,000.0000",
            "1970-01-02 12:56 UTCin 1d 9h | b7001021256 | 1,000.0000",
        ]);
        expect(document.getElementById("due-all")).toBeNull();
        // The chart: a column for each closing from the next (the 3rd) to the last at which bonds mature (the
        // 123rd), drawn at the four at which some do.
        const chart = document.querySelector("#due-chart .chart") as HTMLElement;
        expect(chart.querySelector("svg")!.getAttribute("aria-label")).toBe("What falls due on bonds at each of the next 121 closings, in psi");
        const bars = [...chart.querySelectorAll("path.bar")];
        expect(bars.map((bar, i) => (bar.getAttribute("d") ? i : -1)).filter((i) => i >= 0)).toEqual([0, 1, 12, 120]);
        // The axis is in psi; along it, the times of some of the closings (a moon is 1,000 seconds here).
        expect(text("#due-chart text.tick")).toEqual(expect.arrayContaining(["0", "1,000", "03:36"]));
        // A date is asked for every sixteenth closing, eight in all, and at this width there is room for every other
        // one of those. The first has bonds maturing at it; the others have none, and each is said at its own time
        // all the same (the 51st closing at 16:56, the 83rd at 01:50 the day after, the 115th at 10:43).
        expect(text("#due-chart text.tick").filter((t) => /^\d\d:\d\d$/.test(t))).toEqual(["03:36", "16:56", "01:50", "10:43"]);
        // What a column says is the table's row of that closing.
        chart.dispatchEvent(new FocusEvent("focus"));
        expect(text("#due-chart .tip")).toEqual(["1970-01-01 03:36 UTC1,000.0000psi falls dueb7001010336the bond's token"]);
        for (let k = 0; k < 3; k++) chart.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight" }));
        expect(text("#due-chart .tip")).toEqual(["1970-01-02 12:56 UTC1,000.0000psi falls dueb7001021256the bond's token"]);

        // Somebody is the first to pay into the pool of 24 moons: the plugin answers again, and the page asked nothing.
        page.say("maturing", "maturing.sold");
        expect(text("#due .tile").slice(0, 2)).toEqual(["Matured, not redeemed900.0000 psican be redeemed now", "Still to mature5,000.0000 psiat 5 closings"]);
        expect(listed()[3]).toBe("1970-01-01 10:16 UTCin 6h 50m | b7001011016 | 1,000.0000");
        expect([...document.querySelectorAll("#due-chart path.bar")].map((bar, i) => (bar.getAttribute("d") ? i : -1)).filter((i) => i >= 0)).toEqual([0, 1, 12, 24, 120]);
        expect(page.opened.filter((o) => hex(o.query) === hex(fixture("maturing.request"))).length).toBe(1);
        // The reserves' tiles stand over it and what was paid out under it, as before.
        expect(text(".tile")[0]).toBe("Reserves900.0000 psi");
        expect(rows("table.rtable:not(#due-table)")[0]).toEqual(["The budget's lines", "40.0000", "35.0000", "5.0000"]);
    });

    // THE FAULTS THIS CATCHES: what falls due asked of a time other than the one the page's pools are of; not
    // asked again once a closing is over (its bonds would stay "to come"); the figures blanked while the later
    // answer is on its way; the query left open while nobody looks, or what it said shown as current afterwards.
    it("asks what falls due of the time the page means, again once the closing is over, and only while the section is shown", async () => {
        page = await open("#supply");
        page.answered();
        page.say("maturing");
        const first = page.of("maturing");
        // The clock passes the closing: the page asks what is open then, and of that time what falls due.
        page.at(13001);
        expect(first.stopped).toBe(false);
        page.say("public.later");
        expect(first.stopped).toBe(true);
        // (Until that is answered, what was said stands.)
        expect(text("#due .tile")[0]).toBe("Matured, not redeemed900.0000 psican be redeemed now");
        page.say("maturing.later");
        // The third closing's 1,000 bonds have matured; the next to come is the fourth's.
        expect(text("#due .tile")).toEqual(["Matured, not redeemed1,900.0000 psican be redeemed now", "Still to mature4,000.0000 psiat 4 closings", "Next1,000.0000 psiin 16m 39s · 1970-01-01 03:53 UTC"]);
        expect(rows("#due-table")[0]).toEqual(["1970-01-01 03:53 UTCin 16m 39s", "b7001010353", "1,000.0000"]);
        // A late answer of the question the page no longer means draws nothing.
        first.onItem({ block: 41, pending: false, followed: true, answer: fixture("maturing.none.answer") });
        expect(text("#due .tile").length).toBe(3);

        const later = page.of("maturing.later");
        await page.go("#budget");
        expect(later.stopped).toBe(true);
        expect(() => page!.of("maturing.later")).toThrow("0 open queries are maturing.later");
        await page.go("#supply");
        expect(page.of("maturing.later")).not.toBe(later);
        expect(text("#due")).toEqual(["…"]);
    });

    // THE FAULTS THIS CATCHES: a chart of nothing, or tiles of noughts, where no bond is owed; a failure hidden
    // behind that; a long list that cannot be seen whole, or one that is always shown whole.
    it("says that no bond is owed, why it cannot say, and lists the first closings until asked for all", async () => {
        page = await open("#supply");
        page.answered();
        page.say("maturing", "maturing.none");
        expect(text("#due")).toEqual(["No bond is owed."]);
        expect(document.getElementById("due-chart")).toBeNull();
        expect(document.getElementById("due-table")).toBeNull();

        // Fourteen closings to come: the first twelve are listed, and all of them at a press.
        page.say("maturing", "maturing.many");
        expect(text("#due .tile")).toEqual(["Matured, not redeemed0.0000 psi", "Still to mature1,050.0000 psiat 14 closings", "Next10.0000 psiin 10m 50s · 1970-01-01 03:36 UTC"]);
        expect(rows("#due-table").length).toBe(12);
        expect(document.querySelectorAll("#due-chart path.bar").length).toBe(14);
        button("Show all 14 closings").click();
        expect(rows("#due-table").length).toBe(14);
        expect(rows("#due-table")[13]).toEqual(["1970-01-01 07:13 UTCin 3h 47m", "b7001010713", "140.0000"]);
        button("Show the first 12").click();
        expect(rows("#due-table").length).toBe(12);

        page.end("maturing", "psi stopped");
        expect(text("#due")).toEqual(["psi stopped"]);
        expect(document.getElementById("due-chart")).toBeNull();
    });

    // THE FAULT THIS CATCHES: cover said of the wrong two figures, or what was paid from reserves and what was
    // newly issued not adding up to what was paid.
    it("shows the reserves against what is owed, and what was paid out", async () => {
        page = await open("#supply");
        page.answered();
        expect(text(".tile").slice(0, 4)).toEqual(["Reserves900.0000 psi", "Owed on bonds4,900.0000 psi5,000.0000 sold · 100.0000 redeemed", "Covered by reservesi" + "The reserves as a share of what is owed on bonds not yet redeemed.How it works" + "18.3%", "Newly issued5.0000 psi"]);
        expect(rows("table.rtable")).toEqual([
            ["The budget's lines", "40.0000", "35.0000", "5.0000"],
            ["Bonds redeemed", "100.0000", "100.0000", "0.0000"],
            ["Sold for btc", "1,400.0000", "1,400.0000", "0.0000"],
        ]);
        // (What falls due stands between them, once the plugin has said it.)
        expect([...document.querySelectorAll("h2")].map((heading) => heading.firstChild?.textContent)).toEqual(["Reserves", "When the bonds fall due", "Paid out"]);
    });

    // THE FAULTS THIS CATCHES: the dues drawn again with the whole page at each answer (what is typed and open
    // elsewhere would be lost); a line paid by another number than its own.
    it("shows the lines, what each is due in place, and pays the one pressed", async () => {
        page = await open("#budget");
        page.say("public");
        expect(rows("table.rtable")).toEqual([
            ["@producers", "70.0000", "…", "40.0000", "5.0000", "Pay it"],
            ["@carolkept by @psi", "ended", "…", "0.0000", "0.0000", "Pay it"],
        ]);
        const cell = document.querySelector("[data-due]")!;
        page.say("due");
        expect(document.querySelector("[data-due]")).toBe(cell);
        expect(rows("table.rtable").map((row) => row[2])).toEqual(["247.0000", "0.0000"]);
        button("Pay it", document.querySelectorAll("table.rtable tbody tr")[0]).click();
        await settled();
        expect(page.calls).toEqual([{ method: "pay_line", args: { id: 0 } }]);
        expect(text("#said")).toEqual(["The line was paid what it was due."]);
    });

    it("says the network's own figures in the write-up, and an i links to its part", async () => {
        page = await open("#how/auctions");
        page.answered();
        expect(text(".guide-nav a")).toEqual(["About PSI", "The bond pools", "Bonds and redeeming them", "The daily btc pool", "Where every psi is", "Reserves", "The budget", "Held at psi"]);
        expect(tidy(document.getElementById("how-auctions")!.textContent)).toContain("On this network a moon is 16.67 minutes: a closing comes that often.");
        expect(tidy(document.getElementById("how-auctions")!.textContent)).toContain("Every closing puts 1,000.0000 bonds up for sale in each term.");
        expect(tidy(document.getElementById("how-auctions")!.textContent)).toContain("they are for sale in the next pool of the same term, with that closing's own 1,000.0000");
        expect(document.querySelector('#how-about a[href="#terms"]')).not.toBeNull();
        expect(tidy(document.getElementById("how-btc")!.textContent)).toContain("psi sells 700.0000 psi for btc every day");
        await page.go("#budget");
        expect(document.querySelector("h1 .info-tip a")!.getAttribute("href")).toBe("#how/budget");
        expect(document.title).toBe("Budget · psi");
        await page.go("#supply");
        expect([...document.querySelectorAll("h1 .info-tip a, h2 .info-tip a")].map((link) => link.getAttribute("href"))).toEqual(["#how/supply", "#how/reserves", "#how/bonds", "#how/reserves"]);
        expect(document.getElementById("how-supply")).toBeNull();
        await page.go("#how/supply");
        expect(tidy(document.getElementById("how-supply")!.textContent)).toContain("psi paid in as fuel. Nothing public says how much that is, so it is counted as liquid.");
    });
});

describe("Terms", () => {
    // THE FAULTS THIS CATCHES: the terms shown as their Markdown's marks, or parsed as markup; a heading or a
    // point lost; the terms waiting on psi's answer; a bond's own name left as a blank to fill.
    it("draws the issuer's two documents from their files, whatever psi has answered", async () => {
        page = await open("#terms");
        expect(text("#view h1")).toEqual(["Terms"]);
        expect(document.title).toBe("Terms · psi");
        expect(text("#view article h2")).toEqual(["PSI Token Terms", "PSI Bond Terms"]);
        expect(text("#terms-psi h3")).toEqual(["1. About PSI", "2. The issuer", "3. How PSI is sold and paid out", "4. Accepting these terms"]);
        expect(text("#terms-psi h4")).toContain("3.1 Bond pools");
        expect(text("#terms-psi h2 + ul li")).toEqual(["Token: psi", "Issuer: the account psi, which runs the psi service", "Use: fuel, the charge for what an account's transactions use of the network's resources"]);
        expect(text("#terms-psi li strong")).toContain("A payment cannot be taken back.");
        expect(text("#terms-psi li")).toContain("A pool nobody paid into sells nothing. The bonds it had for sale are added to the next pool of the same term.");
        expect(tidy(document.getElementById("terms-psi")!.textContent)).toContain("or any performance bond posted.");
        expect(text("#terms-bond h2 + ul li")[0]).toBe("Token: bYYMMDD, one token for each day on which bonds mature");
        const all = tidy(document.getElementById("view")!.textContent);
        for (const mark of ["**", "#", "{name}", "{date}", "- "]) expect(all).not.toContain(mark);
        expect(document.querySelector('#tabs a[href="#terms"]')!.getAttribute("aria-current")).toBe("page");
    });

    // THE FAULTS THIS CATCHES: psi said to be accepted before the plugin says so; the press offered to nobody, or
    // still offered once it is; accepting built here and not asked of the plugin; the plugin's refusal not said.
    it("accepts psi at the foot of the terms, by the plugin, and says so when the plugin does", async () => {
        page = await open("#terms", "");
        expect(text("#terms-accept .notice")).toEqual([SIGN_IN_ACCEPT]);
        expect(document.querySelector("#terms-accept button.primary")).toBeNull();
        page.signIn("alice");
        page.say("mine", "mine.new");
        expect(document.getElementById("accepted")).toBeNull();
        page.answer = async () => {
            throw new Error("needs-user: tokens tokens-18: hold psi in your balance?");
        };
        button("Accept psi as @alice").click();
        await settled();
        expect(page.calls).toEqual([{ method: "accept", args: {} }]);
        expect(text("#said")).toEqual(["hold psi in your balance?"]);
        expect(document.getElementById("accepted")).toBeNull();
        page.answer = async () => "";
        button("Accept psi as @alice").click();
        await settled();
        expect(text("#said")).toEqual(["psi is accepted."]);
        // It is the plugin's to say that she has: until it does the press stands.
        expect(document.getElementById("accepted")).toBeNull();
        page.say("mine", "mine.accepted");
        expect(text("#accepted")).toEqual(["✓ Accepted @alice has accepted psi."]);
        expect(document.querySelector("#terms-accept button.primary")).toBeNull();
    });

    // THE FAULT THIS CATCHES: the terms a payment accepts linked somewhere that is not this page's own terms.
    it("is where a payment's caution leads", async () => {
        page = await open();
        page.answered();
        button("Pay in", document.querySelector("table.markets tbody tr")!).click();
        expect(document.querySelector(".panel .caution a")!.getAttribute("href")).toBe("#terms");
        expect(document.querySelector('#foot a[href="#terms"]')).not.toBeNull();
    });
});

describe("the places of the page", () => {
    /** A press on `link`, as the browser hands it over. True: the page took it, so the browser follows no link. */
    const took = (link: Element, held: MouseEventInit = {}) => {
        let taken = false;
        // (Heard after the page: what the page left is not followed here either, there being no browser to follow it.)
        const after = (event: Event) => {
            taken = event.defaultPrevented;
            event.preventDefault();
        };
        window.addEventListener("click", after, { once: true });
        link.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, button: 0, ...held }));
        return taken;
    };
    const tab = (id: string) => document.querySelector(`#tabs a[href="#${id}"]`)!;

    // THE FAULTS THIS CATCHES: a link to a section left to the browser (the frame moves: WebKit reports it loaded
    // again and Home covers it); an entry of the frame's own made in the tab's history (a step back to it is
    // reported the same way); the section not drawn, or the address not the section's.
    it("goes to a section by its link without the frame moving, and makes no entry in the tab's history", async () => {
        page = await open();
        page.answered();
        const entries = window.history.length;
        expect(took(tab("history"))).toBe(true);
        expect(window.location.hash).toBe("#history");
        expect(text("#view h1")).toEqual(["History"]);
        expect(tab("history").getAttribute("aria-current")).toBe("page");
        // (A link inside a section, and the foot's.)
        expect(took(document.querySelector('#foot a[href="#how"]')!)).toBe(true);
        expect(window.location.hash).toBe("#how");
        expect(document.getElementById("how-auctions")).not.toBeNull();
        expect(took(tab("supply"))).toBe(true);
        expect(text("#view h1")[0]).toContain("Supply");
        expect(window.history.length).toBe(entries);
    });

    // THE FAULT THIS CATCHES: a press with a key held (a tab of its own, by the browser) taken by the page.
    it("leaves to the browser a link pressed with a key held, and a link to another page", async () => {
        page = await open();
        page.answered();
        for (const held of [{ metaKey: true }, { ctrlKey: true }, { shiftKey: true }, { altKey: true }, { button: 1 }]) expect(took(tab("history"), held)).toBe(false);
        expect(window.location.hash).toBe("");
        expect(document.querySelector("table.markets")).not.toBeNull();
        // (The token's own terms page is another page: the browser's to open.)
        await page.go("#terms");
        expect(took(document.querySelector('#view a[href="/token/psi/terms"]')!)).toBe(false);
        expect(window.location.hash).toBe("#terms");
    });

    // THE FAULT THIS CATCHES: the place the dock names (Back, a link from another app) not gone to, or gone to by
    // moving the frame.
    it("goes where the dock names, the first section for no fragment", async () => {
        page = await open();
        page.answered();
        const entries = window.history.length;
        page.route("#budget");
        expect(window.location.hash).toBe("#budget");
        expect(text("#view h1")[0]).toContain("Budget");
        page.route("#how/bonds");
        expect(window.location.hash).toBe("#how/bonds");
        expect(document.getElementById("how-bonds")).not.toBeNull();
        page.route("");
        expect(window.location.hash).toBe("");
        expect(document.querySelector("table.markets")).not.toBeNull();
        expect(window.history.length).toBe(entries);
    });
});

describe("when there is nothing to show", () => {
    it("says that psi is not started, and why an answer could not be had, with a way to ask again", async () => {
        page = await open();
        expect(text("#view")).toEqual(["…"]);
        page.say("public", "public.unstarted");
        expect(text("#view .notice")).toEqual([NOT_STARTED]);
        page.end("public", "too many are open");
        expect(text("#view .notice")).toEqual(["too many are open"]);
        const before = page.opened.length;
        button("Try again").click();
        expect(page.opened.length).toBe(before + 1);
        page.say("public");
        expect(rows("table.markets").length).toBe(7);
    });
});
