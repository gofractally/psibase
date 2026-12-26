import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { protocolRoute } from "./protocol-launch";
import { personalise } from "./sw-core";

const host = "home.tix31.localhost:9657";
const invite = "web+psibase://cryptopoly/invite/host.0123456789ab";
const target = "/@cryptopoly/#invite=host.0123456789ab";
const launch = (link: string) => protocolRoute({ host, pathname: "/", search: "?psibase-launch", hash: "#" + encodeURIComponent(link) });

describe("Home protocol launch", () => {
    it("keeps the link in the fragment and opens the same preview through the installed manifest", () => {
        const manifest = JSON.parse(readFileSync(new URL("../public/manifest.webmanifest", import.meta.url), "utf8"));
        const installed = personalise(manifest, { name: "My chain", scheme: "light" });
        const handler = { protocol: "web+psibase", url: "/?psibase-launch#%s" };
        expect(installed.protocol_handlers).toContainEqual(handler);
        const at = new URL(handler.url.replace("%s", encodeURIComponent(invite)), "https://" + host);
        expect(at.search).toBe("?psibase-launch");
        expect(protocolRoute(at)).toBe(target);
        expect(protocolRoute(new URL(at.origin + target))).toBeUndefined();
    });
    it("checks the exact Home host and port when the sender chose a network", () => {
        expect(launch(invite + "?network=" + host)).toBe(target);
        expect(launch(invite + "?network=" + encodeURIComponent(host))).toBe(target);
        expect(protocolRoute(new URL("https://home.test/?psibase-launch#" + invite + "?network=home.test"))).toBe(target);
        expect(launch(invite.replace("host.", "1-coin."))).toBe("/@cryptopoly/#invite=1-coin.0123456789ab");
    });
    it("ignores ordinary Home and app routes", () => {
        for (const path of ["/", "/#settings", "/?another", "/@other/?psibase-launch", "/@cryptopoly/"]) {
            expect(protocolRoute(new URL("https://" + host + path + "#" + encodeURIComponent(invite)))).toBeUndefined();
        }
    });
    it("rejects malformed substitution escapes without a navigation outside Home", () => {
        for (const hash of ["", "#%", "#%FF", "#%E0%A4", "#" + "a".repeat(1024)]) {
            expect(protocolRoute({ host, pathname: "/", search: "?psibase-launch", hash })).toBe("/");
        }
    });
    it.each([
        "https://cryptopoly/invite/host.0123456789ab",
        "web+psibase://other/invite/host.0123456789ab",
        invite.replace("cryptopoly", "attacker:password@cryptopoly"),
        invite.replace("cryptopoly", "cryptopoly:443"),
        invite.replace("cryptopoly", "cryptopoly.evil"),
        invite.replace("/invite/", "/join/"),
        invite.replace("/invite/", "/other/../invite/"),
        invite.replace("/invite/", "\\invite\\"),
        invite.replace("host.", "user--name."),
        invite.replace("host.", "a".repeat(25) + "."),
        invite.replace("host.", "host%2e."),
        invite.replace("host.", "Host."),
        invite.slice(0, -1),
        invite + "1",
        invite.replace("ab", "AB"),
        invite + "\n",
        invite + "/",
        invite + "#anything",
        invite + "?move=accept",
        invite + "?network=",
        invite + "?network=home.tix31.localhost",
        invite + "?network=home.tix31.localhost:9999",
        invite + "?network=other.example",
        invite + "?network=" + host + "&network=" + host,
        invite + "?network=" + host + "%26move%3Daccept",
        encodeURIComponent(invite),
    ])("returns to Home for an unsupported link %j", (link) => {
        expect(launch(link)).toBe("/");
    });
});
