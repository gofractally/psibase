// gofractally/psibase#3400: AN ACCOUNT WHOSE KEY THE VAULT DID NOT SAY IT FORGOT WHEN IT SIGNED OUT OF THE DOCK: the
// rules of what a sign-in page does about it (key-stands.ts), with the page played by doors. The vault's frame is a
// door that answers when the test lets it; nothing is waited for by the clock.
import { describe, expect, it } from "vitest";

import { accountName, accountNumber } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { arrivalShows, arrivalWaits, forgets, keyStandsWords, keyStayed, namedBesideListed, retryAtStart } from "./key-stands";

/** A name that is stored hashed (its code does not fit the number), and the other way it is written: the text of its number. */
const HASHED = "zzyzx-quartz-vortex-9917";
const HASHED_TEXT = accountName(accountNumber(HASHED));

/** Everything that was begun has run as far as it can without the vault's answer. */
const settled = async () => {
    for (let turn = 0; turn < 50; ++turn) await Promise.resolve();
};

/**
 * A page: the vault's forget of each account answers when the test says (`forgot`, `refuses`); what was asked of the
 * vault, who was named no longer and what went to the console, in order.
 */
const page = () => {
    const asked: string[] = [];
    const unmarked: string[] = [];
    const warned: unknown[] = [];
    const waiting = new Map<string, { resolve: () => void; reject: (e: Error) => void }[]>();
    const rules = forgets({
        forget: (account) =>
            new Promise<void>((resolve, reject) => {
                asked.push(account);
                waiting.set(account, [...(waiting.get(account) ?? []), { resolve, reject }]);
            }),
        unmark: (account) => void unmarked.push(account),
        warn: (...said) => void warned.push(...said),
    });
    const next = (account: string) => waiting.get(account)!.shift()!;
    return {
        rules,
        asked,
        unmarked,
        warned,
        /** The vault says it forgot `account`'s key (the oldest forget of it that waits). */
        forgot: (account: string) => next(account).resolve(),
        /** The vault does not say so. */
        refuses: (account: string, words: string) => next(account).reject(new Error(words)),
    };
};

describe("the vault is asked to forget an account's key (`forget`, `ask`)", () => {
    it("IT SAID IT FORGOT: the account is named no longer, and only then; asked of the vault once", async () => {
        const p = page();
        const done = p.rules.ask("alice");
        await settled();
        // FAULT: the account is named no longer before the vault answered (it then stands with nothing said if the vault never does).
        expect(p.unmarked).toEqual([]);
        p.forgot("alice");
        // FAULT: a vault that forgot is taken for one that did not.
        expect(await done).toBe(true);
        // FAULT: the name stays although the vault forgot the key: every later start asks again; or another account is named no longer.
        expect(p.unmarked).toEqual(["alice"]);
        expect(p.asked).toEqual(["alice"]);
    });

    it("IT DID NOT SAY SO: `ask` answers false, the name stays, and what the vault said goes to the console", async () => {
        const p = page();
        const done = p.rules.ask("alice");
        await settled();
        p.refuses("alice", "the vault did not answer");
        // FAULT: no answer is taken for "forgotten".
        expect(await done).toBe(false);
        // FAULT: the account is named no longer although its key stands.
        expect(p.unmarked).toEqual([]);
        // FAULT: the vault's words are dropped.
        expect(p.warned.map(String)).toEqual(["Error: the vault did not answer"]);
    });

    it("`forget` REJECTS WITH WHAT THE VAULT SAID, for a caller that says the failure itself; the name stays", async () => {
        const p = page();
        const done = p.rules.forget("alice");
        await settled();
        p.refuses("alice", "the key store could not be opened");
        // FAULT: the refusal is swallowed: "Sign out of this browser" drops an account whose key is still here.
        await expect(done).rejects.toThrow("the key store could not be opened");
        expect(p.unmarked).toEqual([]);
    });

    it("`forget` RESOLVES where the vault said it forgot, and the account is named no longer", async () => {
        const p = page();
        const done = p.rules.forget("alice");
        await settled();
        p.forgot("alice");
        await expect(done).resolves.toBeUndefined();
        // FAULT: the account stays named after "Sign out of this browser" had the vault forget its key.
        expect(p.unmarked).toEqual(["alice"]);
    });
});

