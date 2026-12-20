// A TOKEN'S COIN ON THE PAGE (gofractally/psibase#2848, stage B): what the
// page makes of what the wallet's plugin answers (`coins`). An issuer's
// drawing is untrusted: these hold that it reaches the document as the
// `src` of an image and as nothing else. That an image so made runs no
// script, asks for nothing and moves nothing around it is shown in two
// browser engines by e2e/coin-guard.mjs, on the markup kept here
// (src/fixtures/coin.guard.html).
import fs from "node:fs";
import path from "node:path";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";

// (The node's library, which a page is given by its host: nothing of it is used here.)
vi.mock("@psibase/common-lib", () => ({ account: {}, clientPlugin: () => ({}) }));

import { coinsQuery } from "../generated/coins.pql";
import { BACK_MS, type ShownCoin, coinSrc, halfLetter, hasCoin, zShownCoin } from "../lib/coins";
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

const psi = { id: 1, name: "psi", issuer: "psi", icon: "" };
const drawn = (svg: string, token = 1): ShownCoin => ({ token, svg, halves: [] });
const none = (token = 1): ShownCoin => ({ token, svg: "", halves: [] });

describe("an issuer's drawing", () => {
    // The fault this catches: a drawing put into the page as markup
    // (dangerouslySetInnerHTML, an inline <svg>), where its script would
    // be the page's own and its links the page's requests.
    it("is the src of one image and no markup of the page, whatever is in it", () => {
        const markup = renderToStaticMarkup(
            <CoinFront token={psi} accepted front={drawn(HOSTILE)} size="row" />,
        );
        expect(images(markup)).toHaveLength(1);
        expect(drawingOf(images(markup)[0])).toBe(HOSTILE);
        for (const never of ["<svg", "<script", "alert", "onload", "elsewhere.example", "<image", "100000"])
            expect(markup).not.toContain(never);
        expect(markup).toContain('data-drawn="issuer"');
        expect(markup).toContain('alt=""');
    });

    it("is carried whole: letters past ASCII, quotes and marks as they were written", () => {
        expect(drawingOf(coinSrc(HOSTILE))).toBe(HOSTILE);
        expect(drawingOf(coinSrc("ψ☾ — 月"))).toBe("ψ☾ — 月");
    });

    // The fault this catches: the box taking its size from the drawing
    // (no size name on the box, the image outside the face that cuts it).
    it("is inside the wallet's own box, whose size is named by the wallet", () => {
        for (const size of ["mark", "arrange", "row", "hero", "large"] as const) {
            const markup = renderToStaticMarkup(
                <CoinFront token={psi} accepted front={drawn(HOSTILE)} size={size} />,
            );
            expect(markup).toMatch(
                new RegExp(`^<span class="coin" data-testid="coin" data-size="${size}"><span class="coin-face"[^>]*><img [^>]*class="coin-img"[^>]*/></span></span>$`),
            );
        }
    });
});

describe("a coin the issuer's plugin drew nothing for", () => {
    it("is the wallet's own lettered disc, and no image is made", () => {
        for (const front of [undefined, none()]) {
            const markup = renderToStaticMarkup(
                <CoinFront token={{ ...psi, id: 77, name: "" }} accepted={false} front={front} size="row" />,
            );
            expect(images(markup)).toEqual([]);
            expect(markup).toContain('data-drawn="wallet"');
            expect(markup).toContain(">77<");
            expect(hasCoin(front)).toBe(false);
        }
    });
});

