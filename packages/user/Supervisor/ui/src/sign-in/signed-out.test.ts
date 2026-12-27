// The mark "signed out of the dock" on ONE account of this browser's record (device.ts), and how it is cleared.
import { beforeEach, describe, expect, it } from "vitest";

import { accountName, accountNumber } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { noteSignedOut, takeSignedOut } from "../left-list";
import {
    accountFor,
    appsEnteredAs,
    dropFromDevice,
    dropPendingName,
    inHere,
    loadDevice,
    markSignedOut,
    noteCredential,
    notePasskey,
    notePending,
    noteTerminal,
    rememberChoice,
    rememberOnDevice,
    sameAccount,
    setCurrent,
    signedInAs,
    signedOutHere,
    withSignedOut,
} from "./device";

/** A name that is stored hashed (its code does not fit the number), and the other way it is written: the text of its number. */
const HASHED = "zzyzx-quartz-vortex-9917";
const HASHED_TEXT = accountName(accountNumber(HASHED));

const KEY = "psibase.accounts.v1";
const keep = (record: unknown) => window.localStorage.setItem(KEY, JSON.stringify(record));
const kept = () => JSON.parse(window.localStorage.getItem(KEY) ?? "{}");

const two = () => ({
    current: "alice1",
    accounts: [
        { name: "alice1", sequence: 0, credentialId: "aa" },
        { name: "bobby2", sequence: 0, credentialId: "bb", held: false },
    ],
    apps: { home: "alice1" },
});

describe("the mark of an account that signed out of the dock", () => {
    beforeEach(() => window.localStorage.clear());

    it("is put on that ONE account; the other account, who is current, and the apps are as they were", () => {
        keep(two());
        markSignedOut("alice1", true);
        const expected = two();
        (expected.accounts[0] as Record<string, unknown>).signedOut = true;
        expect(kept()).toEqual(expected);
        expect(loadDevice().accounts.map((a) => a.signedOut)).toEqual([true, undefined]);
    });

    it("is taken away again by a log-in, leaving no trace and nothing else changed", () => {
        keep(two());
        markSignedOut("alice1", true);
        markSignedOut("bobby2", true);
        markSignedOut("alice1", false);
        const expected = two();
        (expected.accounts[1] as Record<string, unknown>).signedOut = true;
        expect(kept()).toEqual(expected);
        expect("signedOut" in kept().accounts[0]).toBe(false);
    });

    it("IS WHAT THE FRAME ASKS BEFORE IT TAKES ANYTHING UP (`signedOutHere`): true for that account only, false again after a log-in, false for a name not listed", () => {
        keep(two());
        expect([signedOutHere("alice1"), signedOutHere("bobby2")]).toEqual([false, false]);
        markSignedOut("alice1", true);
        expect([signedOutHere("alice1"), signedOutHere("bobby2"), signedOutHere("carol3")]).toEqual([true, false, false]);
        markSignedOut("alice1", false);
        expect(signedOutHere("alice1")).toBe(false);
    });

    it("is not `held === false`: an account that signed out keeps what the record says of its key", () => {
        const record = withSignedOut(loadDeviceOf(two()), "alice1", true);
        expect(record.accounts[0].held).toBeUndefined();
        expect(withSignedOut(record, "bobby2", true).accounts[1].held).toBe(false);
    });

    it("adds no account: a name this browser does not list is not written", () => {
        keep(two());
        markSignedOut("carol3", true);
        expect(kept()).toEqual(two());
    });
});

// THE NOTE OF A SIGN-OUT IS DROPPED BY A LOG-IN (../left-list.ts `forgetSignedOut`): the frame under the dock's page
// notes every sign-out of the dock, and a page that was open before can log the account in again while the note stands.
describe("an account that is logged in to again is no longer noted as signed out", () => {
    beforeEach(() => {
        window.localStorage.clear();
        takeSignedOut();
    });

    it("the note of THAT account is dropped with its mark, and another account's note stays", () => {
        keep(two());
        markSignedOut("alice1", true);
        noteSignedOut("alice1");
        noteSignedOut("bobby2");
        markSignedOut("alice1", false);
        expect(signedOutHere("alice1")).toBe(false);
        expect(takeSignedOut()).toEqual(["bobby2"]);
    });

    it("ALSO WHERE THE RECORD HAS NO MARK TO REMOVE (kept apart from the frame that signed it out, this page never took the note up), and where the record does not list the account at all", () => {
        keep(two());
        noteSignedOut("alice1");
        noteSignedOut("carol3");
        markSignedOut("alice1", false);
        markSignedOut("carol3", false);
        expect(takeSignedOut()).toEqual([]);
        expect(kept()).toEqual(two());
    });

    it("MARKING AN ACCOUNT AS SIGNED OUT DROPS NO NOTE: only the log-in does", () => {
        keep(two());
        noteSignedOut("alice1");
        noteSignedOut("bobby2");
        markSignedOut("alice1", true);
        expect(new Set(takeSignedOut())).toEqual(new Set(["alice1", "bobby2"]));
    });
});

