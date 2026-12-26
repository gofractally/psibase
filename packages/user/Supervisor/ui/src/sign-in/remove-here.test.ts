// An account leaves this browser's list only where it was forgotten (remove-here.ts): "Remove from this browser" and
// "Sign out of this browser", against a played browser.
import { describe, expect, it } from "vitest";

import { type SignOutDoors, notRemovedWords, notSignedOutWords, removalSaid, removeHere, signOutAll } from "./remove-here";

/** How the page names an app. */
const host = (app: string) => `${app}.net.example`;

/**
 * A PLAYED BROWSER.
 *   `plugins`: for each account the plugins know, the apps it is signed in to, in the order they leave them.
 *   `down`: the apps whose host cannot be asked. A session there is not ended, and forgetting an account STOPS at the
 *       first of them with the plugins' error: the apps before it are left, that one and those after it are not.
 *   `vault`: the accounts whose key the vault does not forget when asked, and what it does instead.
 *   `record`: the apps this browser's own record has entered as each account (unsaid: the same as the plugins').
 *   `deaf`: the plugins cannot be asked where a sign-in is kept.
 * Every account starts on this browser's list, with a key in the vault.
 */
const browser = (start: {
    plugins: Record<string, string[]>;
    down?: string[];
    vault?: Record<string, "refuses" | "gives no answer">;
    record?: Record<string, string[]>;
    deaf?: boolean;
}) => {
    const played = {
        plugins: new Map(Object.entries(start.plugins).map(([account, apps]) => [account, [...apps]])),
        down: new Set(start.down ?? []),
        keys: new Set(Object.keys(start.plugins)),
        list: Object.keys(start.plugins).map((name) => ({ name, ownerSeq: "0", activeSeq: "3" })),
        asked: [] as string[],
        warned: [] as string[],
    };
    const record = start.record ?? start.plugins;
    const doors: SignOutDoors = {
        forget: async (account) => {
            played.asked.push(`forget ${account}`);
            const apps = played.plugins.get(account);
            // (An account the plugins do not know: nothing happens.)
            if (!apps) return;
            while (apps.length) {
                if (played.down.has(apps[0])) throw new Error(`The session of ${apps[0]} was not ended: its host answered 503. Nothing was changed.`);
                apps.shift();
            }
            played.plugins.delete(account);
        },
        entered: (account) => record[account] ?? [],
        kept: async (app, account) => {
            if (start.deaf) throw new Error("the plugins cannot be asked");
            return played.plugins.get(account)?.includes(app) ? "a kept sign-in" : undefined;
        },
        drop: (account) => {
            played.asked.push(`drop ${account}`);
            played.list = played.list.filter((a) => a.name !== account);
        },
        warn: (...said) => void played.warned.push(...said.map((e) => (e instanceof Error ? e.message : String(e)))),
        forgetKey: async (account) => {
            played.asked.push(`forgetKey ${account}`);
            const says = start.vault?.[account];
            if (says) throw new Error(`the vault ${says}`);
            played.keys.delete(account);
        },
    };
    return Object.assign(played, {
        doors,
        names: () => played.list.map((a) => a.name),
        known: () => [...played.plugins.keys()],
        /** The press, as the page makes it: for the accounts of its list. */
        signOut: () => signOutAll(played.list.map((a) => a.name), doors),
    });
};

