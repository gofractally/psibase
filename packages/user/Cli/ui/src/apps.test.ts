// Which apps the terminal asks about (apps.ts).
import { describe, expect, it } from "vitest";

import { ASKED_AT_MOST, CANDIDATES } from "./apps";

describe("the apps the terminal asks about", () => {
    it("include every app that serves a text screen today: the bridge among them, and those whose screen is of contract 2", () => {
        for (const app of ["tokens", "bridge", "profiles", "contacts", "psi", "accounts"]) expect(CANDIDATES).toContain(app);
    });
    it("are each named once, as an account is named, and never the terminal itself", () => {
        expect(new Set(CANDIDATES).size).toBe(CANDIDATES.length);
        for (const app of CANDIDATES) expect(app).toMatch(/^[a-z][a-z0-9-]{0,17}$/);
        expect(CANDIDATES).not.toContain("cli");
    });
    it("are no more than the host answers about in one question: none is dropped unasked", () => {
        expect(CANDIDATES.length).toBeLessThanOrEqual(ASKED_AT_MOST);
    });
});