// WHO IS IN (gofractally/psibase#3409). An account the dock signed out stays listed, and its record may still say that
// its key is held: IT IS IN AGAIN ONLY BY ITS OWN LOG-IN ON THE SIGN-IN PAGE. One rule says who is in, `inHere`, and
// the three that admit an account ask it: `signedInAs` (here), the switching page (switch.test.ts) and the chooser's
// own entering (account-rows.test.ts).
describe("whether an account is in on this browser (`inHere`): held, and not signed out by the dock", () => {
    beforeEach(() => {
        window.localStorage.clear();
        takeSignedOut();
    });

    it("IN: listed with its key and no mark. Not in: listed with no key here, and a name that is not listed", () => {
        keep(two());
        expect([inHere("alice1"), inHere("bobby2"), inHere("carol3")]).toEqual([true, false, false]);
    });

    it("NOT IN ONCE THE DOCK SIGNED IT OUT, though the record still says its key is held", () => {
        keep(two());
        markSignedOut("alice1", true);
        expect([inHere("alice1"), loadDevice().accounts[0].held]).toEqual([false, undefined]);
    });

    // THE DOCK'S WORD WHERE THE RECORD COULD NOT BE WRITTEN (../left-list.ts `notedSignedOut`): the frame that signed
    // the account out keeps its record apart from this one, and no sign-in page has started since to take the note up.
    it("NOT IN WHERE THE NOTE OF ITS SIGN-OUT STANDS AND THIS RECORD HAS NO MARK. The note is read and LEFT, and the record is not written: taking it up is the sign-in page's, as it starts", () => {
        keep(two());
        noteSignedOut("alice1");
        expect({ in: inHere("alice1"), marked: signedOutHere("alice1"), record: kept(), noted: takeSignedOut() }).toEqual({ in: false, marked: false, record: two(), noted: ["alice1"] });
    });

    it("THE NOTE OF ANOTHER ACCOUNT'S SIGN-OUT changes nothing for one that is in", () => {
        keep({ ...two(), accounts: [two().accounts[0], { name: "bobby2", sequence: 0, credentialId: "bb" }] });
        noteSignedOut("bobby2");
        expect([inHere("alice1"), inHere("bobby2")]).toEqual([true, false]);
    });

    it("BY THE ACCOUNT'S NUMBER: a note that writes a hashed name the other way than this record does names the same account", () => {
        keep({ current: HASHED_TEXT, accounts: [{ name: HASHED_TEXT, sequence: 0 }, { name: "alice1", sequence: 0 }], apps: {} });
        expect([inHere(HASHED_TEXT), inHere("alice1")]).toEqual([true, true]);
        noteSignedOut(HASHED);
        expect([inHere(HASHED_TEXT), inHere("alice1")]).toEqual([false, true]);
    });

    it("IN AGAIN BY ITS OWN LOG-IN, which writes its entry anew as held and drops the note (`rememberOnDevice`); the other account, whose note stands, is not", () => {
        keep({ ...two(), accounts: [two().accounts[0], { name: "bobby2", sequence: 0, credentialId: "bb" }] });
        noteSignedOut("alice1");
        noteSignedOut("bobby2");
        rememberOnDevice({ name: "alice1", ownerSeq: "0", activeSeq: "0" }, false);
        expect([inHere("alice1"), inHere("bobby2")]).toEqual([true, false]);
    });
});