describe("THE RETRY, as a load begins (`askAll`)", () => {
    it("EACH NAMED ACCOUNT IS ASKED ONCE, ALL AT ONCE: none waits for another's answer", async () => {
        const p = page();
        void p.rules.askAll(["alice", "bob", "alice", "carol"]);
        await settled();
        // FAULT: they are asked one after another (the bound is then each one's, in a row), or an account named twice is asked twice.
        expect(p.asked).toEqual(["alice", "bob", "carol"]);
    });

    it("ANSWERS THOSE THE VAULT DID NOT SAY IT FORGOT, in the order given; named no longer are those it forgot, and no other", async () => {
        const p = page();
        const left = p.rules.askAll(["alice", "bob", "carol"]);
        await settled();
        p.refuses("carol", "no");
        p.forgot("bob");
        p.refuses("alice", "no");
        // FAULT: those the vault forgot are answered, or the order is the order of the answers.
        expect(await left).toEqual(["alice", "carol"]);
        // FAULT: every account asked is named no longer, whatever the vault said.
        expect(p.unmarked).toEqual(["bob"]);
    });

    it("NOBODY NAMED: nobody is left, and the vault is not asked", async () => {
        const p = page();
        expect(await p.rules.askAll([])).toEqual([]);
        // FAULT: a page that starts with nobody named loads the vault's frame to ask it nothing.
        expect(p.asked).toEqual([]);
    });

    it("AN ACCOUNT NAMED IN BOTH WAYS IT IS WRITTEN is asked once", async () => {
        const p = page();
        void p.rules.askAll([HASHED, HASHED_TEXT]);
        await settled();
        // FAULT: one account is asked twice, under its two spellings.
        expect(p.asked).toEqual([HASHED]);
    });
});

describe("what waits for a forget on its way (`answered`)", () => {
    it("NONE ON ITS WAY: at once", async () => {
        const p = page();
        let through = false;
        void p.rules.answered("alice").then(() => (through = true));
        await settled();
        // FAULT: a log-in waits for a forget nobody asked.
        expect(through).toBe(true);
    });

    it("ONE ON ITS WAY: not before the vault answered; then, WHICHEVER WAY IT ANSWERED", async () => {
        for (const answer of ["forgot", "refuses"] as const) {
            const p = page();
            void p.rules.ask("alice");
            let through = false;
            void p.rules.answered("alice").then(() => (through = true));
            await settled();
            // FAULT: the wait is over while the forget is still on its way.
            expect(through, answer).toBe(false);
            if (answer === "forgot") p.forgot("alice");
            else p.refuses("alice", "no");
            await settled();
            // FAULT: a forget the vault refused is waited for for ever (the log-in never begins).
            expect(through, answer).toBe(true);
        }
    });

    it("ANOTHER FORGET OF THE ACCOUNT ASKED WHILE THE FIRST IS ON ITS WAY is waited for too", async () => {
        const p = page();
        void p.rules.ask("alice");
        let through = false;
        void p.rules.answered("alice").then(() => (through = true));
        await settled();
        void p.rules.ask("alice");
        await settled();
        p.forgot("alice");
        await settled();
        // FAULT: only the first forget is waited for: the second deletes the key stored after it.
        expect(through).toBe(false);
        p.forgot("alice");
        await settled();
        expect(through).toBe(true);
    });

    it("ANOTHER ACCOUNT'S FORGET is not waited for; the same account under its other spelling is", async () => {
        const p = page();
        void p.rules.ask("bob");
        void p.rules.ask(HASHED_TEXT);
        const through = { alice: false, hashed: false };
        void p.rules.answered("alice").then(() => (through.alice = true));
        void p.rules.answered(HASHED).then(() => (through.hashed = true));
        await settled();
        // FAULT: a log-in of one account waits for every forget on the page; or the forget of an account asked under its number's text is not seen as that account's.
        expect(through).toEqual({ alice: true, hashed: false });
    });
});

