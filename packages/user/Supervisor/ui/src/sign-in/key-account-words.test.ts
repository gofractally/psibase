// AN ACCOUNT THAT SIGNS IN HERE WITH ITS SECRET KEY, in words (gofractally/psibase#3310): what its row of the chooser
// says and does (chooser-row.ts), what the first screen says when no passkey was used (no-passkey.ts), what the pages
// say when the key that was typed does not control the account that was named (not-its-key.ts), and what is never
// noted as "the passkey this browser uses" (passkey-hint.ts).
import { describe, expect, it } from "vitest";

import { chooserOther, chooserRow } from "./chooser-row";
import { noPasskeyNotice, sendingWords } from "./no-passkey";
import { inUseWords, keyOfferWords, notItsKeyNotice } from "./not-its-key";
import { HAS_PASSKEY_KEY, notePasskeyUsed } from "./passkey-hint";

/** Signed out of the dock: each is listed, and its row logs in. */
const KAY = { name: "kay", signedOut: true, credentialId: "c3RhbmQtaW4", byKey: true as const };
const PAT = { name: "pat", signedOut: true, credentialId: "cGFzc2tleS1pZA" };

describe("the chooser's row of an account that signs in here with its secret key", () => {
    it("SAYS WHAT THE PRESS IS, and the press goes to the key in the passkey's place", () => {
        expect(chooserRow(KAY)).toEqual({ label: "Log in as kay with a secret key", how: "log-in-other" });
    });
    it("the small link then offers the passkey", () => {
        expect(chooserOther([KAY], false)).toEqual({ label: "Use a passkey" });
    });
    it("the link pressed: the row asks for a passkey, in the words of any row that does", () => {
        expect(chooserRow(KAY, true)).toEqual({ label: "Log in as kay", how: "log-in" });
    });
    it("and the link reads the way back to where it started", () => {
        expect(chooserOther([KAY], true)).toEqual({ label: "Other options" });
    });
    it("held by the vault (not signed out), it is entered like any other: nothing is asked for", () => {
        expect(chooserRow({ ...KAY, signedOut: false })).toEqual({ label: "Continue as kay", how: "enter" });
    });
});

describe("the chooser's row of an account with a passkey is as it was", () => {
    it("asks for the passkey by itself", () => {
        expect(chooserRow(PAT)).toEqual({ label: "Log in as pat", how: "log-in" });
    });
    it("and for the key once the link was pressed", () => {
        expect(chooserRow(PAT, true)).toEqual({ label: "Log in as pat with a secret key", how: "log-in-other" });
    });
    it("its link reads \"Other options\", as before", () => {
        expect(chooserOther([PAT], false)).toEqual({ label: "Other options" });
    });
    it("and \"Use a passkey\" once it was pressed, as before", () => {
        expect(chooserOther([PAT], true)).toEqual({ label: "Use a passkey" });
    });
});

describe("ONE OF EACH KIND in the chooser", () => {
    it("each row asks its own way", () => {
        expect([chooserRow(KAY).how, chooserRow(PAT).how]).toEqual(["log-in-other", "log-in"]);
    });
    it("the link reads \"Other options\": not every row asks for the key", () => {
        expect(chooserOther([KAY, PAT], false)).toEqual({ label: "Other options" });
    });
    it("the link pressed: each row asks the other way", () => {
        expect([chooserRow(KAY, true).how, chooserRow(PAT, true).how]).toEqual(["log-in", "log-in-other"]);
    });
    it("and the link still reads \"Other options\": one row asks for the passkey", () => {
        expect(chooserOther([KAY, PAT], true)).toEqual({ label: "Other options" });
    });
});

describe("what the first screen says when no passkey was used for a name that is an account (`noPasskeyNotice`)", () => {
    it("THIS BROWSER KNOWS A PASSKEY OF THE ACCOUNT: it needs the passkey it was created with, as before", () => {
        expect(noPasskeyNotice("pat", "passkey")).toBe("No passkey was used. pat needs the passkey it was created with.");
    });
    it("THIS BROWSER KNOWS NOTHING OF THE ACCOUNT: no passkey is claimed for it, and the way of an account made with a secret key is said", () => {
        expect(noPasskeyNotice("ned", "unknown")).toBe('No passkey was used for ned; an account made with a secret key signs in by "Other options".');
    });
    it("THE ACCOUNT SIGNS IN HERE WITH ITS KEY (the person asked for the passkey all the same): it says so, and claims no passkey", () => {
        expect(noPasskeyNotice("kay", "key")).toBe("No passkey was used. kay signs in here with its secret key.");
    });
});