describe("who this browser is signed in as (`signedInAs`), which is who the wallet, the network's front page and the dock are entered as while none is chosen for them (`accountFor`)", () => {
    beforeEach(() => {
        window.localStorage.clear();
        takeSignedOut();
    });

    /** Two accounts with their keys, alice1 in front; no app has an account chosen for it. */
    const both = () => ({
        current: "alice1",
        accounts: [
            { name: "alice1", sequence: 0, credentialId: "aa" },
            { name: "bobby2", sequence: 0, credentialId: "bb" },
        ],
        apps: {},
    });
    const doors = () => [signedInAs(), accountFor("tokens"), accountFor("www"), accountFor("home")];

    it("the account in front, while it is in", () => {
        keep(both());
        expect(doors()).toEqual(["alice1", "alice1", "alice1", "alice1"]);
    });

    it("NOBODY ONCE THE DOCK SIGNED THAT ACCOUNT OUT: not that account, whose key the record still says is held, and not the other one, who is in", () => {
        keep(both());
        markSignedOut("alice1", true);
        expect(doors()).toEqual([undefined, undefined, undefined, undefined]);
    });

    it("ANOTHER account's sign-out changes nothing for the one in front", () => {
        keep(both());
        markSignedOut("bobby2", true);
        expect(doors()).toEqual(["alice1", "alice1", "alice1", "alice1"]);
    });

    it("NOBODY WHERE THE NOTE OF THAT ACCOUNT'S SIGN-OUT STANDS AND THIS RECORD HAS NO MARK (the dock's word, not yet taken up): not that account and not the other one; the note is left", () => {
        keep(both());
        noteSignedOut("alice1");
        expect({ doors: doors(), noted: takeSignedOut() }).toEqual({ doors: [undefined, undefined, undefined, undefined], noted: ["alice1"] });
    });

    it("THE NOTE OF ANOTHER ACCOUNT'S SIGN-OUT changes nothing for the one in front", () => {
        keep(both());
        noteSignedOut("bobby2");
        expect(doors()).toEqual(["alice1", "alice1", "alice1", "alice1"]);
    });
});

// WHO IS IN FRONT IS WHAT THE RECORD HAS STORED, NEVER A READER'S GUESS. Where the record stores nobody who is listed,
// `loadDevice` answers its readers the first account (the accounts' page selects it, the foot names it). A write that
// carried the loaded record over stored that guess, and `signedInAs` then answered it: the account in front removed
// from this browser, one such write, and the wallet, the network's front page and the dock were entered as the next
// account in the list, with no log-in and no switch.
describe("the account in front was removed from this browser (`dropFromDevice`): nobody is in front, and no later write of the record puts the next account there", () => {
    /** Three accounts with their keys, alice1 in front; no app has an account chosen for it. And alice1 removed. */
    beforeEach(() => {
        window.localStorage.clear();
        takeSignedOut();
        keep({
            current: "alice1",
            accounts: [
                { name: "alice1", sequence: 0, credentialId: "aa" },
                { name: "bobby2", sequence: 0, credentialId: "bb" },
                { name: "carol3", sequence: 0, credentialId: "cc" },
            ],
            apps: {},
        });
        dropFromDevice("alice1");
    });
    const doors = () => [signedInAs(), accountFor("tokens"), accountFor("www"), accountFor("home")];
    const NOBODY = [undefined, undefined, undefined, undefined];

    it("straight after the removal: nobody at any door and nobody stored, while the record as its readers get it names the first account left", () => {
        expect({ doors: doors(), stored: kept().current, readers: loadDevice().current }).toEqual({ doors: NOBODY, stored: undefined, readers: "bobby2" });
    });

    it.each<[string, () => void]>([
        ["an app's choice is recorded (`rememberChoice`)", () => rememberChoice("chat", "carol3")],
        ["another account is removed (`dropFromDevice`)", () => dropFromDevice("carol3")],
        ["an account is marked as signed out of the dock (`markSignedOut`)", () => markSignedOut("carol3", true)],
        ["what opened an account is noted (`noteCredential`)", () => noteCredential("carol3", "c2", false)],
        ["a terminal is noted for an account (`noteTerminal`)", () => noteTerminal("carol3", "0", 1)],
        ["a sign-up's name is noted (`notePending`)", () => notePending("dave44")],
        ["a sign-up's name is dropped (`dropPendingName`)", () => dropPendingName()],
        ["the passkey's holder is noted (`notePasskey`)", () => notePasskey({ displayName: "A" })],
        ["a listed account's entry is written anew, not as the one in front (`rememberOnDevice`)", () => rememberOnDevice({ name: "carol3", ownerSeq: "1", activeSeq: "1" }, false)],
        ["an account is brought here, not as the one in front (`rememberOnDevice`)", () => rememberOnDevice({ name: "dave44", ownerSeq: "0", activeSeq: "0" }, false)],
    ])("STILL NOBODY once %s", (_what, write) => {
        write();
        expect({ doors: doors(), stored: kept().current }).toEqual({ doors: NOBODY, stored: undefined });
    });

    it("a stored name that is not listed is nobody in front either, and a write does not keep it for the day its account is listed again", () => {
        keep({ current: "alice1", accounts: [{ name: "bobby2", sequence: 0, credentialId: "bb" }], apps: {} });
        rememberChoice("chat", "bobby2");
        expect({ doors: doors(), stored: kept().current }).toEqual({ doors: NOBODY, stored: undefined });
    });

    it("a switch to an account puts it in front (`setCurrent`)", () => {
        setCurrent("carol3");
        expect(doors()).toEqual(["carol3", "carol3", "carol3", "carol3"]);
    });

    it("so does an entry written as the one in front (`rememberOnDevice`, a log-in)", () => {
        rememberOnDevice({ name: "carol3", ownerSeq: "0", activeSeq: "0" }, true);
        expect(doors()).toEqual(["carol3", "carol3", "carol3", "carol3"]);
    });

    it("and the first account brought to a browser that lists none is in front, as before, written as the one in front or not", () => {
        dropFromDevice("bobby2");
        dropFromDevice("carol3");
        rememberOnDevice({ name: "dave44", ownerSeq: "0", activeSeq: "0" }, false);
        expect({ doors: doors(), listed: loadDevice().accounts.map((a) => a.name) }).toEqual({ doors: ["dave44", "dave44", "dave44", "dave44"], listed: ["dave44"] });
    });
});