describe("a coin that is the halves of two other tokens' coins", () => {
    const halves = (left: string, right: string): ShownCoin => ({
        token: 20,
        svg: "",
        halves: [
            { token: 1, label: "psi", svg: left },
            { token: 7, label: "tkbznonku.gold", svg: right },
        ],
    });

    // The fault this catches: the halves drawn the other way round, a
    // half's drawing put in as markup, or a half with no drawing left out.
    it("is the first token's left half and the second's right, each an image or the wallet's own plain half", () => {
        const markup = renderToStaticMarkup(
            <CoinFront token={{ ...psi, id: 20 }} accepted front={halves(PLAIN, "")} size="row" />,
        );
        expect(markup).toContain('data-drawn="halves"');
        const order = [...markup.matchAll(/<span class="(coin-half[^"]*)" data-testid="coin-half" data-token="(\d+)"/g)].map((m) => [m[1], m[2]]);
        expect(order).toEqual([
            ["coin-half", "1"],
            ["coin-half coin-half-right", "7"],
        ]);
        expect(images(markup).map(drawingOf)).toEqual([PLAIN]);
        // (gold has no drawing: its own letter, on the wallet's colour for token 7.)
        expect(markup).toContain('<span class="coin-letter">g</span>');
        expect(markup).toContain(`hsl(${(7 * 137) % 360} 55% 40%)`);
        expect(markup).not.toContain("<svg");
    });

    it("letters a plain half with the token's own name, or its number where it has none", () => {
        expect(halfLetter({ token: 7, label: "tkbznonku.gold", svg: "" })).toBe("g");
        expect(halfLetter({ token: 1, label: "psi", svg: "" })).toBe("p");
        expect(halfLetter({ token: 9, label: "", svg: "" })).toBe("9");
        expect(halfLetter({ token: 9, label: "bob.2pts", svg: "" })).toBe("9");
    });

    it("is not halves with one half, or with a drawing beside them: a drawing is what is shown", () => {
        const one = renderToStaticMarkup(
            <CoinFront
                token={psi}
                accepted
                front={{ token: 1, svg: "", halves: [{ token: 7, label: "gold", svg: PLAIN }] }}
                size="row"
            />,
        );
        expect(one).toContain('data-drawn="wallet"');
        expect(images(one)).toEqual([]);
        const both = renderToStaticMarkup(
            <CoinFront token={psi} accepted front={{ ...halves(PLAIN, PLAIN), svg: HOSTILE }} size="row" />,
        );
        expect(both).toContain('data-drawn="issuer"');
        expect(images(both).map(drawingOf)).toEqual([HOSTILE]);
    });
});

describe("a coin in the list", () => {
    // The fault this catches: a back asked for, or drawn from the
    // issuer, before anybody turned the coin.
    it("is a button that shows its front; its back is the wallet's own mark until it is turned", () => {
        const markup = renderToStaticMarkup(
            <Coin user="alice" token={psi} accepted front={drawn(PLAIN)} size="row" className="row-span-2" />,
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
});

describe("the coins, of an answer of the plugin's", () => {
    // The fault this catches: the page's query asking otherwise than the
    // plugin's own test did for the same file, or an answer's records not
    // read as the plugin's (client-plugin/tests/coins.rs keeps the files).
    it("are asked as the plugin's own test asked, and read as it answered", () => {
        expect(hex(coinsQuery.request({ tokens: [1, 9, 20], side: 0, detail: 0 }))).toBe(hex(bytes("coins.request.bin")));
        const read = coinsQuery.read(bytes("coins.answer.bin"));
        if (read.kind !== "data" || !read.data?.coins) throw new Error("not data");
        const coins = read.data.coins.map((coin) => zShownCoin.parse(coin));
        expect(coins.map((coin) => [coin.token, coin.svg !== "", coin.halves.map((half) => [half.token, half.label, half.svg !== ""])])).toEqual([
            [1, true, []],
            [9, false, []],
            [20, false, [[1, "psi", true], [7, "tkbznonku.gold", false]]],
        ]);
        expect(coins.map(hasCoin)).toEqual([true, false, true]);
        expect(coins[0].svg).toBe(coins[2].halves[0].svg);
    });
});

describe("the markup the image guard is run on", () => {
    // WHAT e2e/coin-guard.mjs DRAWS IN TWO BROWSER ENGINES is this file:
    // the components' own markup for a coin of a row, a large coin, an
    // issuer's mark and a coin of two halves, each with a plain drawing
    // that the walk replaces by a hostile one. It is kept equal to what
    // the components make (COIN_WRITE_FIXTURES=1 writes it), so the walk
    // is of the page's markup and not of a copy that went its own way.
    it("is what the components make", () => {
        const cases: [string, React.ReactElement][] = [
            ["row", <Coin user="alice" token={psi} accepted front={drawn(PLAIN)} size="row" />],
            ["large", <Coin user="alice" token={psi} accepted front={drawn(PLAIN)} size="large" />],
            ["mark", <IssuerMark issuer="psi" back={drawn(PLAIN)} />],
            [
                "halves",
                <CoinFront
                    token={{ ...psi, id: 20 }}
                    accepted
                    front={{
                        token: 20,
                        svg: "",
                        halves: [
                            { token: 1, label: "psi", svg: PLAIN },
                            { token: 7, label: "gold", svg: PLAIN },
                        ],
                    }}
                    size="row"
                />,
            ],
        ];
        const made = cases
            .map(([name, element]) => `<div data-case="${name}">${renderToStaticMarkup(element)}</div>\n`)
            .join("");
        const file = fixture("coin.guard.html");
        if (process.env.COIN_WRITE_FIXTURES) fs.writeFileSync(file, made);
        expect(fs.readFileSync(file, "utf8")).toBe(made);
        // (Every drawing in it is the plain one: the walk knows what it replaces.)
        expect(new Set(images(made).map(drawingOf))).toEqual(new Set([PLAIN]));
        expect(images(made)).toHaveLength(5);
    });
});
