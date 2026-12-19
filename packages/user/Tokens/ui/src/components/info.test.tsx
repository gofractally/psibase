import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";

import { noteTokens } from "../lib/wallet";
import { Info, TokenName } from "./info";

// A TOKEN'S NAME ON A PAGE: its label, exactly as the plugin gives it,
// with nothing beside it.

const token = (id: number, label: string) => ({
    id,
    precision: 4,
    name: "btc-main",
    label,
    issuer: "bridge-a",
    unrecallable: false,
    unfreezable: false,
    approvesHolders: false,
    openToAll: true,
    issuerSeesAll: false,
    keepsHistory: false,
    uncancellable: false,
    proxies: 0,
    mayProxy: 0,
    cancelled: 0,
    issued: "0",
    retired: "0",
    maxIssued: "1",
    icon: "",
});

describe("a token's name, as every screen shows it", () => {
    noteTokens([token(1, "bridge-a.btc-main"), token(2, "psi")]);

    it("is its label, with nothing to explain", () => {
        const markup = renderToStaticMarkup(<TokenName tokenId={1} />);
        expect(markup).toContain(">bridge-a.btc-main<");
        expect(markup).not.toContain('data-testid="info"');
    });

    it("is written as given: no capitals are put in", () => {
        const markup = renderToStaticMarkup(<TokenName tokenId={2} />);
        expect(markup).toContain(">psi<");
        expect(markup).not.toContain('data-testid="info"');
    });

    it("is the name a row came with, where the plugin gave one", () => {
        expect(renderToStaticMarkup(<TokenName tokenId={2} name="alice.gold" />)).toContain(">alice.gold<");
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