describe('"Remove from this browser" (`removeHere`)', () => {
    it("the plugins forgot the account: it leaves the list, and the page says it is no longer on this browser and what brings it back", async () => {
        const b = browser({ plugins: { alice: ["files", "chat"], bob: ["chat"] } });
        const removal = await removeHere("alice", b.doors);
        // FAULT: an account the plugins forgot is not dropped from the list.
        expect(b.names()).toEqual(["bob"]);
        // FAULT: a removal that was made is answered as not made (the page then says "was not removed").
        expect(removalSaid("alice", false, removal, host)).toBe("alice is no longer on this browser. Signing in again brings it back.");
        // FAULT: how the account was held here is not passed on to the sentence.
        expect(removalSaid("alice", true, removal, host)).toBe("alice is no longer on this browser. Its key file brings it back; your passkey cannot.");
        // FAULT: the vault is asked for a key by "Remove" (it touches none).
        expect(b.asked).toEqual(["forget alice", "drop alice"]);
    });

    it("THE PLUGINS' REJECTION IS NOT SWALLOWED: the account stays listed as it was, and the page says it was not removed and where it is still signed in", async () => {
        const b = browser({ plugins: { alice: ["files", "chat", "mail"], bob: ["chat"] }, down: ["chat"] });
        const before = structuredClone(b.list);
        const removal = await removeHere("alice", b.doors);
        // FAULT: the rejection is swallowed again (answered as removed). Or: every app of the record is named, the one
        // that was left before the stop too.
        expect(removal).toEqual({ removed: false, at: ["chat", "mail"] });
        // FAULT: the account is dropped from the list although the plugins did not forget it.
        expect(b.list).toEqual(before);
        // FAULT: the page says "no longer on this browser" of an account that is still signed in; or names no app.
        expect(removalSaid("alice", false, removal, host)).toBe("alice was not removed from this browser: it is still signed in to chat.net.example and mail.net.example.");
        // FAULT: what the plugins said goes nowhere (it is for the console; the screen does not read it).
        expect(b.warned).toEqual(["The session of chat was not ended: its host answered 503. Nothing was changed."]);
    });

    it("no sign-in of it is found among the apps the page can ask about, or the plugins cannot be asked: no app is named", async () => {
        // (The plugins stopped at an app this browser's record does not have.)
        const elsewhere = browser({ plugins: { alice: ["host"] }, down: ["host"], record: { alice: ["chat"] } });
        const removal = await removeHere("alice", elsewhere.doors);
        // FAULT: an app of the record is named without the plugins saying a sign-in is kept there.
        expect(removal).toEqual({ removed: false, at: [] });
        // FAULT: an app is guessed ("one of its apps"), or the sentence ends on a colon.
        expect(removalSaid("alice", false, removal, host)).toBe("alice was not removed from this browser.");
        const deaf = browser({ plugins: { alice: ["chat"] }, down: ["chat"], deaf: true });
        // FAULT: an app the plugins could not be asked about is named as one it is still signed in to; or the question's
        // failure ends the rule with no answer.
        expect(await removeHere("alice", deaf.doors)).toEqual({ removed: false, at: [] });
        // FAULT: with nothing found the account is taken for removed.
        expect(deaf.names()).toEqual(["alice"]);
    });
});

