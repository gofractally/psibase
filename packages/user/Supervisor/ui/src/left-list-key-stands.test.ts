// gofractally/psibase#3400: THE THIRD NOTE (the accounts whose key the vault did not say it forgot when they signed out
// of the dock) IS TAKEN UP BY A SIGN-IN PAGE AS IT STARTS, with the other two (left-list.ts `takeUpLeft`), through a
// door of its own: the page's record then names each account (sign-in/device.ts `markKeyStands`), and the page asks
// the vault again.
import { beforeEach, describe, expect, it } from "vitest";

import { noteKeyStands, noteSignedOut, takeKeyStands, takeLeft, takeSignedOut, takeUpLeft } from "./left-list";

/** A name that begins with a digit: an account's, and no app's. */
const DIGIT = "9lives";

/** The doors of a record that enters no app, with what each was given. */
const doors = () => {
    const done = { marked: [] as string[], left: [] as string[], stands: [] as string[] };
    return {
        done,
        all: {
            entered: () => [],
            leave: (app: string) => void done.left.push(app),
            mark: (account: string) => void done.marked.push(account),
            stands: (account: string) => void done.stands.push(account),
        },
    };
};

beforeEach(() => {
    takeLeft();
    takeSignedOut();
    takeKeyStands();
});

describe("what a sign-in page takes up of the accounts whose key the vault did not say it forgot", () => {
    it("EACH NOTED ACCOUNT IS HANDED TO THE DOOR, ONCE, in the order noted; the note is gone, and a second page is handed nobody", () => {
        noteKeyStands("alice");
        noteKeyStands(DIGIT);
        const first = doors();
        takeUpLeft(first.all);
        // FAULT: the note is not taken up at all (nobody is handed to the door), or an account is handed twice.
        expect(first.done.stands).toEqual(["alice", DIGIT]);
        const second = doors();
        takeUpLeft(second.all);
        // FAULT: the note is read and left standing: every page that starts is handed the same accounts again.
        expect(second.done.stands).toEqual([]);
    });

    it("IT IS NEITHER OF THE OTHER TWO NOTES: an account noted so is not marked as signed out for it, no app is left, and none is answered; an account that only signed out is not handed to this door", () => {
        noteKeyStands("alice");
        noteSignedOut("bob");
        const r = doors();
        // FAULT: an account of this note is answered among the apps whose sessions the page ends.
        expect(takeUpLeft(r.all)).toEqual([]);
        // FAULT: an account of this note is given to `mark` or to `leave`, or one of the other note to this door.
        expect(r.done).toEqual({ marked: ["bob"], left: [], stands: ["alice"] });
    });

    it("A PAGE THAT HAS NO SUCH DOOR LEAVES THE NOTE WHERE IT IS, for one that has", () => {
        noteKeyStands("alice");
        takeUpLeft({ entered: () => [], leave: () => undefined, mark: () => undefined });
        const r = doors();
        takeUpLeft(r.all);
        // FAULT: the note is taken although nobody was told: the account's key stands and nothing says so any more.
        expect(r.done.stands).toEqual(["alice"]);
    });
});
