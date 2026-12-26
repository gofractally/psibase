import { describe, expect, it } from "vitest";
import { readiness, offlineMessage, offlinePath } from "./offline-protocol";

describe("offline app protocol", () => {
    it("uses the same fixed entry and messages for independent apps", () => {
        for (const app of ["notes", "second-app", "cryptopoly"]) {
            expect(readiness(app, "psibase-offline-ready")).toBe(true);
            expect(readiness(app, "psibase-offline-unavailable")).toBe(false);
            expect(readiness(app, "psibase-offline-open")).toBeUndefined();
            expect(offlinePath(app)).toBe("/__offline__/index.html");
            expect(offlineMessage(app, "psibase-offline-who")).toBe("psibase-offline-user");
            expect(offlineMessage(app, "psibase-offline-open")).toBe("open");
        }
    });
    it("bounds compatibility to the real app and rejects invalid hosts", () => {
        expect(readiness("pside", "pside-offline-ready")).toBe(true);
        expect(offlinePath("pside")).toBe("/__pside_offline__/");
        expect(readiness("cryptopoly", "cryptopoly-offline-ready")).toBe(true);
        expect(readiness("notes", "pside-offline-ready")).toBeUndefined();
        expect(offlineMessage("notes", "cryptopoly-offline-who")).toBeUndefined();
        for (const app of ["home", "host:1234", "../app", "bad.name", ""]) {
            expect(readiness(app, "psibase-offline-ready")).toBeUndefined();
        }
    });
});
