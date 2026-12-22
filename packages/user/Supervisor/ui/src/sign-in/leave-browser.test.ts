// An account leaves this browser by a press on a sign-in page (leave-browser.ts): the vault is told every time.
import { describe, expect, it } from "vitest";

import { leaveBrowser } from "./leave-browser";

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
