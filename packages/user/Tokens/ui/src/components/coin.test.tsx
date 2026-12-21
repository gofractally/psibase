// A TOKEN'S COIN ON THE PAGE (gofractally/psibase#2848): what the page
// makes of what the wallet's plugin answers (`coins`). A token's picture
// is its issuer's file and is untrusted: these hold that a drawing reaches
// the document as the `src` of an image and as nothing else, and that
// nothing of a picture is asked of the store but on the plugin's word.
// That an image so made runs no script, asks for nothing and moves
// nothing around it is shown in two browser engines by
// e2e/coin-guard.mjs, on the markup kept here
// (src/fixtures/coin.guard.html).
import fs from "node:fs";
import path from "node:path";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";

// (The node's library, which a page is given by its host: nothing of it is used here.)
vi.mock("@psibase/common-lib", () => ({ account: {}, clientPlugin: () => ({}) }));

import { coinsQuery } from "../generated/coins.pql";
import { BACK_MS, type ShownCoin, coinSrc, zShownCoin } from "../lib/coins";
import { iconAddress } from "../lib/host";
import { Coin, CoinFront, IssuerMark } from "./coin";

const fixture = (name: string) => path.resolve(__dirname, "../fixtures", name);
const bytes = (name: string) => new Uint8Array(fs.readFileSync(fixture(name)));
const hex = (of: Uint8Array) => Buffer.from(of).toString("hex");

/** The drawing an image's `src` holds, read back. */
const drawingOf = (src: string) => {
    expect(src.startsWith("data:image/svg+xml;base64,")).toBe(true);
    return Buffer.from(src.slice("data:image/svg+xml;base64,".length), "base64").toString("utf8");
};
/** Every image of a piece of markup: its `src`. */
const images = (markup: string) => [...markup.matchAll(/<img[^>]*\ssrc="([^"]*)"/g)].map((m) => m[1]);