// THE MECHANISM. Every road that brings an account's key to this browser writes its entry ANEW through
// `rememberOnDevice`: a log-in with the passkey or with the secret key typed, a key file, a recovery, the passkey's
// list, a signing key replaced on the accounts' page. The entry written anew has no mark; and WRITTEN AS HELD, THE NOTE
// OF THE ACCOUNT'S SIGN-OUT IS DROPPED WITH IT (../left-list.ts `forgetSignedOut`): a sign-in page that was open before
// the sign-out can bring the key in while the note stands, and the next page to start would mark the account again.
describe("an entry written anew (`rememberOnDevice`) for an account the dock signed out", () => {
    beforeEach(() => {
        window.localStorage.clear();
        takeSignedOut();
    });

    const anew = { name: "alice1", ownerSeq: "0", activeSeq: "0" };
    /** alice1 and bobby2, both marked and both noted as signed out. */
    const out = () => {
        keep({
            current: "alice1",
            accounts: [
                { name: "alice1", ownerSeq: "0", activeSeq: "0", credentialId: "aa", signedOut: true },
                { name: "bobby2", ownerSeq: "0", activeSeq: "0", credentialId: "bb", signedOut: true },
            ],
            apps: {},
        });
        noteSignedOut("alice1");
        noteSignedOut("bobby2");
    };

    it("WRITTEN AS HELD: its mark is gone and it is in; the other account's mark stays", () => {
        out();
        rememberOnDevice(anew, false);
        expect([inHere("alice1"), signedOutHere("alice1"), signedOutHere("bobby2")]).toEqual([true, false, true]);
    });

    it("WRITTEN AS HELD: THE NOTE OF ITS SIGN-OUT IS DROPPED, and the other account's note stays", () => {
        out();
        rememberOnDevice(anew, false);
        expect(takeSignedOut()).toEqual(["bobby2"]);
    });

    it("WRITTEN AS NOT HELD (its keys were replaced; it is paused or frozen): its mark is gone too, and it is not in", () => {
        out();
        rememberOnDevice(anew, false, false);
        expect([inHere("alice1"), signedOutHere("alice1")]).toEqual([false, false]);
    });

    it("WRITTEN AS NOT HELD: THE NOTE STAYS: nothing logged the account in", () => {
        out();
        rememberOnDevice(anew, false, false);
        expect(new Set(takeSignedOut())).toEqual(new Set(["alice1", "bobby2"]));
    });

    it("NOTING THAT A TERMINAL WAS HANDED ITS KEY (`noteTerminal`) IS NO LOG-IN: the entry is kept with its mark, it is not in, and its note stays", () => {
        out();
        noteTerminal("alice1", "0", 1_700_000_000);
        expect({ entry: loadDevice().accounts.find((a) => a.name === "alice1"), in: inHere("alice1"), noted: new Set(takeSignedOut()) }).toEqual({
            entry: { name: "alice1", ownerSeq: "0", activeSeq: "0", credentialId: "aa", signedOut: true, terminal: { at: 1_700_000_000, activeSeq: "0" } },
            in: false,
            noted: new Set(["alice1", "bobby2"]),
        });
    });
});

