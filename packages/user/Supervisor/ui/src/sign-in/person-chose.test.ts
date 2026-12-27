// THE SIGN-IN PAGES' ONE DOOR FOR A CHOICE THE PERSON MADE (./person-chose.ts; gofractally/psibase#3452): the standing
// note that the dock was left is dropped by the rule FIRST, with nothing awaited before it, and then the vault's own
// page is told. The rule is the real one (../host/entered-as.ts `askerEnteredByPerson`; its own lines:
// ../host/entered-as.test.ts). The two doings and the round's `quiet` are stand-ins that record what they were asked,
// in the order they were asked it. Nothing is waited for by the clock.
// WHAT IS NOT HELD HERE: that the three places of a choice call the door (main.ts `signIn` and `pageContext`,
// account.ts `enter`). A row's press is held at the page's own door in account-rows.test.ts; the telling is not
// exported from ./passkey.ts, so the forced type check holds that no site tells the vault and passes the door by.
import { describe, expect, it } from "vitest";

import { personChoseBy } from "./person-chose";

/**
 * The doors, recording. `drop` as the real dropper is (../left-list.ts `forgetAskerLeft`): none named, nothing is
 * done. `told`: how the telling ends. `quiet`: what the round says of itself.
 */
const doors = (how: { told?: () => Promise<void>; quiet?: boolean } = {}) => {
    const did: string[] = [];
    return {
        did,
        door: personChoseBy({
            drop: (asker) => {
                if (asker !== undefined) did.push(`the note of ${asker} dropped`);
            },
            tell: (app, account) => {
                did.push(`the vault told: ${account} for ${app}`);
                return (how.told ?? (async () => undefined))();
            },
            quiet: () => how.quiet === true,
        }),
    };
};

describe("the person chose an account for an app: the dock's standing note, and the vault's telling (`personChoseBy`)", () => {
    it("THE DOCK: the note is dropped BEFORE the vault is told, both in the turn of the call itself, with nothing awaited before either", async () => {
        const { did, door } = doors();
        const going = door("home", "alice");
        // FAULT (the order turned: the vault told, then the note dropped): red here.
        // FAULT (the drop after the telling was awaited): red here: only the telling is there in this turn.
        expect(did).toEqual(["the note of home dropped", "the vault told: alice for home"]);
        await going;
    });

    it("ANOTHER APP: the vault is told, and nothing is dropped", async () => {
        const { did, door } = doors();
        await door("chat", "alice");
        // FAULT (the app handed to the rule as the dock, whatever it is): red here.
        expect(did).toEqual(["the vault told: alice for chat"]);
    });

    it("THE TELLING REJECTS: the note is dropped all the same, and the rejection is the caller's to hear", async () => {
        const { did, door } = doors({ told: async () => Promise.reject(new Error("the vault gave no answer")) });
        // FAULT (the door swallows the telling's end): red here.
        await expect(door("home", "alice")).rejects.toThrow("the vault gave no answer");
        // FAULT (the drop after the telling was awaited): red here: a telling that rejected left the note standing.
        expect(did).toEqual(["the note of home dropped", "the vault told: alice for home"]);
    });

    it("A QUIET ROUND, the dock: the round's own word is asked, nothing is dropped, and the vault is told", async () => {
        const { did, door } = doors({ quiet: true });
        await door("home", "alice");
        // FAULT (the round's `quiet` is not asked: the rule is handed "not quiet"): red here.
        expect(did).toEqual(["the vault told: alice for home"]);
    });
});
