import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";

import { noteTokens } from "../lib/wallet";
import { Info, TokenName } from "./info";

// A TOKEN'S NAME ON A PAGE: what the plugin calls it; and where that is a
// symbol registered on this network, the (i) beside it, behind which is
// the issuer's own name of the token. A token called by its issuer's
// name has no (i): there is nothing more to say.

const token = (id: number, symbol: string, issuerName: string) => ({
    id,
    precision: 4,
    symbol,
    name: "PSI",
    group: "open",
    issuerName,
    label: symbol ? symbol.toUpperCase() : issuerName,
    issuer: "bridge",
    unrecallable: false,
    unfreezable: false,
    approvesHolders: false,
    openToAll: true,
    issuerSeesAll: false,
    uncancellable: false,
    proxies: 0,
    mayProxy: 0,
    cancelled: 0,
    issued: "0",
    retired: "0",
    maxIssued: "1",
    iconHash: "",
});

describe("a token's name, as every screen shows it", () => {
    noteTokens([token(1, "", "bridge.open.PSI"), token(2, "psi", "bridge.closed.PSI")]);

    it("is its issuer's name of it where no symbol is registered, with nothing to explain", () => {
        const markup = renderToStaticMarkup(<TokenName tokenId={1} />);
        expect(markup).toContain(">bridge.open.PSI<");
        expect(markup).not.toContain('data-testid="info"');
    });

    it("is its symbol where one is registered, with an (i) for the issuer's name", () => {
        const markup = renderToStaticMarkup(<TokenName tokenId={2} />);
        expect(markup).toContain(">PSI<");
        expect(markup).toContain('data-testid="info"');
        expect(markup).toContain('aria-label="About PSI"');
        // (What the (i) opens is not in the page until it is pressed.)
        expect(markup).not.toContain("bridge.closed.PSI");
    });

    it("is its number for a token nothing was told of", () => {
        expect(renderToStaticMarkup(<TokenName tokenId={77} />)).toContain(">Token #77<");
    });
});

describe("the (i)", () => {
    it("is a button that says what it explains, and keeps the explanation off the page until pressed", () => {
        const markup = renderToStaticMarkup(<Info about="About fees">Fees pay for the network.</Info>);
        expect(markup).toContain('aria-label="About fees"');
        expect(markup).toContain('type="button"');
        expect(markup).not.toContain("Fees pay for the network.");
    });
});