const PLAIN = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><circle cx="32" cy="32" r="30" fill="#246"/></svg>`;
/** What an issuer must never get into the page: the plugin refuses it, and the page would still only ever show it as an image. */
const HOSTILE = `<svg xmlns="http://www.w3.org/2000/svg" width="100000" height="100000" onload="alert(1)"><script>alert(2)</script><image href="https://elsewhere.example/x.png"/><text>ψ "quoted" &amp; 'more'</text></svg>`;

/** A content id's text, as a token's `icon` is given the page. */
const ICON = "bafkreigh2akiscaildcqabsyg3dfr6chu3fgpregiymsck7e7aqa4s52zy";
const psi = { id: 1, name: "psi", issuer: "psi", icon: ICON };
const drawn = (svg: string, token = 1): ShownCoin => ({ token, svg, image: false });
const stored = (token = 1): ShownCoin => ({ token, svg: "", image: true });
const none = (token = 1): ShownCoin => ({ token, svg: "", image: false });

describe("a registered drawing", () => {
    // The fault this catches: a drawing put into the page as markup
    // (dangerouslySetInnerHTML, an inline <svg>), where its script would
    // be the page's own and its links the page's requests.
    it("is the src of one image and no markup of the page, whatever is in it", () => {
        const markup = renderToStaticMarkup(<CoinFront token={psi} front={drawn(HOSTILE)} size="row" />);
        expect(images(markup)).toHaveLength(1);
        expect(drawingOf(images(markup)[0])).toBe(HOSTILE);
        for (const never of ["<svg", "<script", "alert", "onload", "elsewhere.example", "<image", "100000"])
            expect(markup).not.toContain(never);
        expect(markup).toContain('data-drawn="issuer"');
        expect(markup).toContain('alt=""');
        // (And the store is not asked for the file beside it.)
        expect(markup).not.toContain(ICON);
    });

    it("is carried whole: letters past ASCII, quotes and marks as they were written", () => {
        expect(drawingOf(coinSrc(HOSTILE))).toBe(HOSTILE);
        expect(drawingOf(coinSrc("ψ☾ — 月"))).toBe("ψ☾ — 月");
    });

    // The fault this catches: the box taking its size from the drawing
    // (no size name on the box, the image outside the face that cuts it).
    it("is inside the wallet's own box, whose size is named by the wallet", () => {
        for (const size of ["mark", "arrange", "row", "hero", "large"] as const) {
            const markup = renderToStaticMarkup(<CoinFront token={psi} front={drawn(HOSTILE)} size={size} />);
            expect(markup).toMatch(
                new RegExp(`^<span class="coin" data-testid="coin" data-size="${size}"><span class="coin-face"[^>]*><img [^>]*class="coin-img"[^>]*/></span></span>$`),
            );
        }
    });
});

describe("a picture that is no drawing", () => {
    // The fault this catches: the store asked for a token's file on the
    // page's own judgement: before the plugin answered, for a token the
    // person neither accepted nor issues, or for a file that began as a
    // drawing and was refused (the plugin says `image` for none of them).
    it("is asked of the content store only on the plugin's word", () => {
        // (The page's own address: where it asks its host for a file.)
        const g = globalThis as { window?: unknown };
        g.window = { location: { href: "https://tokens.open.localhost:8080/" } };
        const asked = renderToStaticMarkup(<CoinFront token={psi} front={stored()} size="row" />);
        expect(images(asked)).toEqual([iconAddress(ICON)]);
        expect(asked).toContain('data-drawn="wallet"');
        for (const front of [undefined, none()]) {
            const markup = renderToStaticMarkup(<CoinFront token={psi} front={front} size="row" />);
            expect(images(markup)).toEqual([]);
            expect(markup).not.toContain(ICON);
            // (The wallet's own disc, with the token's number.)
            expect(markup).toContain(">1<");
        }
        delete g.window;
    });

    it("is the wallet's own lettered disc where the token has no picture", () => {
        const markup = renderToStaticMarkup(
            <CoinFront token={{ ...psi, id: 77, name: "", icon: "" }} front={stored(77)} size="row" />,
        );
        expect(images(markup)).toEqual([]);
        expect(markup).toContain('data-drawn="wallet"');
        expect(markup).toContain(">77<");
    });
});

describe("a coin in the list", () => {
    // The fault this catches: a back that is anything but the wallet's
    // own (no issuer's code or file is behind a coin's back).
    it("is a button that shows its front; its back is the wallet's own mark of the issuer", () => {
        const markup = renderToStaticMarkup(
            <Coin token={psi} front={drawn(PLAIN)} size="row" className="row-span-2" />,
        );
        expect(markup).toContain('role="button"');
        expect(markup).toContain('tabindex="0"');
        expect(markup).toContain('aria-pressed="false"');
        expect(markup).not.toContain("data-over");
        expect(markup).toMatch(/data-testid="coin-front" data-drawn="issuer"/);
        expect(markup).toMatch(/class="coin-face coin-face-back" data-testid="coin-back" data-drawn="wallet"/);
        expect(images(markup).map(drawingOf)).toEqual([PLAIN]);
    });

    it("says how long a turned coin shows its back in one place", () => {
        expect(BACK_MS).toBe(7000);
    });

    it("heads an issuer's group with the wallet's own disc, and no image", () => {
        const markup = renderToStaticMarkup(<IssuerMark issuer="psi" />);
        expect(images(markup)).toEqual([]);
        expect(markup).toContain('data-size="mark"');
        expect(markup).toContain(">p<");
    });
});

describe("the coins, of an answer of the plugin's", () => {
    // The fault this catches: the page's query asking otherwise than the
    // plugin's own test did for the same file, or an answer's records not
    // read as the plugin's (client-plugin/tests/coins.rs keeps the files).
    it("are asked as the plugin's own test asked, and read as it answered", () => {
        expect(hex(coinsQuery.request({ tokens: [1, 7, 9] }))).toBe(hex(bytes("coins.request.bin")));
        const read = coinsQuery.read(bytes("coins.answer.bin"));
        if (read.kind !== "data" || !read.data?.coins) throw new Error("not data");
        const coins = read.data.coins.map((coin) => zShownCoin.parse(coin));
        expect(coins.map((coin) => [coin.token, coin.svg !== "", coin.image])).toEqual([
            [1, true, false],
            [7, false, true],
            [9, false, false],
        ]);
        expect(coins[0].svg.startsWith("<svg ")).toBe(true);
    });
});

describe("the markup the image guard is run on", () => {
    // WHAT e2e/coin-guard.mjs DRAWS IN TWO BROWSER ENGINES is this file:
    // the components' own markup for a coin of a row, a large coin, the
    // coin at the head of a token's screen and a coin of a row that is
    // being arranged, each with a plain drawing that the walk replaces by
    // a hostile one. It is kept equal to what the components make
    // (COIN_WRITE_FIXTURES=1 writes it), so the walk is of the page's
    // markup and not of a copy that went its own way.
    it("is what the components make", () => {
        const cases: [string, React.ReactElement][] = [
            ["row", <Coin token={psi} front={drawn(PLAIN)} size="row" />],
            ["large", <Coin token={psi} front={drawn(PLAIN)} size="large" />],
            ["hero", <CoinFront token={psi} front={drawn(PLAIN)} size="hero" />],
            ["arrange", <CoinFront token={psi} front={drawn(PLAIN)} size="arrange" />],
        ];
        const made = cases
            .map(([name, element]) => `<div data-case="${name}">${renderToStaticMarkup(element)}</div>\n`)
            .join("");
        const file = fixture("coin.guard.html");
        if (process.env.COIN_WRITE_FIXTURES) fs.writeFileSync(file, made);
        expect(fs.readFileSync(file, "utf8")).toBe(made);
        // (Every drawing in it is the plain one: the walk knows what it replaces.)
        expect(new Set(images(made).map(drawingOf))).toEqual(new Set([PLAIN]));
        expect(images(made)).toHaveLength(4);
    });
});
