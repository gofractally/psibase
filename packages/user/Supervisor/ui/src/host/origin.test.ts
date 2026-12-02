// Which origins a supervisor frame takes for an app of its network (origin.ts).
import { describe, expect, it } from "vitest";

import { ofThisNetwork, serviceFromOrigin } from "./origin";

const ME = "https://supervisor.psibase.example:8443";

describe("the app of an origin", () => {
    it("is the first label, for an origin of this network", () => {
        expect(serviceFromOrigin("https://tokens2.psibase.example:8443", ME)).toBe("tokens2");
        expect(serviceFromOrigin("http://tokens2.psibase.localhost:8080", "http://supervisor.psibase.localhost:8080")).toBe("tokens2");
    });
    it("is none for another scheme: an http page of an app's host is not that app on an https network", () => {
        expect(serviceFromOrigin("http://tokens2.psibase.example:8443", ME)).toBeUndefined();
        expect(serviceFromOrigin("https://tokens2.psibase.localhost:8080", "http://supervisor.psibase.localhost:8080")).toBeUndefined();
    });
    it("is none for another network, another port, or what is not an origin", () => {
        expect(serviceFromOrigin("https://tokens2.other.example:8443", ME)).toBeUndefined();
        expect(serviceFromOrigin("https://tokens2.psibase.example", ME)).toBeUndefined();
        expect(serviceFromOrigin("https://tokens2.psibase.example:8444", ME)).toBeUndefined();
        expect(serviceFromOrigin("https://tokens2.evil-psibase.example:8443", ME)).toBeUndefined();
        expect(serviceFromOrigin("null", ME)).toBeUndefined();
        expect(serviceFromOrigin("", ME)).toBeUndefined();
    });
});

describe("the origins a frame takes messages from", () => {
    it("are this network's root and its apps, in this scheme and port", () => {
        expect(ofThisNetwork("https://tokens2.psibase.example:8443", ME)).toBe(true);
        expect(ofThisNetwork("https://psibase.example:8443", ME)).toBe(true);
    });
    it("are not those of another scheme, port or network, nor a host that only ends alike", () => {
        expect(ofThisNetwork("http://tokens2.psibase.example:8443", ME)).toBe(false);
        expect(ofThisNetwork("https://tokens2.psibase.example:9000", ME)).toBe(false);
        expect(ofThisNetwork("https://tokens2.other.example:8443", ME)).toBe(false);
        expect(ofThisNetwork("https://evilpsibase.example:8443", ME)).toBe(false);
        expect(ofThisNetwork("null", ME)).toBe(false);
    });
});
