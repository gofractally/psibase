// WHAT A TOKEN'S ISSUER SAYS OF IT, ON THE PAGE (gofractally/psibase#2848):
// a display name and a description that its issuer registered with the
// token service, as the wallet's plugin answers them. They are the
// issuer's words and are untrusted: these hold that they are drawn as
// quiet text beside a token's unique name and never in its place, never
// as markup, and where in a row of the person's list they are drawn at
// all. (What the plugin takes out of them before they come here is its
// own tests': client-plugin/tests/display.rs.)
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";

// (The node's library, which a page is given by its host: nothing of it is used here.)
vi.mock("@psibase/common-lib", () => ({ account: {}, clientPlugin: () => ({}) }));

import type { ListedToken } from "../lib/token-list";
import { IssuerWords } from "./issuer-words";
import { RowWords } from "./token-list";

describe("what a token's issuer says of it", () => {
    // The fault this catches: the words drawn as the token's name is (in
    // its weight, or without the quotation marks that say whose they
    // are), or not set apart from the direction of the text around them.
    it("is quiet text: the display name in quotation marks, then the description, each set apart from the direction of the text around it", () => {
        expect(renderToStaticMarkup(<IssuerWords displayName="Psi" description="The network's token" />)).toBe(
            `<div class="text-muted-foreground" data-testid="issuer-words">` +
                `<span class="font-medium" data-testid="issuer-display-name">“<bdi>Psi</bdi>”</span>` +
                ` · <bdi data-testid="issuer-description">The network&#x27;s token</bdi></div>`,
        );
    });

    it("is one of the two alone where the issuer said one, and nothing at all where it said neither", () => {
        const name = renderToStaticMarkup(<IssuerWords displayName="Psi" description="" />);
        expect(name).toContain("“<bdi>Psi</bdi>”");
        expect(name).not.toContain(" · ");
        expect(name).not.toContain("issuer-description");
        const description = renderToStaticMarkup(<IssuerWords displayName="" description="A share of the pool" />);
        expect(description).toContain(`<bdi data-testid="issuer-description">A share of the pool</bdi>`);
        expect(description).not.toContain("“");
        expect(description).not.toContain(" · ");
        expect(renderToStaticMarkup(<IssuerWords displayName="" description="" />)).toBe("");
    });

    // The fault this catches: an issuer's words put into the page as
    // markup, or read for an account's name or an address and drawn as one.
    it("is never markup, and nothing in it is drawn as an account or a link", () => {
        const markup = renderToStaticMarkup(
            <IssuerWords displayName={`<b>@psi</b>`} description={`<a href="https://elsewhere.example">@bob pays</a>`} />,
        );
        expect(markup).toContain("“<bdi>&lt;b&gt;@psi&lt;/b&gt;</bdi>”");
        expect(markup).toContain("&lt;a href=&quot;https://elsewhere.example&quot;&gt;@bob pays&lt;/a&gt;");
        for (const never of ["<b>", "<a", "href=\"", "account"]) expect(markup).not.toContain(never);
    });
});

describe("a row of the person's list", () => {
    const row = (own_name: string) =>
        ({
            token: { id: 4 },
            token_name: "carol.pool",
            own_name,
            display_name: "Tin and psi",
            description: "A share of the pool",
            waiting: false,
            status: "",
        }) as unknown as ListedToken;

    // The fault this catches: the display name in the unique name's
    // place, or before it.
    it("says what the issuer says under the token's unique name, which stays first and whole", () => {
        const markup = renderToStaticMarkup(<RowWords row={row("")} said />);
        const unique = markup.indexOf(">carol.pool<");
        const said = markup.indexOf('data-testid="issuer-words"');
        expect(unique).toBeGreaterThan(-1);
        expect(said).toBeGreaterThan(unique);
        expect(markup).toContain("“<bdi>Tin and psi</bdi>”");
        expect(markup).toContain(">A share of the pool</bdi>");
    });

    // The fault this catches: a third name beside the two a person who
    // named a token already reads (their own, and the unique one).
    it("that the person named says their name and the unique name, and not the issuer's words", () => {
        const markup = renderToStaticMarkup(<RowWords row={row("Roof fund")} said />);
        expect(markup).toContain('data-testid="token-own-name">Roof fund<');
        expect(markup).toMatch(/data-testid="token-unique">.*>carol\.pool</);
        expect(markup).not.toContain("issuer-words");
        expect(markup).not.toContain("Tin and psi");
    });

    it("that is being arranged says the unique name alone", () => {
        const markup = renderToStaticMarkup(<RowWords row={row("")} />);
        expect(markup).toContain(">carol.pool<");
        expect(markup).not.toContain("issuer-words");
        expect(markup).not.toContain("Tin and psi");
    });
});
