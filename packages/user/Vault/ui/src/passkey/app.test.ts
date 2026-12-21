// The app a visit to the vault's passkey page is on its way into (app.ts): the address's `app`, read in one place.
import { describe, expect, it } from "vitest";

import { appOnTheWay } from "./app";

// AN APP'S NAME IS WHAT THE TREE'S SHARED RULE SAYS (gofractally/psibase#2845; packages/shared-ui/lib/account-form.ts
// `appNamePattern`): 1 to 24 characters, a letter first, single hyphens only between letters and digits.
const LONGEST = "abcdefghijklmnopqrstuvwx";

describe("the app the address of the vault's passkey page names", () => {
    it("what is no app's name was made into a host, the new account's keys made ready for its pages and the visitor sent there (a name that begins with a digit): it names no app, nor does a hyphen at its end, two together, more than 24 characters, or none", () => {
        for (const not of ["4you", "2fast4u-9", "tokens-", "to--kens", `${LONGEST}y`, ""]) expect(appOnTheWay(not), not).toBeUndefined();
    });
    it("an app is given as it is named, up to the longest name; an address that names none gives none", () => {
        for (const app of ["home", "tokens", "auth-sig", "a", "a1", LONGEST]) expect(appOnTheWay(app), app).toBe(app);
        expect(appOnTheWay(null)).toBeUndefined();
    });
    it("the vault's own host and the supervisor's are not apps to enter, as before; a name that only begins like one is", () => {
        for (const own of ["vault", "supervisor"]) expect(appOnTheWay(own), own).toBeUndefined();
        for (const app of ["vaults", "supervisor-2"]) expect(appOnTheWay(app), app).toBe(app);
    });
});
