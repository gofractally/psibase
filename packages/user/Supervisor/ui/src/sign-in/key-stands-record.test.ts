// gofractally/psibase#3400: THE ACCOUNTS WHOSE KEY THE VAULT DID NOT SAY IT FORGOT WHEN THEY SIGNED OUT OF THE DOCK, on
// the sign-in pages' side: the record's list `keyStands` (device.ts `keyStandsAccounts`, `markKeyStands`), read by the
// one reader the frame that writes it has too (host/sign-out.ts `keyStandsIn`).
//
// NAMES BESIDE `accounts`, NOT A MARK ON AN ENTRY: the list outlives every road that writes an entry anew or drops it,
// and names an account whether this browser lists it or not. A name leaves it where the vault said it forgot the key,
// or where the account was logged in to again here.
import { beforeEach, describe, expect, it } from "vitest";

import { accountName, accountNumber } from "../../../../CommonApi/common/packages/common-lib/src/account-number";
import { recordArrival } from "../arrived-list";
import { keyStandsIn } from "../host/sign-out";
import { noteKeyStands, takeKeyStands } from "../left-list";
import { dropFromDevice, keyStandsAccounts, markKeyStands, markSignedOut, rememberChoice, rememberOnDevice } from "./device";

/** A name that is stored hashed (its code does not fit the number), and the other way it is written: the text of its number. */
const HASHED = "zzyzx-quartz-vortex-9917";
const HASHED_TEXT = accountName(accountNumber(HASHED));

const KEY = "psibase.accounts.v1";
const keep = (record: unknown) => window.localStorage.setItem(KEY, JSON.stringify(record));
const kept = () => JSON.parse(window.localStorage.getItem(KEY) ?? "{}");

const two = () => ({
    current: "alice1",
    accounts: [
        { name: "alice1", ownerSeq: "0", activeSeq: "0", credentialId: "aa" },
        { name: "bobby2", ownerSeq: "0", activeSeq: "0", credentialId: "bb", held: false },
    ],
    apps: { home: "alice1" },
});

beforeEach(() => {
    window.localStorage.clear();
    takeKeyStands();
});

describe("who a record's list `keyStands` names (`keyStandsIn`)", () => {
    it("AN ACCOUNT'S NAMES ONLY, EACH ONCE, in the list's order", () => {
        // FAULT: a name is answered twice (the vault asked twice for it), or what is no account's name is answered (and asked of the vault).
        expect(keyStandsIn(["bobby2", 7, "alice1", "bobby2", "", "Not A Name", null, "9lives", { name: "carol3" }])).toEqual(["bobby2", "alice1", "9lives"]);
    });

    it("WHAT IS FOUND THERE THAT IS NO LIST names nobody", () => {
        // FAULT: a text, or an object with numbered fields, is read as a list.
        expect([keyStandsIn("alice1"), keyStandsIn({ 0: "alice1", length: 1 }), keyStandsIn(undefined), keyStandsIn(null)]).toEqual([[], [], [], []]);
    });
});

