// An account leaves this browser by a press on a sign-in page (leave-browser.ts): the vault is told every time, and
// only of an account the page knows.
import { describe, expect, it } from "vitest";

import { leaveBrowser, logOutOfApp, logOutWords } from "./leave-browser";

/** The two doors of a removal, and what each was asked. `plugins`: what the host's plugins' part comes to. */
const removal = (plugins: () => Promise<unknown>) => {
    const asked: string[] = [];
    return {
        asked,
        doors: {
            forgetAccount: (account: string) => (asked.push(`plugins ${account}`), plugins()),
            forgetVaultKey: async (account: string) => void asked.push(`vault ${account}`),
        },
    };
};

describe("an account removed from this browser", () => {
    it("the vault is told the account left, after the host's plugins had their part (which deletes only the key the chain names now, and says nothing where that is not the key kept)", async () => {
        const { asked, doors } = removal(async () => undefined);
        await leaveBrowser("alice1", doors);
        expect(asked).toEqual(["plugins alice1", "vault alice1"]);
    });

    it("the vault is told all the same where the plugins' part failed (the chain could not be read)", async () => {
        const { asked, doors } = removal(() => Promise.reject(new Error("the chain did not answer")));
        await leaveBrowser("alice1", doors);
        expect(asked).toEqual(["plugins alice1", "vault alice1"]);
    });
});

/** The doors of an app's "Log out" on the page, and what each was asked. `fails`: the parts that reject. */
const logOut = (fails: string[] = []) => {
    const asked: string[] = [];
    const part = (name: string) => (fails.includes(name) ? Promise.reject(new Error(`${name} failed`)) : Promise.resolve());
    return {
        asked,
        doors: {
            logout: (app: string) => (asked.push(`logout ${app}`), part("logout")),
            drop: (app: string) => (asked.push(`drop ${app}`), part("drop")),
            left: (app: string) => void asked.push(`left ${app}`),
            forgetVaultKey: async (account: string) => void asked.push(`vault ${account}`),
        },
    };
};

describe("\"Log out\" of an app on the sign-in page", () => {
    it("of the dock, open as an account: the app is logged out, and the vault is told that account left this browser", async () => {
        const { asked, doors } = logOut();
        await logOutOfApp("home", "alice1", doors);
        expect(asked).toEqual(["logout home", "drop home", "left home", "vault alice1"]);
    });

    it("of the dock, where the key store's part and the host's both failed: the record is written and the vault is told all the same", async () => {
        const { asked, doors } = logOut(["logout", "drop"]);
        await logOutOfApp("home", "alice1", doors);
        expect(asked).toEqual(["logout home", "drop home", "left home", "vault alice1"]);
    });

    it("of any other app: that app is left and the vault is told of nobody (the person is still signed in)", async () => {
        const { asked, doors } = logOut();
        await logOutOfApp("notes", "alice1", doors);
        expect(asked).toEqual(["logout notes", "drop notes", "left notes"]);
    });

    it("of the dock, where the page does not know which account it is open as (none, a guest's empty name, what is no account's name): the vault is told of nobody", async () => {
        for (const who of [undefined, "", "Not An Account"]) {
            const { asked, doors } = logOut();
            await logOutOfApp("home", who, doors);
            expect(asked, String(who)).toEqual(["logout home", "drop home", "left home"]);
        }
    });

    it("says before the press what it does: for the dock that the account's keys leave this browser, for another app that nothing else is affected", () => {
        expect(logOutWords("home", "home.example", "alice1")).toBe(
            "home.example is open as alice1 in this browser. Signing out ends that, and alice1's keys leave this browser: your passkey brings them back.",
        );
        expect(logOutWords("notes", "notes.example", "alice1")).toBe(
            "notes.example is open as alice1 in this browser. Logging out ends that; your account stays on this browser, and other apps are not affected.",
        );
        expect(logOutWords("home", "home.example", undefined)).toBe("Logging out ends what home.example holds of your account in this browser. Other apps are not affected.");
    });
});