// BY THE ACCOUNT'S NUMBER (`sameAccount`). The note names an account as the frame knew it; the record may name the
// same account the other way a hashed name is written. Each case is held for a readable name and for a hashed one.
describe("accounts are told apart by their number, not by their text", () => {
    beforeEach(() => {
        window.localStorage.clear();
        takeSignedOut();
    });

    it("the two ways a hashed name is written are one account; a readable name is itself only; what names no account equals nothing, itself included", () => {
        expect(HASHED_TEXT).toMatch(/^#[a-z2-7]{13}$/);
        expect(sameAccount(HASHED, HASHED_TEXT)).toBe(true);
        expect(sameAccount(HASHED_TEXT, HASHED)).toBe(true);
        expect(sameAccount(HASHED, HASHED)).toBe(true);
        expect(sameAccount("alice1", "alice1")).toBe(true);
        expect(sameAccount("alice1", "alice")).toBe(false);
        expect(sameAccount("alice1", HASHED_TEXT)).toBe(false);
        for (const nobody of ["", "Not A Name", "#", undefined, null, 7]) {
            expect(sameAccount(nobody, nobody), String(nobody)).toBe(false);
            expect(sameAccount(nobody, "alice1"), String(nobody)).toBe(false);
            expect(sameAccount("alice1", nobody), String(nobody)).toBe(false);
        }
    });

    for (const [kind, noted, recorded] of [
        ["a readable name", "alice1", "alice1"],
        ["a hashed name, written the same way in both", HASHED, HASHED],
        ["a hashed name the record writes as the text of its number", HASHED, HASHED_TEXT],
        ["a hashed name the record spells and the asker writes as the text of its number", HASHED_TEXT, HASHED],
    ] as const) {
        it(`${kind}: the apps the record says are entered as it are found, it is marked in the record UNDER THE RECORD'S OWN TEXT, and the log-in takes the mark away`, () => {
            const record = () => ({ current: "bobby2", accounts: [{ name: recorded, sequence: 0 }, { name: "bobby2", sequence: 0 }], apps: { home: recorded, chat: recorded, tokens: "bobby2", www: "" } });
            keep(record());
            expect(new Set(appsEnteredAs(noted))).toEqual(new Set(["home", "chat"]));
            expect(appsEnteredAs("bobby2")).toEqual(["tokens"]);
            markSignedOut(noted, true);
            const marked = record();
            (marked.accounts[0] as Record<string, unknown>).signedOut = true;
            expect(kept()).toEqual(marked);
            markSignedOut(noted, false);
            expect(kept()).toEqual(record());
        });
    }

    it("an app that was left (the empty name) and an entry that is no text are nobody's: found for no account, the hashed one included", () => {
        keep({ ...two(), apps: { www: "", odd: 7, home: "alice1" } });
        for (const account of ["", HASHED, HASHED_TEXT, "bobby2"]) expect(appsEnteredAs(account), account).toEqual([]);
    });
});

describe("the apps this browser's record says are entered as an account", () => {
    beforeEach(() => window.localStorage.clear());

    it("are those whose entry is that account: not another account's, not one that was left, and none for no account or no record", () => {
        keep({ ...two(), apps: { home: "alice1", chat: "alice1", tokens: "bobby2", www: "" } });
        expect(appsEnteredAs("alice1")).toEqual(["home", "chat"]);
        expect(appsEnteredAs("bobby2")).toEqual(["tokens"]);
        expect(appsEnteredAs("carol3")).toEqual([]);
        expect(appsEnteredAs("")).toEqual([]);
        window.localStorage.clear();
        expect(appsEnteredAs("alice1")).toEqual([]);
    });
});

function loadDeviceOf(record: unknown) {
    keep(record);
    return loadDevice();
}