describe("A KEY OF AN ACCOUNT IS STORED (`storing`)", () => {
    it("BEGUN ONLY ONCE THE FORGET ON ITS WAY WAS ANSWERED; the store's answer is the answer; then the account is named no longer", async () => {
        const p = page();
        void p.rules.ask("alice");
        let stores = 0;
        const stored = p.rules.storing("alice", async () => {
            ++stores;
            return "the store's answer";
        });
        await settled();
        // FAULT: the key is stored while a forget of the account is on its way: the forget arrives after it and deletes the key just stored.
        expect(stores).toBe(0);
        p.refuses("alice", "the vault did not answer");
        // FAULT: what the store answered is lost.
        expect(await stored).toBe("the store's answer");
        // FAULT: the account stays named after a key of it was stored: the next page to start has the vault forget that key.
        expect(p.unmarked).toEqual(["alice"]);
    });

    it("NO FORGET ON ITS WAY: stored at once, once, and the account is named no longer AFTER the store, not before", async () => {
        const p = page();
        const seen: string[][] = [];
        await p.rules.storing("alice", async () => void seen.push([...p.unmarked]));
        // FAULT: the store is run twice, or the name is dropped before the key is stored (a store that then fails leaves a key that stands with nothing said).
        expect(seen).toEqual([[]]);
        expect(p.unmarked).toEqual(["alice"]);
    });

    it("A STORE THAT FAILS: its failure is the failure, and THE NAME STAYS", async () => {
        const p = page();
        // FAULT: the failure is swallowed (the log-in goes on with no key).
        await expect(p.rules.storing("alice", async () => Promise.reject(new Error("the vault kept nothing")))).rejects.toThrow("the vault kept nothing");
        // FAULT: the account is named no longer although no key of it was stored: the key that stood stands on, and nothing asks again.
        expect(p.unmarked).toEqual([]);
    });
});

describe("THE LOAD'S RETRY IS BEGUN (`retryAtStart`)", () => {
    it("A PAGE OF ITS OWN: who the record names then was named as the load began, and each is asked of the vault, WHETHER OR NOT ANYTHING WAITS FOR THE ANSWER", async () => {
        const p = page();
        const { began, left } = retryAtStart(p.rules, true, ["alice", "bob"]);
        // FAULT: nobody counts as named as the load began: the dock's arrival never waits, and asks its old question over a key that stands.
        expect(began).toEqual(["alice", "bob"]);
        await settled();
        // FAULT: the vault is asked only once something waits for the answer (the dock's arrival; a key stored): a load that shows anything else never finishes the sign-out.
        expect(p.asked).toEqual(["alice", "bob"]);
        p.forgot("alice");
        p.refuses("bob", "no");
        // FAULT: who the vault did not say it forgot is not what the load answers.
        expect(await left).toEqual(["bob"]);
    });

    it("A PAGE IN A FRAME: nobody was named as the load began, and the vault is asked nothing", async () => {
        const p = page();
        const { began, left } = retryAtStart(p.rules, false, ["alice"]);
        // FAULT: a framed page counts its record's names: its arrival waits for an answer the vault's frame never gives under a framed page.
        expect(began).toEqual([]);
        await settled();
        // FAULT: a framed page asks the vault, which refuses every such request there: a warning at every load, and nothing forgotten.
        expect(p.asked).toEqual([]);
        // FAULT: the names it did not ask about are answered as left: a sentence about a key nobody asked the vault for.
        expect(await left).toEqual([]);
    });
});

