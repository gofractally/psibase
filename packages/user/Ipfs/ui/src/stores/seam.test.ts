import { describe, expect, it } from "vitest";

import { NotAllowed, Seam, type Transport, isDomain, rootOf, sameRoot } from "./seam";

const ok: Transport = async () => ({ status: 200, state: "", body: new Uint8Array() });

describe("the same domain", () => {
    it("is the network's root or a name under it, by whole labels", () => {
        const root = "psinet.example";
        for (const yes of ["psinet.example", "psiber.psinet.example", "a.b.psinet.example"]) expect(sameRoot(root, yes), yes).toBe(true);
        for (const no of [
            "evil-psinet.example", // a look-alike label
            "evilpsinet.example",
            "psinet.example.evil.com", // the root as a prefix
            "psinet.example.", // a dot at the end
            "psiber.psinet.example.",
            "psiber.psinet.example:8080", // a port
            "PSIBER.psinet.example", // case
            "psiber.PSINET.EXAMPLE",
            "example", // the parent
            "psinet.exampl",
            "xn--psinet.example", // another name
            "psiber.psinet.example/x",
            "psiber.psinet.example@evil.com",
            "evil.com#.psinet.example",
            "evil.com\\.psinet.example",
            " psiber.psinet.example",
            "",
        ])
            expect(sameRoot(root, no), JSON.stringify(no)).toBe(false);
        // A root that is not a domain matches nothing.
        expect(sameRoot("", "psinet.example")).toBe(false);
        expect(sameRoot("example", "psinet.example")).toBe(false);
    });
    it("takes the root from where the page is served", () => {
        expect(rootOf("ipfs.psinet.example")).toBe("psinet.example");
        expect(rootOf("ipfs.psihosts.localhost:8840")).toBe("psihosts.localhost");
        expect(rootOf("IPFS.Psinet.Example")).toBe("psinet.example");
    });
    it("knows a registry domain", () => {
        expect(isDomain("a-b.example")).toBe(true);
        for (const no of ["localhost", "a..b", "-a.example", "a-.example", "a_b.example", "a.example:1"]) expect(isDomain(no), no).toBe(false);
    });
});

describe("the one seam", () => {
    const seam = (registered: string[]) => {
        const paths: string[] = [];
        const s = new Seam({
            root: "psinet.example",
            direct: async (domain, request) => (paths.push(`direct ${domain}${request.path}`), ok(domain, request)),
            viaHome: async (domain, request) => (paths.push(`home ${domain}${request.path}`), ok(domain, request)),
            registered: async (domain) => registered.includes(domain),
        });
        return { s, paths };
    };

    it("asks nothing of a name under the root that the registry does not list", async () => {
        const { s, paths } = seam(["psiber.psinet.example"]);
        // Every account's site is <account>.<root>: such a name is not a host.
        for (const name of ["mallory.psinet.example", "psiber2.psinet.example", "psinet.example"]) {
            const refused = await s.ask(name, { method: "GET", path: "/whoami" }).catch((e) => e);
            expect(refused).toBeInstanceOf(NotAllowed);
            expect((refused as NotAllowed).reason).toBe("not-a-host");
        }
        expect(paths).toEqual([]);
        await s.ask("psiber.psinet.example", { method: "GET", path: "/whoami" });
        expect(paths).toEqual(["direct psiber.psinet.example/whoami"]);
    });

    it("sends nothing of the person's to a listed domain until it is verified", async () => {
        const { s, paths } = seam(["psiber.psinet.example", "nordhost.example"]);
        for (const domain of ["psiber.psinet.example", "nordhost.example"]) {
            const refused = await s.send(domain, { method: "POST", path: "/session", body: new Uint8Array(4) }).catch((e) => e);
            expect((refused as NotAllowed).reason).toBe("not-verified");
        }
        expect(paths).toEqual([]);
        // A token never goes with a question.
        await expect(s.ask("psiber.psinet.example", { method: "GET", path: "/stats", token: "ab" })).rejects.toThrow();
        s.markVerified("psiber.psinet.example");
        await s.send("psiber.psinet.example", { method: "GET", path: "/stats", token: "ab" });
        // Verifying one host verifies no other.
        await expect(s.send("nordhost.example", { method: "GET", path: "/stats", token: "ab" })).rejects.toBeInstanceOf(NotAllowed);
        expect(paths).toEqual(["direct psiber.psinet.example/stats"]);
    });

    it("goes directly only under the root; anything else is Home's to make", async () => {
        const { s, paths } = seam(["psiber.psinet.example", "nordhost.example", "psinet.example.evil.com"]);
        expect([s.needsApproval("psiber.psinet.example"), s.needsApproval("nordhost.example"), s.needsApproval("psinet.example.evil.com")]).toEqual([false, true, true]);
        await s.ask("nordhost.example", { method: "GET", path: "/ping" });
        await s.ask("psinet.example.evil.com", { method: "GET", path: "/ping" });
        await s.ask("psiber.psinet.example", { method: "GET", path: "/ping" });
        expect(paths).toEqual(["home nordhost.example/ping", "home psinet.example.evil.com/ping", "direct psiber.psinet.example/ping"]);
    });

    it("passes on Home's refusal of a domain the person has not approved", async () => {
        const s = new Seam({
            root: "psinet.example",
            direct: ok,
            viaHome: async (domain) => {
                throw new NotAllowed(domain, "not-approved", "not approved");
            },
            registered: async () => true,
        });
        const refused = await s.ask("nordhost.example", { method: "GET", path: "/ping" }).catch((e) => e);
        expect((refused as NotAllowed).reason).toBe("not-approved");
    });
});