describe("the sign-in pages' record names an account as one whose key stands (`markKeyStands`, `keyStandsAccounts`)", () => {
    it("NAMED: in the list beside `accounts`, and nothing else of the record changes", () => {
        keep(two());
        markKeyStands("alice1", true);
        // FAULT: the name is written on the entry, or the entry, who is in front or the apps are touched.
        expect(kept()).toEqual({ ...two(), keyStands: ["alice1"] });
        expect(keyStandsAccounts()).toEqual(["alice1"]);
    });

    it("WHETHER THIS BROWSER LISTS THE ACCOUNT OR NOT: the key stands whatever became of the entry", () => {
        keep(two());
        markKeyStands("carol3", true);
        // FAULT: only a listed account is named: one that was removed from this browser since is never asked of the vault again.
        expect(keyStandsAccounts()).toEqual(["carol3"]);
    });

    it("EACH ONCE, the one named last at the end", () => {
        keep(two());
        markKeyStands("alice1", true);
        markKeyStands("bobby2", true);
        markKeyStands("alice1", true);
        // FAULT: an account named again is listed twice.
        expect(keyStandsAccounts()).toEqual(["bobby2", "alice1"]);
    });

    it("NAMED NO LONGER: taken out of the list, the others staying; and no list is kept where nobody is named", () => {
        keep({ ...two(), keyStands: ["alice1", "bobby2"] });
        markKeyStands("alice1", false);
        // FAULT: the name stays (the vault is asked to forget, at every start, a key it has forgotten), or the others go with it.
        expect(keyStandsAccounts()).toEqual(["bobby2"]);
        markKeyStands("bobby2", false);
        // FAULT: an empty list is kept in the record.
        expect(kept()).toEqual(two());
    });

    it("BY THE ACCOUNT'S NUMBER: a name that is stored hashed is taken out by the other way it is written (the text of its number)", () => {
        keep({ ...two(), keyStands: [HASHED, "bobby2"] });
        markKeyStands(HASHED_TEXT, false);
        // FAULT: the name is compared as text: the account stays named, and the vault is asked again at every start.
        expect(keyStandsAccounts()).toEqual(["bobby2"]);
    });

    it("WHAT IS NO ACCOUNT'S NAME is not written, and takes no name out (the text of a hashed name's number is none)", () => {
        keep(two());
        markKeyStands("Not A Name", true);
        // FAULT: anything handed in is written into the record's list.
        expect(kept()).toEqual(two());
        keep({ ...two(), keyStands: [HASHED] });
        markKeyStands(HASHED_TEXT, true);
        // FAULT: the account is taken out by its number and what cannot be written is not put in: named no longer, by a call that named it.
        expect(keyStandsAccounts()).toEqual([HASHED]);
    });

    it("NOTHING IS TAKEN ON TRUST OF WHAT THE RECORD HOLDS THERE: no list names nobody; in a list, names only, each once", () => {
        keep({ ...two(), keyStands: "alice1" });
        expect(keyStandsAccounts()).toEqual([]);
        keep({ ...two(), keyStands: ["alice1", 5, "alice1", "No Name"] });
        // FAULT: the list is read as it is found.
        expect(keyStandsAccounts()).toEqual(["alice1"]);
    });

    it("AN ACCOUNT THAT IS NOT NAMED, NAMED NO LONGER: nothing is written, and no record is made where there is none", () => {
        markKeyStands("alice1", false);
        // FAULT: a record is made in a browser that has none (the browser then counts as one that knows accounts).
        expect(window.localStorage.getItem(KEY)).toBeNull();
    });
});

describe("the note of this host that names the account (left-list.ts `KEYSTANDS`), where the record names it no longer", () => {
    it("NAMED NO LONGER, AN OLDER NOTE OF THE ACCOUNT IS DROPPED TOO; another account's stays", () => {
        noteKeyStands("alice1");
        noteKeyStands("bobby2");
        markKeyStands("alice1", false);
        // FAULT: the note stays: the next sign-in page takes it up and has the vault forget the key that is there by then.
        expect(takeKeyStands()).toEqual(["bobby2"]);
    });

    it("NAMED, the note is left as it is", () => {
        noteKeyStands("alice1");
        markKeyStands("alice1", true);
        // FAULT: the note is dropped whenever the record's list is written, not only where the account is named no longer.
        expect(takeKeyStands()).toEqual(["alice1"]);
    });
});

describe("the list through the record's other writers", () => {
    it.each([
        ["the account's entry written anew from the chain's facts (`rememberOnDevice`)", () => rememberOnDevice({ name: "alice1", ownerSeq: "1", activeSeq: "2" }, true)],
        ["the account's entry leaving this browser (`dropFromDevice`)", () => dropFromDevice("alice1")],
        ["an app left (`rememberChoice`)", () => rememberChoice("home", undefined)],
        ["an account that arrived, made on the vault's own page (arrived-list.ts `recordArrival`)", () => recordArrival({ app: "chat", account: "carol3", credentialId: "cc" })],
    ])("KEPT THROUGH %s", (_what, write) => {
        keep({ ...two(), keyStands: ["alice1"] });
        write();
        // FAULT: a writer of the record keeps only what it names: the key stands and nothing says so any more.
        expect(keyStandsAccounts()).toEqual(["alice1"]);
    });

    it("THE DOCK'S SIGN-OUT TAKEN UP (`markSignedOut(name, true)`) names nobody and takes no name out", () => {
        keep({ ...two(), keyStands: ["bobby2"] });
        markSignedOut("alice1", true);
        markSignedOut("bobby2", true);
        // FAULT: the mark of a sign-out is taken for the vault's word about the key, either way.
        expect(keyStandsAccounts()).toEqual(["bobby2"]);
    });

    it("LOGGED IN TO AGAIN (`markSignedOut(name, false)`): named no longer, in the record and in the note; another account stays named", () => {
        keep({ ...two(), keyStands: ["alice1", "bobby2"] });
        noteKeyStands("alice1");
        markSignedOut("alice1", false);
        // FAULT: the account stays named: the next page to start has the vault forget the key this log-in put there.
        expect(keyStandsAccounts()).toEqual(["bobby2"]);
        expect(takeKeyStands()).toEqual([]);
    });
});