describe("THE DOCK'S OWN \"LOG OUT\" ARRIVAL (`arrivalWaits`, `arrivalShows`)", () => {
    it("WAITS FOR THE RETRY only where it is the dock's, the dock is nobody's by this page's record, and somebody was named as the load began", () => {
        // FAULT: another app's arrival waits (its question is held for a forget that is none of its business); or the dock's with nobody named does.
        expect([arrivalWaits(true, undefined, ["alice"]), arrivalWaits(false, undefined, ["alice"]), arrivalWaits(true, undefined, []), arrivalWaits(false, undefined, [])]).toEqual([true, false, false, false]);
        // FAULT: a dock the visitor left (the record's empty name for it) is taken for one that is somebody's: the dock's sign-out, done but for the key, gets the old question.
        expect(arrivalWaits(true, "", ["alice"])).toBe(true);
    });

    it("THE DOCK IS STILL SOMEBODY'S BY THIS PAGE'S RECORD (a sign-out of which nothing was done) AND A NAME STANDS FROM BEFORE: no wait", () => {
        // FAULT: the arrival goes by the older name, and waits for a forget that is not this sign-out's.
        expect(arrivalWaits(true, "alice", ["bob"])).toBe(false);
    });

    it("THE SAME, AND THE VAULT FORGETS THE OLDER NAME NOW: the question, as it was (its press logs the dock out)", () => {
        // FAULT: the tab goes straight back into the dock, still signed in as the account that pressed "Sign out", with nothing said.
        expect(arrivalShows(true, "alice", ["bob"], [])).toBe("question");
    });

    it("THE SAME, AND THE OLDER NAME STILL STANDS: the question, as it was", () => {
        // FAULT: the sentence about another account's key is all the page shows, and nothing on that screen logs the dock out.
        expect(arrivalShows(true, "alice", ["bob"], ["bob"])).toBe("question");
    });

    it("THE DOCK'S, NOBODY'S, SOMEBODY NAMED AS THE LOAD BEGAN: nobody left, straight on; somebody left, the sentence", () => {
        // FAULT: the question is asked of a sign-out that is done; or the tab goes on with a key still here.
        expect([arrivalShows(true, undefined, ["alice", "bob"], []), arrivalShows(true, "", ["alice", "bob"], ["bob"])]).toEqual(["on", "sentence"]);
    });

    it("NOBODY NAMED AS THE LOAD BEGAN, AND EVERY OTHER APP: the question, as it was, whoever is left", () => {
        // FAULT: an address that names the dock goes straight on with nobody asked; or another app's "Log out" is answered with the dock's sentence.
        expect([arrivalShows(true, undefined, [], []), arrivalShows(true, undefined, [], ["alice"]), arrivalShows(false, undefined, ["alice"], []), arrivalShows(false, undefined, ["alice"], ["alice"])]).toEqual(["question", "question", "question", "question"]);
    });
});

describe("the words, and who \"Sign out of this browser\" asks the vault for beside the listed", () => {
    it("THE SENTENCE (`keyStandsWords`): the key's clause for each account, each once", () => {
        // FAULT: the sentence says the account is still signed in to an app, or could not be removed: the page knows neither.
        expect(keyStandsWords(["alice"])).toBe("This browser is not signed out yet: alice's key is still in this browser.");
        // FAULT: only the first is said, or one is said twice.
        expect(keyStandsWords(["alice", "bob", "alice"])).toBe("This browser is not signed out yet: alice's key is still in this browser; bob's key is still in this browser.");
    });

    it("STAYED FOR ITS KEY ALONE (`keyStayed`): the key, no app, not refused by the plugins; each account once", () => {
        // FAULT: "Sign out of this browser" says of an account it no longer lists that it could not be removed, or says it twice.
        expect(keyStayed(["alice", "alice"])).toEqual([{ account: "alice", key: true, refused: false, at: [] }]);
    });

    it("WHO IS NAMED AND NOT LISTED (`namedBesideListed`): each once, in the order named, by the account's number", () => {
        // FAULT: a listed account is asked a second time; or one that left the list with its key standing is not asked at all.
        expect(namedBesideListed(["gone", "alice", "gone", "later"], ["alice", "bob"])).toEqual(["gone", "later"]);
        // FAULT: an account listed under one spelling and named under the other is taken for two.
        expect(namedBesideListed([HASHED], [HASHED_TEXT])).toEqual([]);
    });
});
