// AN ACCOUNT'S SETTINGS FILE AND ITS SEAL (settings-file.ts): each call of the vault's and each write names the account
// the settings were opened for, whoever is in use when it is made. (What the supervisor's frame then does with a name
// that is not its channel's: Supervisor ui/src/host/settings-write-names-account.test.ts, with the real frame.)
import { describe, expect, it } from "vitest";

import type { Receipt } from "./hooks";
import { SETTINGS_NAME, fromHex, settingsFileOf, toHex } from "./settings-file";

const BYTES = new Uint8Array([0, 255, 128]);
/** The ways the dock's page gives, as a test answers them: what was asked of each is kept, word for word. */
const ways = (more: { supervisor?: "ours" | "not ours"; receipt?: Receipt; vault?: "answers" | "refuses" } = {}) => {
    const asked: unknown[][] = [];
    const said: string[] = [];
    return {
        asked,
        said,
        given: {
            carrying: () => {
                if (more.supervisor === "not ours") throw new Error("the supervisor is not this account's yet");
                return {
                    seal: async (action: "seal" | "unseal", name: string, data: string, as: string) => {
                        asked.push(["vault", action, name, data, as]);
                        if (more.vault === "refuses") throw new Error("locked");
                        // (The vault's answer: hex. Sealed is the bytes with one more in front; opened is without it.)
                        return action === "seal" ? `aa${data}` : data.slice(2);
                    },
                };
            },
            read: async () => {
                asked.push(["file read"]);
                return BYTES;
            },
            write: async (bytes: Uint8Array, as: string): Promise<Receipt> => {
                asked.push(["file write", toHex(bytes), as]);
                return more.receipt ?? { state: "applied" };
            },
            notWritten: () => void said.push("not written"),
            written: () => void said.push("written"),
        },
    };
};
const why = (doing: Promise<unknown>) => doing.then(() => "done", (e: Error) => e.message); // prettier-ignore

describe("an account's settings file and its seal", () => {
    it("EVERY CALL NAMES THE ACCOUNT THE SETTINGS WERE OPENED FOR: the vault's seal and open, and the file's write", async () => {
        const w = ways();
        const file = settingsFileOf("alice", w.given);
        expect(toHex(await file.seal.seal(BYTES))).toBe("aa00ff80");
        expect(toHex(await file.seal.open(fromHex("aa00ff80")))).toBe("00ff80");
        await file.store.write(BYTES);
        expect(toHex((await file.store.read())!)).toBe("00ff80");
        expect(w.asked).toEqual([
            ["vault", "seal", SETTINGS_NAME, "00ff80", "alice"],
            ["vault", "unseal", SETTINGS_NAME, "aa00ff80", "alice"],
            ["file write", "00ff80", "alice"],
            ["file read"],
        ]);
        // (Only the write that got through is said to be written.)
        expect(w.said).toEqual(["written"]);
        // Another account's settings name that account: nothing is shared between the two.
        const other = ways();
        await settingsFileOf("bob", other.given).store.write(BYTES);
        expect(other.asked).toEqual([["file write", "00ff80", "bob"]]);
    });

    it("A WRITE THAT IS REFUSED fails in the plugin's words (or \"not written\"), and so does a seal the vault refuses: each is said to be not written, and none is said to be written", async () => {
        const refused = ways({ receipt: { state: "refused", refused: "this app is entered as bob, not as alice: nothing was done" } });
        expect(await why(settingsFileOf("alice", refused.given).store.write(BYTES))).toBe("this app is entered as bob, not as alice: nothing was done");
        expect(refused.said).toEqual(["not written"]);
        const wordless = ways({ receipt: { state: "refused" } });
        expect(await why(settingsFileOf("alice", wordless.given).store.write(BYTES))).toBe("not written");
        expect(wordless.said).toEqual(["not written"]);
        const locked = ways({ vault: "refuses" });
        expect(await why(settingsFileOf("alice", locked.given).seal.seal(BYTES))).toBe("locked");
        expect(locked.said).toEqual(["not written"]);
        // (A file that cannot be opened is no failed write: nothing is said of it.)
        expect(await why(settingsFileOf("alice", locked.given).seal.open(BYTES))).toBe("locked");
        expect(locked.said).toEqual(["not written"]);
    });

    it("WHILE THE SUPERVISOR IS NOT THE DOCK'S ACCOUNT'S nothing is asked of the vault or of the file: each call fails with that", async () => {
        const w = ways({ supervisor: "not ours" });
        const file = settingsFileOf("alice", w.given);
        const NOT_OURS = "the supervisor is not this account's yet";
        expect([await why(file.seal.seal(BYTES)), await why(file.seal.open(BYTES)), await why(file.store.read()), await why(file.store.write(BYTES))]).toEqual([NOT_OURS, NOT_OURS, NOT_OURS, NOT_OURS]);
        expect(w.asked).toEqual([]);
        // (The seal and the write that did not happen are each said to be not written.)
        expect(w.said).toEqual(["not written", "not written"]);
    });
});