describe("what the first screen says when what was used does not control the account that was named (`notItsKeyNotice`)", () => {
    it("A SECRET KEY WAS TYPED: the sentence names the key, and says nothing of a passkey or of a name that is taken", () => {
        expect(notItsKeyNotice("pat", true, undefined)).toBe("That secret key does not open pat.");
    });
    it("a secret key was typed, whatever a label would say: a typed key says nothing of whose it is", () => {
        expect(notItsKeyNotice("pat", true, { account: "kay", here: true })).toBe("That secret key does not open pat.");
    });
    it("A PASSKEY THAT SAYS NOTHING OF AN ACCOUNT: word for word as before", () => {
        expect(notItsKeyNotice("pat", false, undefined)).toBe("pat is taken, and this passkey does not control it.");
    });
    it("a passkey that says it was made for this very account: the same sentence, as before", () => {
        expect(notItsKeyNotice("pat", false, { account: "pat", here: true })).toBe("pat is taken, and this passkey does not control it.");
    });
    it("a passkey made for another account of this network: whose it is, and which one to pick, as before", () => {
        expect(notItsKeyNotice("pat", false, { account: "kay", here: true })).toBe("That is the passkey for kay. Choose the one named pat.");
    });
    it("a passkey made for an account of another network: nothing is said of whose it is, as before", () => {
        expect(notItsKeyNotice("pat", false, { account: "kay", here: false })).toBe("pat is taken, and this passkey does not control it.");
    });
});

describe("the account step's offer to whoever holds the owner key of an account that what was used does not control (`keyOfferWords`)", () => {
    it("a passkey was used: the line under the title is word for word as before", () => {
        expect(keyOfferWords("pat", false).lede).toBe("If you hold the owner key of pat, you can let this passkey sign for it. The owner key stays where it is and keeps control of the account.");
    });
    it("a passkey was used: the first step is word for word as before", () => {
        expect(keyOfferWords("pat", false).step1).toBe("1. Save this file. It holds only this passkey's public signing key for the account.");
    });
    it("A SECRET KEY WAS TYPED: the line under the title names the key that would sign", () => {
        expect(keyOfferWords("pat", true).lede).toBe("If you hold the owner key of pat, you can let this secret key sign for it. The owner key stays where it is and keeps control of the account.");
    });
    it("A SECRET KEY WAS TYPED: the first step says whose signing key the file holds", () => {
        expect(keyOfferWords("pat", true).step1).toBe("1. Save this file. It holds only the public signing key this secret key makes for the account.");
    });
});

describe("the account step's line where an account is in use and nothing is offered (`inUseWords`)", () => {
    it("a passkey was used: word for word as before", () => {
        expect(inUseWords("pat", false)).toBe("pat is in use and this passkey does not control it.");
    });
    it("A SECRET KEY WAS TYPED: the line names the key", () => {
        expect(inUseWords("pat", true)).toBe("pat is in use and this secret key does not control it.");
    });
});

describe("what the page says while it sends the person to the vault's page (`sendingWords`)", () => {
    it("on the way to the secret key: nothing of a passkey", () => {
        expect(sendingWords(true)).toEqual(["One moment", ""]);
    });
    it("on the way to the passkey: as before", () => {
        expect(sendingWords(false)).toEqual(["Checking your passkey", "Follow the prompt from your device."]);
    });
});

describe("which passkey this browser last used (`psibase.has-passkey.v1`)", () => {
    const storage = (held?: string) => {
        const kept = new Map<string, string>(held === undefined ? [] : [[HAS_PASSKEY_KEY, held]]);
        return {
            getItem: (name: string) => kept.get(name) ?? null,
            setItem: (name: string, value: string) => void kept.set(name, value),
            removeItem: (name: string) => void kept.delete(name),
        };
    };
    it("a passkey's id is noted, as before", () => {
        const kept = storage();
        notePasskeyUsed(kept, { credentialId: "passkey-id", byKey: false });
        expect(kept.getItem(HAS_PASSKEY_KEY)).toBe("passkey-id");
    });
    it("A SECRET KEY TYPED IN A PASSKEY'S PLACE IS NOT NOTED AS ONE", () => {
        const kept = storage();
        notePasskeyUsed(kept, { credentialId: "stand-in", byKey: true });
        expect(kept.getItem(HAS_PASSKEY_KEY)).toBeNull();
    });
    it("a note of that very stand-in id, left before the kind was told, is taken away", () => {
        const kept = storage("stand-in");
        notePasskeyUsed(kept, { credentialId: "stand-in", byKey: true });
        expect(kept.getItem(HAS_PASSKEY_KEY)).toBeNull();
    });
    it("a note of a real passkey is left alone by a key's use", () => {
        const kept = storage("passkey-id");
        notePasskeyUsed(kept, { credentialId: "stand-in", byKey: true });
        expect(kept.getItem(HAS_PASSKEY_KEY)).toBe("passkey-id");
    });
});
