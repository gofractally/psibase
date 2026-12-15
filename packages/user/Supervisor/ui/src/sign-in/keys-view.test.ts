// The account's keys on the account settings screen (keys-view.ts): what is shown, and what a press does.
import { describe, expect, it } from "vitest";

import { keyId } from "./key-id";
import { keysView } from "./keys-view";

// Two SubjectPublicKeyInfo of secp256k1 points (compressed), as hex: the form the chain's record may give.
const SIGNING = "3036301006072a8648ce3d020106052b8104000a032200" + "02" + "11".repeat(32);
const OWNER = "3036301006072a8648ce3d020106052b8104000a032200" + "03" + "22".repeat(32);
const keys = () => [
    { use: "signing" as const, key: SIGNING, seq: 0n },
    { use: "owner" as const, key: OWNER, seq: 3n },
];
const part = (view: HTMLElement, id: string) => view.querySelector<HTMLElement>(`[data-testid="${id}"]`)!;

describe("the account's keys on the account settings screen", () => {
    it("is rows of the panel under a caption, and no table: each key's name with what it is for, and its id with no parentheses", () => {
        const view = keysView(keys());
        expect(view.getAttribute("data-testid")).toBe("keys");
        expect(view.querySelector("table, th, td")).toBeNull();
        expect(view.getAttribute("style")).toBeNull();
        expect(Array.from(view.querySelectorAll(".si-mkeys-head span"), (s) => s.textContent)).toEqual(["Key name", "Key ID"]);
        const rows = Array.from(view.querySelectorAll<HTMLElement>(".si-mkey"));
        expect(rows.map((r) => r.getAttribute("data-key"))).toEqual(["signing", "owner"]);
        const said = rows.map((r) => [r.querySelector(".si-mkey-name")!.firstChild!.textContent, r.querySelector(".si-mkey-name small")!.textContent]);
        expect(said).toEqual([
            ["Signing key #0", "Signs what you do, on your devices"],
            ["Owner key #3", "Changes who controls the account"],
        ]);
        expect(part(view, "key-id-signing").textContent).toBe(keyId(SIGNING).short);
        expect(part(view, "key-id-owner").textContent).toBe(keyId(OWNER).short);
        expect(part(view, "key-id-signing").textContent).toMatch(/^[0-9a-f]{4} [0-9a-f]{4}$/);
    });

    it("keeps each whole key put away under its own row until its id is pressed, and puts it away on the next press", () => {
        const view = keysView(keys());
        for (const use of ["signing", "owner"] as const) {
            const id = part(view, `key-id-${use}`);
            const box = part(view, `key-full-${use}`).parentElement!;
            // (Under its own row: the box is the row's, and the id names it.)
            expect(box.closest(".si-mkey")!.getAttribute("data-key")).toBe(use);
            expect(id.getAttribute("aria-controls")).toBe(box.id);
            expect(box.hidden).toBe(true);
            expect(id.getAttribute("aria-expanded")).toBe("false");
            expect(id.getAttribute("aria-label")).toBe(`Show the full key for ${use === "signing" ? "Signing key #0" : "Owner key #3"}`);
            id.click();
            expect(box.hidden).toBe(false);
            expect(id.getAttribute("aria-expanded")).toBe("true");
            expect(id.getAttribute("aria-label")).toBe(`Hide the full key for ${use === "signing" ? "Signing key #0" : "Owner key #3"}`);
            // (One key opened leaves the other as it was.)
            const other = part(view, `key-full-${use === "signing" ? "owner" : "signing"}`).parentElement!;
            expect(other.hidden).toBe(true);
            id.click();
            expect(box.hidden).toBe(true);
            expect(id.getAttribute("aria-expanded")).toBe("false");
        }
        // (Two of them on one page: the ids they name are not one id.)
        const again = keysView(keys());
        expect(part(again, "key-id-signing").getAttribute("aria-controls")).not.toBe(part(view, "key-id-signing").getAttribute("aria-controls"));
    });

    it("shows the key's own text in the box, with its footer line, and Copy copies that key", async () => {
        const copied: string[] = [];
        const view = keysView(keys(), async (text) => void copied.push(text));
        expect(part(view, "key-full-owner").textContent).toBe(keyId(OWNER).full.trim());
        expect(part(view, "key-full-signing").textContent).toBe(keyId(SIGNING).full.trim());
        const foot = part(view, "key-copy-owner").parentElement!;
        expect(foot.firstElementChild!.textContent).toBe("The whole public key");
        part(view, "key-id-owner").click();
        part(view, "key-copy-owner").click();
        await Promise.resolve();
        await Promise.resolve();
        expect(copied).toEqual([keyId(OWNER).full]);
        expect(part(view, "key-copy-owner").textContent).toBe("Copied");
        // (Put away and shown again, it offers Copy again.)
        part(view, "key-id-owner").click();
        expect(part(view, "key-copy-owner").textContent).toBe("Copy");
    });

    it("says to select the key where it cannot be copied", async () => {
        const refused = keysView(keys(), () => Promise.reject(new Error("no clipboard")));
        part(refused, "key-copy-signing").click();
        await Promise.resolve();
        await Promise.resolve();
        expect(part(refused, "key-copy-signing").textContent).toBe("Select the key above to copy it");
        const none = keysView(keys());
        part(none, "key-copy-signing").click();
        expect(part(none, "key-copy-signing").textContent).toBe("Select the key above to copy it");
    });

    it("offers a key this page cannot read by a word, and shows what came", () => {
        const view = keysView([{ use: "signing", key: "not a key", seq: 1n }]);
        expect(part(view, "key-id-signing").textContent).toBe("Show");
        expect(part(view, "key-full-signing").textContent).toBe("not a key");
    });
});
