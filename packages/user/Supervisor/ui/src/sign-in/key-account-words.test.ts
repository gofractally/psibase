// AN ACCOUNT THAT SIGNS IN HERE WITH ITS SECRET KEY, in words (gofractally/psibase#3310): what its row of the chooser
// says and does (chooser-row.ts), what the first screen says when no passkey was used (no-passkey.ts), and what is
// never noted as "the passkey this browser uses" (passkey-hint.ts).
import { describe, expect, it } from "vitest";

import { chooserOther, chooserRow } from "./chooser-row";
import { noPasskeyNotice, sendingWords } from "./no-passkey";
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
