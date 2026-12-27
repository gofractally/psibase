// Apps the visitor logged out of, noted by the supervisor's frame for the
// sign-in pages where their records could not be written (left-list.ts).
import { afterAll, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { accountName, accountNumber } from "../../../CommonApi/common/packages/common-lib/src/account-number";
import {
    askerLeft,
    endLeft,
    endOwn,
    forgetAskerLeft,
    forgetKeyStands,
    forgetLeft,
    forgetSignedOut,
    namesIn,
    noteAskerLeft,
    noteKeyStands,
    noteLeft,
    noteLeftByPress,
    noteSignedOut,
    notedSignedOut,
    takeKeyStands,
    takeLeft,
    takeSignedOut,
    takeUpLeft,
} from "./left-list";

/** A name that is stored hashed (its code does not fit the number), and the other way it is written: the text of its number. */
const HASHED = "zzyzx-quartz-vortex-9917";
const HASHED_TEXT = accountName(accountNumber(HASHED));
/** Names of an account that begin with a digit: a readable one, and one that is stored hashed. */
const DIGIT = "1alice";
const DIGIT_HASHED = "4zyzx-quartz-vortex-9917";
const DIGIT_HASHED_TEXT = accountName(accountNumber(DIGIT_HASHED));

describe("the note of apps that were left", () => {
    beforeEach(() => void takeLeft());

    it("is taken once, each app once, in the order left", () => {
        noteLeft("tokens");
        noteLeft("btcwallet");
        noteLeft("tokens");
        expect(takeLeft()).toEqual(["btcwallet", "tokens"]);
        expect(takeLeft()).toEqual([]);
    });

    it("an app noted until its session was ended is dropped from it once it was, and no other is", () => {
        for (const app of ["chat", "files", "ex"]) noteLeft(app);
        forgetLeft("files");
        // (One that was never noted: nothing changes.)
        forgetLeft("tokens");
        expect(takeLeft()).toEqual(["chat", "ex"]);
        noteLeft("chat");
        forgetLeft("chat");
        expect(takeLeft()).toEqual([]);
    });

    it("holds only names of apps", () => {
        noteLeft("Not A Name");
        noteLeft("");
        expect(takeLeft()).toEqual([]);
        expect(namesIn("tokens.<script>.www..tokens.UPPER")).toEqual(["tokens", "www"]);
        expect(namesIn(undefined)).toEqual([]);
    });
});

describe("the note of accounts that signed out of the dock", () => {
    beforeEach(() => {
        takeLeft();
        takeSignedOut();
    });

    it("is taken once, each account once, and is not the note of apps", () => {
        noteSignedOut("alice");
        noteSignedOut("bob");
        noteSignedOut("alice");
        noteLeft("home");
        expect(takeSignedOut()).toEqual(["bob", "alice"]);
        expect(takeSignedOut()).toEqual([]);
        expect(takeLeft()).toEqual(["home"]);
    });

    it("holds only names", () => {
        noteSignedOut("Not A Name");
        noteSignedOut("");
        expect(takeSignedOut()).toEqual([]);
    });

    it("AN ACCOUNT THAT WAS LOGGED IN TO AGAIN IS DROPPED FROM IT (`forgetSignedOut`), and no other is; one that was never noted changes nothing", () => {
        for (const account of ["alice", "bob", "carol"]) noteSignedOut(account);
        forgetSignedOut("bob");
        forgetSignedOut("dave");
        expect(new Set(takeSignedOut())).toEqual(new Set(["alice", "carol"]));
        noteSignedOut("alice");
        forgetSignedOut("alice");
        expect(takeSignedOut()).toEqual([]);
        // (And it is not the note of apps: an app of the same name stays noted.)
        noteLeft("alice");
        noteSignedOut("alice");
        forgetSignedOut("alice");
        expect(takeLeft()).toEqual(["alice"]);
    });

    it("BY THE ACCOUNT'S NUMBER: a name that is stored hashed is dropped by either way it is written, a readable one by its name; what names no account drops nothing", () => {
        expect(HASHED_TEXT).toMatch(/^#[a-z2-7]{13}$/);
        for (const said of [HASHED, HASHED_TEXT]) {
            noteSignedOut(HASHED);
            noteSignedOut("alice");
            forgetSignedOut(said);
            expect(takeSignedOut(), said).toEqual(["alice"]);
        }
        noteSignedOut(HASHED);
        noteSignedOut("alice");
        for (const nobody of ["", "#", "Not A Name", "#aaaaaaaaaaaaa", "alicea", "alic"]) forgetSignedOut(nobody);
        expect(new Set(takeSignedOut())).toEqual(new Set([HASHED, "alice"]));
    });

    // THE NOTE IS ALSO READ WHERE IT IS NOT TAKEN UP (`notedSignedOut`; gofractally/psibase#3409): by every door that
    // admits an account by the sign-in pages' record alone (sign-in/device.ts `inHere`). The frame that signed the
    // account out may keep its record apart from that one, and until a sign-in page starts the note is all there is.
    it("IS READ WITHOUT BEING TAKEN (`notedSignedOut`): true for each account it names, false for any other, AND THE NOTE STANDS AS IT STOOD for the sign-in page that takes it up; taken up, it names nobody", () => {
        for (const account of ["alice", "bob"]) noteSignedOut(account);
        expect(["alice", "bob", "carol", "alic", "alicea"].map(notedSignedOut)).toEqual([true, true, false, false, false]);
        expect(takeSignedOut()).toEqual(["alice", "bob"]);
        expect(["alice", "bob"].map(notedSignedOut)).toEqual([false, false]);
    });

    it("`notedSignedOut` BY THE ACCOUNT'S NUMBER: a name that is stored hashed is found by either way it is written; what names no account is noted as nobody; and an app that was left is no account that signed out", () => {
        noteSignedOut(HASHED);
        noteLeft("alice");
        expect([HASHED, HASHED_TEXT, "alice", "", "#", "Not A Name", "#aaaaaaaaaaaaa"].map(notedSignedOut)).toEqual([true, true, false, false, false, false, false]);
        expect(takeSignedOut()).toEqual([HASHED]);
    });

    // AN ACCOUNT'S NAME, BY THE ONE SHARED RULE FOR ONE (shared-ui account-form.ts): it may begin with a digit, which an
    // app's may not. The note's filter was the app's rule for both: such an account's sign-out was not noted at all.
    it("AN ACCOUNT WHOSE NAME BEGINS WITH A DIGIT IS NOTED AND TAKEN AS ANY OTHER, readable or stored hashed; and dropped by its log-in, by either way a hashed one is written", () => {
        expect(accountName(accountNumber(DIGIT))).toBe(DIGIT);
        expect(DIGIT_HASHED_TEXT).toMatch(/^#[a-z2-7]{13}$/);
        for (const account of [DIGIT, DIGIT_HASHED, "alice", HASHED]) noteSignedOut(account);
        expect(new Set(takeSignedOut())).toEqual(new Set([DIGIT, DIGIT_HASHED, "alice", HASHED]));
        for (const said of [DIGIT_HASHED, DIGIT_HASHED_TEXT]) {
            noteSignedOut(DIGIT);
            noteSignedOut(DIGIT_HASHED);
            forgetSignedOut(said);
            expect(takeSignedOut(), said).toEqual([DIGIT]);
        }
        noteSignedOut(DIGIT);
        forgetSignedOut(DIGIT);
        expect(takeSignedOut()).toEqual([]);
    });

    it("THE NOTE OF APPS TAKES NO SUCH NAME: an app's name begins with a letter (`namesIn`, an app's form unless an account's is asked for)", () => {
        noteLeft(DIGIT);
        noteLeft("chat");
        expect(takeLeft()).toEqual(["chat"]);
        expect(namesIn(`${DIGIT}.chat.${DIGIT_HASHED}`)).toEqual(["chat"]);
        document.cookie = `LEFT=${DIGIT}.files; Path=/`;
        expect(takeLeft()).toEqual(["files"]);
    });

    it("WHAT IS NO ACCOUNT'S NAME BY THAT RULE IS NOT NOTED, and not taken from a value that holds it", () => {
        for (const bad of ["Alice", "a--b", "-a", "a-", "1-", "a".repeat(25), "#ng3ytczr2iiaa", "a b", "alice+1"]) noteSignedOut(bad);
        expect(takeSignedOut()).toEqual([]);
        document.cookie = `OUT=a--b.-a.a-.${DIGIT}.#ng3ytczr2iiaa.alice+1; Path=/`;
        expect(takeSignedOut()).toEqual([DIGIT]);
    });

    // WHAT A VALUE NOBODY HERE WROTE CAN SAY (the cookie's value is read as it stands, whoever put it there).
    it("WHATEVER THE COOKIE HOLDS, WHAT IS TAKEN FROM IT IS NAMES: each once, nothing that is not a name's form, and never more than sixteen", () => {
        document.cookie = `OUT=alice.Bob.evil/example.a b.alice..x-.-x.${"y".repeat(25)}.carol; Path=/`;
        expect(takeSignedOut()).toEqual(["alice", "carol"]);
        document.cookie = `OUT=${Array.from({ length: 40 }, (_, i) => `acct${i}`).join(".")}; Path=/`;
        const taken = takeSignedOut();
        expect(taken).toHaveLength(16);
        expect(taken.at(-1)).toBe("acct39");
        expect(takeSignedOut()).toEqual([]);
    });
});

// gofractally/psibase#3400: the dock's sign-out does all the rest whatever the vault's frame answered, and names the
// account whose key the vault did not say it forgot (host/sign-out.ts `keyNotes`). A third note, by the same rule.
describe("the note of accounts whose key the vault did not say it forgot", () => {
    beforeEach(() => {
        takeLeft();
        takeSignedOut();
        takeKeyStands();
    });

    it("is taken once, each account once, the last noted last; and is neither of the other two notes", () => {
        noteKeyStands("alice");
        noteKeyStands("bob");
        noteKeyStands("alice");
        noteSignedOut("carol");
        noteLeft("home");
        expect(takeKeyStands()).toEqual(["bob", "alice"]);
        expect(takeKeyStands()).toEqual([]);
    });

    it("AN ACCOUNT WHOSE KEY THE VAULT DID FORGET, AT A LATER SIGN-OUT, IS DROPPED FROM IT (`forgetKeyStands`), and no other is; the last to leave takes the note with it", () => {
        for (const account of ["alice", "bob", "carol"]) noteKeyStands(account);
        forgetKeyStands("bob");
        // (One that was never noted, and what names no account: nothing changes.)
        for (const nobody of ["dave", "", "#", "Not A Name", "#aaaaaaaaaaaaa", "alicea", "alic"]) forgetKeyStands(nobody);
        expect(takeKeyStands()).toEqual(["alice", "carol"]);
        noteKeyStands("alice");
        forgetKeyStands("alice");
        expect(takeKeyStands()).toEqual([]);
    });

    it("THAT ITS KEY WAS FORGOTTEN DOES NOT TAKE BACK THAT THE ACCOUNT SIGNED OUT: the note of its sign-out stands", () => {
        noteKeyStands("alice");
        noteSignedOut("alice");
        forgetKeyStands("alice");
        expect(takeSignedOut()).toEqual(["alice"]);
    });

    it("BY THE ACCOUNT'S NUMBER, as the note of a sign-out: a name that is stored hashed is dropped by either way it is written", () => {
        for (const said of [HASHED, HASHED_TEXT]) {
            noteKeyStands(HASHED);
            noteKeyStands("alice");
            forgetKeyStands(said);
            expect(takeKeyStands(), said).toEqual(["alice"]);
        }
    });

    it("AN ACCOUNT WHOSE NAME BEGINS WITH A DIGIT IS NOTED AND TAKEN AS ANY OTHER, readable or stored hashed, and dropped by either way a hashed one is written", () => {
        for (const account of [DIGIT, DIGIT_HASHED, "alice"]) noteKeyStands(account);
        expect(takeKeyStands()).toEqual([DIGIT, DIGIT_HASHED, "alice"]);
        for (const said of [DIGIT_HASHED, DIGIT_HASHED_TEXT]) {
            noteKeyStands(DIGIT);
            noteKeyStands(DIGIT_HASHED);
            forgetKeyStands(said);
            expect(takeKeyStands(), said).toEqual([DIGIT]);
        }
    });

    // (By the one reader of all three notes, `namesIn`: what it does with a long value is held above, for the accounts' note.)
    it("WHATEVER THE COOKIE HOLDS, WHAT IS TAKEN FROM IT IS ACCOUNTS' NAMES: each once, and nothing that is not a name's form", () => {
        document.cookie = `KEYSTANDS=alice.Bob.evil/example.a b.alice..a--b.-x.${DIGIT}.${"y".repeat(25)}.carol; Path=/`;
        expect(takeKeyStands()).toEqual(["alice", DIGIT, "carol"]);
    });
});

// gofractally/psibase#3405: THE STANDING NOTE that an asker of the sign-in probe (the dock) was left. A fourth note of
// this host, by the family's rule, with one difference: NOTHING TAKES IT ONCE. It stands until it is dropped by name.
describe("the standing note of an asker of the sign-in probe that was left", () => {
    beforeEach(() => {
        takeLeft();
        takeSignedOut();
        takeKeyStands();
        // (Nothing takes this note: it is removed here as a browser removes a cookie.)
        document.cookie = "ASKERLEFT=; Path=/; Max-Age=0";
    });

    it("says nothing of a name that was not noted", () => {
        expect(askerLeft("home")).toBe(false);
    });

    it("SAYS IT OF THE NAME THAT WAS NOTED, however often it is asked", () => {
        noteAskerLeft("home");
        expect([askerLeft("home"), askerLeft("home")]).toEqual([true, true]);
    });

    it("BY THE ASKER'S NAME: one that is noted says nothing of another", () => {
        noteAskerLeft("home");
        expect(askerLeft("second")).toBe(false);
    });

    it("IT STANDS WHERE THE APPS' NOTE IS TAKEN", () => {
        noteAskerLeft("home");
        noteLeft("home");
        takeLeft();
        expect(askerLeft("home")).toBe(true);
    });

    it("IT STANDS WHERE THE NOTE OF THE ACCOUNTS THAT SIGNED OUT IS TAKEN", () => {
        noteAskerLeft("home");
        noteSignedOut("alice");
        takeSignedOut();
        expect(askerLeft("home")).toBe(true);
    });

    it("IT STANDS WHERE THE NOTE OF THE ACCOUNTS WHOSE KEY STANDS IS TAKEN", () => {
        noteAskerLeft("home");
        noteKeyStands("alice");
        takeKeyStands();
        expect(askerLeft("home")).toBe(true);
    });

    it("IT STANDS THROUGH A SIGN-IN PAGE'S TAKING UP of what was noted for it", () => {
        noteAskerLeft("home");
        takeUpLeft({ entered: () => [], leave: () => undefined, mark: () => undefined });
        expect(askerLeft("home")).toBe(true);
    });

    it("IS DROPPED BY NAME", () => {
        noteAskerLeft("home");
        forgetAskerLeft("home");
        expect(askerLeft("home")).toBe(false);
    });

    it("a drop by another name leaves it, and a drop that names nobody leaves it", () => {
        noteAskerLeft("home");
        noteAskerLeft("second");
        forgetAskerLeft("second");
        expect(askerLeft("home")).toBe(true);
        forgetAskerLeft(undefined);
        expect(askerLeft("home")).toBe(true);
    });

    it("HOLDS ONLY NAMES OF AN APP'S FORM: an account's name that is no app's is not noted", () => {
        noteAskerLeft(DIGIT);
        expect(askerLeft(DIGIT)).toBe(false);
    });

    it("WHATEVER THE COOKIE HOLDS, it is read as the other notes are: of forty names the last sixteen", () => {
        document.cookie = `ASKERLEFT=${Array.from({ length: 40 }, (_, i) => `app${i}`).join(".")}; Path=/`;
        expect([askerLeft("app0"), askerLeft("app39")]).toEqual([false, true]);
    });

    it("IT IS NONE OF THE OTHER NOTES: noting it adds nothing to them", () => {
        noteAskerLeft("home");
        expect([takeLeft(), takeSignedOut(), takeKeyStands()]).toEqual([[], [], []]);
    });

    it("and dropping it drops nothing of them", () => {
        noteLeft("home");
        noteAskerLeft("home");
        forgetAskerLeft("home");
        expect(takeLeft()).toEqual(["home"]);
    });

    // THE SIGN-IN PAGE'S OWN "Log out" OF AN APP (sign-in/main.ts, the `intent=guest` road: the person pressed there).
    it("AT THE PERSON'S PRESS ON THE SIGN-IN PAGE: the dock is noted as left", () => {
        noteLeftByPress("home");
        expect(askerLeft("home")).toBe(true);
    });

    it("and another app is not: it is no asker", () => {
        noteLeftByPress("chat");
        expect(askerLeft("chat")).toBe(false);
    });
});

describe("what a sign-in page takes up of it into its own record", () => {
    beforeEach(() => {
        takeLeft();
        takeSignedOut();
    });
    /** A record of which app is entered as whom, and the doors over it. */
    const record = (apps: Record<string, string>) => {
        const done = { marked: [] as string[], left: [] as string[] };
        return {
            apps,
            done,
            doors: {
                entered: (account: string) => Object.keys(apps).filter((app) => apps[app] === account),
                leave: (app: string) => void ((apps[app] = ""), done.left.push(app)),
                mark: (account: string) => void done.marked.push(account),
            },
        };
    };

    it("THE DOCK'S SIGN-OUT IS THE PERSON'S: every app the record says is entered as the account that signed out is left, and its session is among those the page ends; another account's app is not", () => {
        noteLeft("home");
        noteSignedOut("alice");
        const r = record({ home: "alice", chat: "alice", tokens: "bob", files: "alice", www: "" });
        expect(takeUpLeft(r.doors)).toEqual(["home", "chat", "files"]);
        expect(r.apps).toEqual({ home: "", chat: "", tokens: "bob", files: "", www: "" });
        expect(r.done.marked).toEqual(["alice"]);
        // The account's note is taken once: a second page marks nobody again. (The apps stay noted until their
        // sessions were ended, and a second page takes them up again: left-list-until-ended.test.ts.)
        expect(takeUpLeft(r.doors)).toEqual(["home", "chat", "files"]);
        expect(r.done.marked).toEqual(["alice"]);
    });

    it("an app that was only left (its own \"Log out\"; or one the dock's sign-out could not end): that app, and nobody is marked", () => {
        noteLeft("chat");
        const r = record({ home: "alice", chat: "alice", files: "alice" });
        expect(takeUpLeft(r.doors)).toEqual(["chat"]);
        expect(r.apps).toEqual({ home: "alice", chat: "", files: "alice" });
        expect(r.done.marked).toEqual([]);
    });

    it("each app once, also where it was both noted and found in the record; nothing noted: nothing is done", () => {
        noteLeft("chat");
        noteSignedOut("alice");
        const r = record({ chat: "alice", files: "alice" });
        expect(takeUpLeft(r.doors)).toEqual(["chat", "files"]);
        // (Also where the record's answer still names an app that was noted. Another scene: nothing stands noted.)
        takeLeft();
        noteLeft("chat");
        noteSignedOut("alice");
        expect(takeUpLeft({ entered: () => ["chat", "files"], leave: () => undefined, mark: () => undefined })).toEqual(["chat", "files"]);
        takeLeft();
        const idle = record({ chat: "alice" });
        expect(takeUpLeft(idle.doors)).toEqual([]);
        expect(idle.apps).toEqual({ chat: "alice" });
        expect(idle.done).toEqual({ marked: [], left: [] });
    });

    it("what the record names that is no app's name is not taken for one", () => {
        noteSignedOut("alice");
        const r = record({ "evil.example/x": "alice", chat: "alice" });
        expect(takeUpLeft(r.doors)).toEqual(["chat"]);
        expect(r.apps).toEqual({ "evil.example/x": "alice", chat: "" });
    });

    it("THE ACCOUNT ALONE IS NOTED (the dock's sign-out, host/sign-out.ts `notes`): its apps are left, the dock among them where the record says it is entered as that account, AND THE DOCK IS LEFT ALONE WHERE SOMEBODY ELSE IS IN IT BY THEN", () => {
        noteSignedOut("alice");
        const r = record({ home: "alice", chat: "alice", tokens: "bob" });
        expect(new Set(takeUpLeft(r.doors))).toEqual(new Set(["home", "chat"]));
        expect(r.apps).toEqual({ home: "", chat: "", tokens: "bob" });
        // (Carol came to the dock since, by no sign-in page: the record names her there once her arrival was settled.)
        // (Another scene: only the account is noted, and no app stands noted from the one above.)
        takeLeft();
        noteSignedOut("alice");
        const later = record({ home: "carol", chat: "alice", tokens: "bob" });
        expect(takeUpLeft(later.doors)).toEqual(["chat"]);
        expect(later.apps).toEqual({ home: "carol", chat: "", tokens: "bob" });
        expect(later.done.marked).toEqual(["alice"]);
    });

    // WHAT TAKING A NOTE UP CAN DO, WHOEVER WROTE IT: leave apps and mark accounts. The doors it is given are those
    // three and no other; each is called only with what the note or the record named.
    it("A NOTE OF AN ACCOUNT THE RECORD DOES NOT KNOW leaves no app; it is given to `mark`, which lists nobody new (sign-in/signed-out.test.ts)", () => {
        noteSignedOut("mallory");
        const r = record({ home: "alice", tokens: "bob" });
        expect(takeUpLeft(r.doors)).toEqual([]);
        expect(r.apps).toEqual({ home: "alice", tokens: "bob" });
        expect(r.done).toEqual({ marked: ["mallory"], left: [] });
    });
});

describe("the sessions a sign-in page then ends (`endLeft`)", () => {
    beforeEach(() => {
        takeLeft();
        takeSignedOut();
    });
    /** `kept`: the apps whose host keeps its session. `unknown`: those the page's key store does not know. */
    const world = (kept: string[] = [], unknown: string[] = []) => {
        const done = { logout: [] as string[], drop: [] as string[] };
        return {
            done,
            logout: async (app: string) => {
                done.logout.push(app);
                if (unknown.includes(app)) throw new Error("the key store knows no such app");
            },
            drop: async (app: string) => {
                done.drop.push(app);
                if (kept.includes(app)) throw new Error("the app's host kept its session (503)");
            },
        };
    };

    it("EACH APP'S HOST IS TOLD TO DROP ITS SESSION, after the page's key store's part for it, and also where the key store knew nothing of it", async () => {
        const w = world([], ["files"]);
        expect(await endLeft(["home", "chat", "files"], w)).toEqual([]);
        expect(w.done).toEqual({ logout: ["home", "chat", "files"], drop: ["home", "chat", "files"] });
        expect(takeLeft()).toEqual([]);
    });

    it("a page that cannot call the plugins (no session of its own) has the hosts drop theirs all the same", async () => {
        const w = world();
        expect(await endLeft(["chat", "files"], { drop: w.drop })).toEqual([]);
        expect(w.done).toEqual({ logout: [], drop: ["chat", "files"] });
    });

    it("ONE WHOSE HOST KEPT ITS SESSION IS NOT DROPPED FROM THE LIST: the others are ended, and that app is noted again for the next sign-in page", async () => {
        const w = world(["chat"]);
        expect(await endLeft(["home", "chat", "files"], w)).toEqual(["chat"]);
        expect(w.done.drop).toEqual(["home", "chat", "files"]);
        // (The next page takes it up as an app that was left, and tries again; then nothing is noted any more.)
        expect(takeLeft()).toEqual(["chat"]);
        expect(await endLeft(["chat"], world())).toEqual([]);
        expect(takeLeft()).toEqual([]);
    });
});

describe("this host's own session, where it is a signed-out account's (`endOwn`)", () => {
    /** `marked`: the accounts the record marks as signed out. `entered`: who the page's key store has this host entered as (an Error: it cannot be read). `fails`: the key store's part is not done. */
    const world = (marked: string[], entered: string | undefined | Error, fails = false) => {
        const done = { read: 0, logout: 0 };
        return {
            done,
            signedOut: () => marked,
            entered: async () => {
                ++done.read;
                if (entered instanceof Error) throw entered;
                return entered;
            },
            logout: async () => {
                ++done.logout;
                if (fails) throw new Error("the host did not answer");
            },
        };
    };

    it("ENTERED AS AN ACCOUNT THE RECORD MARKS AS SIGNED OUT: this host is logged out in the page's key store, once, and the account is answered", async () => {
        const w = world(["alice"], "alice");
        expect(await endOwn(w)).toBe("alice");
        expect(w.done).toEqual({ read: 1, logout: 1 });
    });

    it("whichever of the marked accounts it is, not the first alone", async () => {
        const w = world(["alice", "carol", "dave"], "dave");
        expect(await endOwn(w)).toBe("dave");
        expect(w.done.logout).toBe(1);
    });

    it("ENTERED AS AN ACCOUNT THAT IS NOT MARKED: that session is its own, and stands", async () => {
        const w = world(["alice"], "bob");
        expect(await endOwn(w)).toBeUndefined();
        expect(w.done).toEqual({ read: 1, logout: 0 });
    });

    it("entered as nobody: nothing is logged out", async () => {
        const w = world(["alice"], undefined);
        expect(await endOwn(w)).toBeUndefined();
        expect(w.done).toEqual({ read: 1, logout: 0 });
    });

    it("NOBODY IS MARKED: the key store is not even read, whoever this host is entered as", async () => {
        const w = world([], "alice");
        expect(await endOwn(w)).toBeUndefined();
        expect(w.done).toEqual({ read: 0, logout: 0 });
    });

    it("IT COULD NOT BE ENDED: said, not swallowed (the page says so in its console, and the next page finds it again)", async () => {
        const w = world(["alice"], "alice", true);
        await expect(endOwn(w)).rejects.toThrow(/the host did not answer/);
        expect(w.done.logout).toBe(1);
    });

    it("WHO IT IS ENTERED AS COULD NOT BE READ: that is not nobody, and it is not a reason to log anybody out", async () => {
        const w = world(["alice"], new Error("the record does not open"));
        await expect(endOwn(w)).rejects.toThrow(/the record does not open/);
        expect(w.done.logout).toBe(0);
    });
});

// WHO CAN WRITE THE NOTES. All four are cookies of the supervisor's host ALONE: the `__Host-` name, which a browser takes
// only with `Secure`, `Path=/` and NO `Domain` (so no other host of the network, an app's among them, can set one
// that this host is sent), and `SameSite=Strict`. What a browser does with those is the browser's; what is held
// here is that this is exactly what is written, on an origin that is served securely. (The cookies are kept by a jar
// of this file's, which keeps each line's name and value and removes a name written with `Max-Age=0`.)
describe("the notes as they are written on a secure origin", () => {
    const written: string[] = [];
    const jar = new Map<string, string>();
    let list: typeof import("./left-list");
    const happy = (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM;
    const was = window.location.href;
    beforeAll(async () => {
        happy.setURL("https://supervisor.net.test/sign-in.html");
        vi.resetModules();
        list = await import("./left-list");
        Object.defineProperty(document, "cookie", {
            configurable: true,
            get: () => [...jar].map(([name, value]) => `${name}=${value}`).join("; "),
            set: (line: string) => {
                written.push(line);
                const [pair, ...attributes] = line.split("; ");
                const at = pair.indexOf("=");
                if (attributes.includes("Max-Age=0")) jar.delete(pair.slice(0, at));
                else jar.set(pair.slice(0, at), pair.slice(at + 1));
            },
        });
    });
    afterAll(() => {
        delete (document as unknown as { cookie?: string }).cookie;
        happy.setURL(was);
        vi.resetModules();
    });
    beforeEach(() => void (written.length = 0));

    it("THE ACCOUNT'S NOTE: `__Host-OUT`, this host's only, kept thirty days; taken up, it is removed the same way", () => {
        list.noteSignedOut("alice");
        expect(written).toEqual(["__Host-OUT=alice; Path=/; SameSite=Strict; Secure; Max-Age=2592000"]);
        expect(list.takeSignedOut()).toEqual(["alice"]);
        expect(written.at(-1)).toBe("__Host-OUT=; Path=/; SameSite=Strict; Secure; Max-Age=0");
        expect(list.takeSignedOut()).toEqual([]);
    });

    it("dropped for an account that logged in again: the same cookie, written with the accounts that stay, or removed", () => {
        list.noteSignedOut("alice");
        list.noteSignedOut("bob");
        written.length = 0;
        list.forgetSignedOut("alice");
        expect(written).toEqual(["__Host-OUT=bob; Path=/; SameSite=Strict; Secure; Max-Age=2592000"]);
        list.forgetSignedOut("bob");
        expect(written.at(-1)).toBe("__Host-OUT=; Path=/; SameSite=Strict; Secure; Max-Age=0");
    });

    it("THE APPS' NOTE: `__Host-LEFT`, the same", () => {
        list.noteLeft("chat");
        expect(written).toEqual(["__Host-LEFT=chat; Path=/; SameSite=Strict; Secure; Max-Age=2592000"]);
        expect(list.takeLeft()).toEqual(["chat"]);
        expect(written.at(-1)).toBe("__Host-LEFT=; Path=/; SameSite=Strict; Secure; Max-Age=0");
    });

    // gofractally/psibase#3400.
    it("THE NOTE OF AN ACCOUNT WHOSE KEY STANDS: `__Host-KEYSTANDS`, the same; what is no account's name is not written into it; dropped or taken up, it is written with the accounts that stay, or removed", () => {
        list.noteKeyStands("alice");
        expect(written).toEqual(["__Host-KEYSTANDS=alice; Path=/; SameSite=Strict; Secure; Max-Age=2592000"]);
        list.noteKeyStands("Not A Name");
        expect(written.at(-1)).toBe("__Host-KEYSTANDS=alice; Path=/; SameSite=Strict; Secure; Max-Age=2592000");
        list.noteKeyStands("bob");
        written.length = 0;
        list.forgetKeyStands("alice");
        expect(written).toEqual(["__Host-KEYSTANDS=bob; Path=/; SameSite=Strict; Secure; Max-Age=2592000"]);
        list.takeKeyStands();
        expect(written.at(-1)).toBe("__Host-KEYSTANDS=; Path=/; SameSite=Strict; Secure; Max-Age=0");
    });

    // gofractally/psibase#3405.
    it("THE STANDING NOTE OF AN ASKER THAT WAS LEFT: `__Host-ASKERLEFT`, the same", () => {
        list.noteAskerLeft("home");
        expect(written).toEqual(["__Host-ASKERLEFT=home; Path=/; SameSite=Strict; Secure; Max-Age=2592000"]);
    });

    it("dropped by name, it is removed as the others are", () => {
        list.noteAskerLeft("home");
        list.forgetAskerLeft("home");
        expect(written.at(-1)).toBe("__Host-ASKERLEFT=; Path=/; SameSite=Strict; Secure; Max-Age=0");
    });
});