describe('"Sign out of this browser" (`signOutAll`)', () => {
    it("every account is forgotten by the vault and by the plugins: each leaves the list and nobody stayed; FOR EACH THE VAULT'S KEY GOES FIRST", async () => {
        const b = browser({ plugins: { alice: ["files", "chat"], bob: ["chat"] } });
        // FAULT: an account that was forgotten is answered as one that stayed.
        expect(await b.signOut()).toEqual([]);
        // FAULT: an account that was forgotten is not dropped from the list.
        expect(b.names()).toEqual([]);
        // FAULT: the plugins are asked before the vault is; or one of the two is not asked.
        expect(b.asked).toEqual(["forgetKey alice", "forget alice", "drop alice", "forgetKey bob", "forget bob", "drop bob"]);
    });

    it("AN ACCOUNT COULD NOT BE SIGNED OUT OF AN APP: it stays listed as it was and ITS KEY IS GONE ALL THE SAME; the others are forgotten and leave", async () => {
        const b = browser({ plugins: { alice: ["files", "chat", "mail"], bob: ["files"], carol: ["chat"] }, down: ["chat"] });
        const [alice, , carol] = structuredClone(b.list);
        const stayed = await b.signOut();
        // FAULT: the plugins' rejection is swallowed again (nobody stayed, and the page shows its signed-out screen).
        expect(stayed).toEqual([
            { account: "alice", key: false, refused: true, at: ["chat", "mail"] },
            { account: "carol", key: false, refused: true, at: ["chat"] },
        ]);
        // FAULT: an account the plugins did not forget is dropped from the list; or the rule stops at the first that
        // stayed and bob is still listed.
        expect(b.list).toEqual([alice, carol]);
        // FAULT: the vault's key is kept where the plugins rejected.
        expect([...b.keys]).toEqual([]);
        // FAULT: only the first that stayed is named; or the clauses are not joined by "; ".
        expect(notSignedOutWords(stayed, host)).toBe(
            "This browser is not signed out yet: alice is still signed in to chat.net.example and mail.net.example; carol is still signed in to chat.net.example.",
        );
    });

    it("THE SAME PRESS AGAIN GOES ON WITH NO KEY IN THE VAULT, once the app's host can be asked: the account that stayed is forgotten and leaves", async () => {
        const b = browser({ plugins: { alice: ["files", "chat"], bob: ["files"] }, down: ["chat"] });
        await b.signOut();
        // FAULT: the vault's key is kept where the plugins rejected.
        expect([...b.keys]).toEqual([]);
        b.down.clear();
        // FAULT: an account that was forgotten is answered as one that stayed.
        expect(await b.signOut()).toEqual([]);
        // FAULT: the account was dropped from the list at the stop: this press, which is for the accounts of the list,
        // asks the plugins nothing about it, and it stays signed in to chat with nothing on the page saying so.
        expect(b.known()).toEqual([]);
        // FAULT: an account that was forgotten is not dropped from the list.
        expect(b.names()).toEqual([]);
    });

    for (const says of ["refuses", "gives no answer"] as const)
        it(`THE VAULT DID NOT FORGET THE KEY (it ${says}): the account stays listed and its key is said to be still in this browser; the plugins sign it out all the same`, async () => {
            const b = browser({ plugins: { alice: ["chat"], bob: ["files"] }, vault: { alice: says } });
            const stayed = await b.signOut();
            // FAULT: what the vault answered is swallowed, as it was (a warning, and the signed-out screen).
            expect(stayed).toEqual([{ account: "alice", key: true, refused: false, at: [] }]);
            // FAULT: an account whose key is still kept is dropped from the list.
            expect(b.names()).toEqual(["alice"]);
            // FAULT: the plugins are not asked where the vault did not forget (both outcomes are kept).
            expect(b.known()).toEqual([]);
            // FAULT: the key is not named; or the account is said to be still signed in somewhere.
            expect(notSignedOutWords(stayed, host)).toBe("This browser is not signed out yet: alice's key is still in this browser.");
            // FAULT: what the vault said goes nowhere.
            expect(b.warned).toEqual([`the vault ${says}`]);
        });

    it("BOTH: its key is still kept and it is still signed in to an app: both are said, the key's first", async () => {
        const b = browser({ plugins: { alice: ["chat"] }, down: ["chat"], vault: { alice: "refuses" } });
        const stayed = await b.signOut();
        // FAULT: one of the two outcomes is lost where the other failed.
        expect(stayed).toEqual([{ account: "alice", key: true, refused: true, at: ["chat"] }]);
        // FAULT: the sign-in's clause comes first; or one clause is dropped.
        expect(notSignedOutWords(stayed, host)).toBe("This browser is not signed out yet: alice's key is still in this browser; alice is still signed in to chat.net.example.");
    });

    it("the plugins did not forget it and no sign-in of it is found, or they cannot be asked: it could not be removed, and no app is guessed", async () => {
        const b = browser({ plugins: { alice: ["chat"] }, down: ["chat"], deaf: true });
        const stayed = await b.signOut();
        // FAULT: with nothing found the account is taken for forgotten.
        expect(stayed).toEqual([{ account: "alice", key: false, refused: true, at: [] }]);
        // FAULT: an app is guessed ("one of its apps"); or nothing is said of the account.
        expect(notSignedOutWords(stayed, host)).toBe("This browser is not signed out yet: alice could not be removed.");
    });
});

describe("how the apps are named in both sentences", () => {
    it("three and more: commas, and `and` before the last", () => {
        const hosts = ["chat", "mail", "files"].map(host);
        // FAULT: every app is joined by "and", or by commas only.
        expect(notRemovedWords("alice", hosts)).toBe("alice was not removed from this browser: it is still signed in to chat.net.example, mail.net.example and files.net.example.");
    });
});
