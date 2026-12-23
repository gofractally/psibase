// A TOKEN'S COIN ON THE PAGE (gofractally/psibase#2848): what the page
// makes of what the wallet's plugin answers (`coins`). A token's picture,
// its issuer's mark and the words on its rim are its issuer's and are
// untrusted: these hold that a drawing reaches the document as the `src`
// of an image and as nothing else (a front's, a back's and a half's
// alike), that words reach it as text and as nothing else, and that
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
import { BACK_MS, type CoinHalf, type ShownCoin, coinSrc, halfLetter, zShownCoin } from "../lib/coins";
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
/** Another plain drawing, of another colour: told from `PLAIN` by a pixel (e2e/coin-guard.mjs). */
const OTHER = PLAIN.replace("#246", "#a52");
/** What an issuer must never get into the page: the plugin refuses it, and the page would still only ever show it as an image. */
const HOSTILE = `<svg xmlns="http://www.w3.org/2000/svg" width="100000" height="100000" onload="alert(1)"><script>alert(2)</script><image href="https://elsewhere.example/x.png"/><text>ψ "quoted" &amp; 'more'</text></svg>`;

/** A content id's text, as a token's `icon` is given the page. */
const ICON = "bafkreigh2akiscaildcqabsyg3dfr6chu3fgpregiymsck7e7aqa4s52zy";
const psi = { id: 1, name: "psi", issuer: "psi", icon: ICON };
/** A coin of which nothing is registered. */
const none = (token = 1): ShownCoin => ({
    token,
    svg: "",
    image: false,
    rim: "",
    backSvg: "",
    backImage: "",
    halves: [],
});
const drawn = (svg: string, token = 1): ShownCoin => ({ ...none(token), svg });
const stored = (token = 1): ShownCoin => ({ ...none(token), image: true });
/** Another content id's text: an issuer's mark, or a half's picture, that is no drawing. */
const MARK = "bafkreihdwdcefgh4dqkjv67uzcmw7ojee6xedzdetojuzjevtenxquvyku";
const half = (token: number, name: string, svg = "", image = ""): CoinHalf => ({ token, name, svg, image });
/** The page's own address: where it asks its host for a file of the store. */
const atThePage = <T,>(made: () => T): T => {
    const g = globalThis as { window?: unknown };
    g.window = { location: { href: "https://tokens.open.localhost:8080/" } };
    try {
        return made();
    } finally {
        delete g.window;
    }
};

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
    // The fault this catches: a back drawn from anything but what the
    // plugin answered: where it answered no mark, the wallet's own disc.
    it("is a button that shows its front; with no registered mark its back is the wallet's own disc of the issuer", () => {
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

    it("heads an issuer's group with the wallet's own disc, and no image, where no mark is registered", () => {
        for (const coin of [undefined, none(), drawn(PLAIN)]) {
            const markup = renderToStaticMarkup(<IssuerMark issuer="psi" coin={coin} />);
            expect(images(markup)).toEqual([]);
            expect(markup).toContain('data-size="mark"');
            expect(markup).toContain('data-drawn="wallet"');
            expect(markup).toContain(">p<");
        }
    });
});

describe("an issuer's registered mark", () => {
    // The fault this catches: a mark put into the page as markup; the
    // front's picture taken for the back's, or the other way round; the
    // wallet's own disc drawn over or under a registered mark.
    it("is a coin's back: a drawing only as the src of one image, whatever is in it", () => {
        const markup = renderToStaticMarkup(
            <Coin token={psi} front={{ ...drawn(PLAIN), backSvg: HOSTILE }} size="row" />,
        );
        expect(markup).toMatch(/data-testid="coin-front" data-drawn="issuer"/);
        expect(markup).toMatch(/class="coin-face coin-face-back" data-testid="coin-back" data-drawn="issuer"/);
        // (The front's drawing, then the back's: each one image.)
        expect(images(markup).map(drawingOf)).toEqual([PLAIN, HOSTILE]);
        for (const never of ["<script", "alert", "onload", "elsewhere.example", "<image", "100000"])
            expect(markup).not.toContain(never);
        // (No disc of the wallet's beside the mark.)
        expect(markup).not.toContain(">p<");
    });

    // The fault this catches: the store asked for a mark the plugin did
    // not name (of a token the person neither accepted nor issues the
    // plugin names none), or asked by anything but the id it named.
    it("that is no drawing is an image of the content store, by the id the plugin named and no other", () => {
        const markup = atThePage(() =>
            renderToStaticMarkup(<Coin token={psi} front={{ ...drawn(PLAIN), backImage: MARK }} size="row" />),
        );
        expect(markup).toMatch(/data-testid="coin-back" data-drawn="stored"/);
        expect(images(markup)).toEqual([coinSrc(PLAIN), iconAddress(MARK, "https://tokens.open.localhost:8080/")]);
        expect(markup).not.toContain(ICON);
    });

    it("heads its issuer's group, from any coin of the group that has it", () => {
        const markup = renderToStaticMarkup(<IssuerMark issuer="psi" coin={{ ...none(), backSvg: PLAIN }} />);
        expect(images(markup).map(drawingOf)).toEqual([PLAIN]);
        expect(markup).toContain('data-drawn="issuer"');
        expect(markup).toContain('data-size="mark"');
        expect(markup).not.toContain(">p<");
    });
});

describe("the words on a rim", () => {
    const RIM = `2026-12-20 <b>"&'`;
    // The fault this catches: an issuer's words put into the page as
    // markup; the words drawn where they cannot be read (on a coin of a
    // group's head, on one that is being arranged); words drawn on a
    // coin's back.
    it("are a text of the page over the front, at the sizes they can be read at, and never markup", () => {
        for (const size of ["row", "hero", "large"] as const) {
            const markup = renderToStaticMarkup(<CoinFront token={psi} front={{ ...drawn(PLAIN), rim: RIM }} size={size} />);
            expect(markup).toContain("2026-12-20 &lt;b&gt;&quot;&amp;&#x27;</textPath>");
            expect(markup).not.toContain("<b>");
            // (Inside the front's face, after its picture: cut to the coin's circle with it.)
            expect(markup).toMatch(/<span class="coin-face" data-testid="coin-front" data-drawn="issuer"><img [^>]*\/><svg class="coin-rim"/);
            // (The line the words follow is this coin's own.)
            const line = /<path id="([A-Za-z0-9]+)"/.exec(markup)?.[1];
            expect(line).toBeTruthy();
            expect(markup).toContain(`<textPath href="#${line}"`);
        }
        for (const size of ["mark", "arrange"] as const) {
            const markup = renderToStaticMarkup(<CoinFront token={psi} front={{ ...drawn(PLAIN), rim: RIM }} size={size} />);
            expect(markup).not.toContain("coin-rim");
            expect(markup).not.toContain("2026");
        }
    });

    it("are over whatever the front is, are not on the back, and are not drawn where there are none", () => {
        const turned = renderToStaticMarkup(<Coin token={psi} front={{ ...none(), rim: "MMXXVI" }} size="row" />);
        expect(turned.match(/class="coin-rim"/g)).toHaveLength(1);
        expect(turned.indexOf("coin-rim")).toBeLessThan(turned.indexOf("coin-face-back"));
        expect(renderToStaticMarkup(<Coin token={psi} front={drawn(PLAIN)} size="row" />)).not.toContain("coin-rim");
    });

    it("of two coins on one page follow each its own line", () => {
        const markup = renderToStaticMarkup(
            <>
                <CoinFront token={psi} front={{ ...none(), rim: "one" }} size="row" />
                <CoinFront token={psi} front={{ ...none(2), rim: "two" }} size="row" />
            </>,
        );
        const lines = [...markup.matchAll(/<path id="([^"]+)"/g)].map((m) => m[1]);
        expect(lines).toHaveLength(2);
        expect(new Set(lines).size).toBe(2);
    });
});

describe("a coin that stands for two other tokens", () => {
    const pool = (a: CoinHalf, b: CoinHalf): ShownCoin => ({ ...none(4), halves: [a, b] });
    // The fault this catches: a half's drawing put into the page as
    // markup; the halves in another order than the issuer's; a half
    // shown by anything but its own token's picture.
    it("is the two tokens' own pictures, a half each, in the issuer's order: drawings only as images", () => {
        const markup = renderToStaticMarkup(
            <CoinFront
                token={{ id: 4, name: "pool", issuer: "carol", icon: "" }}
                front={pool(half(1, "psi", PLAIN), half(2, "carol.tin", HOSTILE))}
                size="row"
            />,
        );
        expect(markup).toContain('data-drawn="halves"');
        expect([...markup.matchAll(/data-testid="coin-half" data-token="(\d+)"/g)].map((m) => m[1])).toEqual(["1", "2"]);
        expect(markup).toMatch(/class="coin-half" data-testid="coin-half" data-token="1"/);
        expect(markup).toMatch(/class="coin-half coin-half-right" data-testid="coin-half" data-token="2"/);
        expect(images(markup).map(drawingOf)).toEqual([PLAIN, HOSTILE]);
        for (const never of ["<script", "alert", "onload", "elsewhere.example", "<image"]) expect(markup).not.toContain(never);
    });

    // The fault this catches: the store asked for a half's picture that
    // the plugin did not name; a half with no picture drawn as nothing.
    it("draws a half that is no drawing from the store by the id the plugin named, and a half with no picture as the wallet's own lettered half", () => {
        const markup = atThePage(() =>
            renderToStaticMarkup(
                <CoinFront
                    token={{ id: 4, name: "pool", issuer: "carol", icon: "" }}
                    front={pool(half(7, "dave.gold", "", MARK), half(12, "carol.tin"))}
                    size="row"
                />,
            ),
        );
        expect(images(markup)).toEqual([iconAddress(MARK, "https://tokens.open.localhost:8080/")]);
        // (tin's own half: its letter, the first of its own name.)
        expect(markup).toMatch(/class="coin-letter">t</);
        expect(halfLetter(half(12, "carol.tin"))).toBe("t");
        expect(halfLetter(half(12, "carol.9lives"))).toBe("12");
        expect(halfLetter(half(12, ""))).toBe("12");
    });

    // The fault this catches: halves drawn over a picture the issuer
    // registered for the token itself, or made of one token, or of three.
    it("only where the token has no picture of its own and the plugin answered exactly two", () => {
        const halves = [half(1, "psi", PLAIN), half(2, "carol.tin", PLAIN)];
        const own = renderToStaticMarkup(<CoinFront token={psi} front={{ ...drawn(HOSTILE), halves }} size="row" />);
        expect(own).toContain('data-drawn="issuer"');
        expect(images(own).map(drawingOf)).toEqual([HOSTILE]);
        const kept = atThePage(() => renderToStaticMarkup(<CoinFront token={psi} front={{ ...stored(), halves }} size="row" />));
        expect(kept).toContain('data-drawn="wallet"');
        expect(kept).not.toContain("coin-half");
        for (const count of [0, 1, 3]) {
            const markup = renderToStaticMarkup(
                <CoinFront token={psi} front={{ ...none(), halves: [...halves, ...halves].slice(0, count) }} size="row" />,
            );
            expect(markup).toContain('data-drawn="wallet"');
            expect(markup).not.toContain("coin-half");
        }
    });
});

describe("the coins, of an answer of the plugin's", () => {
    // The fault this catches: the page's query asking otherwise than the
    // plugin's own test did for the same file, or an answer's records not
    // read as the plugin's (client-plugin/tests/display.rs keeps the
    // files: psi, a pool's share, what the person issues, and what
    // somebody keeps for her).
    it("are asked as the plugin's own test asked, and read as it answered", () => {
        expect(hex(coinsQuery.request({ tokens: [1, 4, 3, 9] }))).toBe(hex(bytes("coins.request.bin")));
        const read = coinsQuery.read(bytes("coins.answer.bin"));
        if (read.kind !== "data" || !read.data?.coins) throw new Error("not data");
        const coins = read.data.coins.map((coin) => zShownCoin.parse(coin));
        expect(coins.map((coin) => coin.token)).toEqual([1, 4, 3, 9]);
        const [psiCoin, pool, own, kept] = coins;
        // psi: its picture a drawing, psi's registered mark a drawing.
        expect(psiCoin.svg.startsWith("<svg ")).toBe(true);
        expect(psiCoin.backSvg.startsWith("<svg ")).toBe(true);
        expect(psiCoin.backSvg).not.toBe(psiCoin.svg);
        expect([psiCoin.image, psiCoin.rim, psiCoin.backImage, psiCoin.halves]).toEqual([false, "", "", []]);
        // The pool's share: two halves by their own pictures and unique
        // names; its issuer's mark an image of the store, named by its
        // content id's text.
        expect(pool.halves.map((h) => [h.token, h.name, h.svg !== "", h.image])).toEqual([
            [1, "psi", true, ""],
            [2, "carol.tin", true, ""],
        ]);
        expect(pool.halves[0].svg).toBe(psiCoin.svg);
        expect(pool.backSvg).toBe("");
        expect(pool.backImage).toMatch(/^baf[a-z2-7]{50,}$/);
        // What she issues: words on the rim.
        expect([own.rim, own.svg, own.backSvg, own.backImage]).toEqual(["MMXXVI", "", "", ""]);
        // What somebody keeps for her: nothing of it.
        expect(kept).toEqual(none(9));
    });
});

describe("the markup the image guard is run on", () => {
    // WHAT e2e/coin-guard.mjs DRAWS IN TWO BROWSER ENGINES is this file:
    // the components' own markup for a coin of a row, a large coin, the
    // coin at the head of a token's screen, a coin of a row that is
    // being arranged, a coin of two halves, a coin with a registered
    // mark on its back, a coin with words on its rim and a coin with no
    // picture and words on its rim, each drawing a plain one that the
    // walk replaces by a hostile one. It is kept equal to what the components make
    // (COIN_WRITE_FIXTURES=1 writes it), so the walk is of the page's
    // markup and not of a copy that went its own way.
    it("is what the components make", () => {
        const cases: [string, React.ReactElement][] = [
            ["row", <Coin token={psi} front={drawn(PLAIN)} size="row" />],
            ["large", <Coin token={psi} front={drawn(PLAIN)} size="large" />],
            ["hero", <CoinFront token={psi} front={drawn(PLAIN)} size="hero" />],
            ["arrange", <CoinFront token={psi} front={drawn(PLAIN)} size="arrange" />],
            // A coin of two halves, a coin whose back is its issuer's
            // registered mark, and a coin with words on its rim. (The
            // second half and the mark are of another colour than the
            // first half and the front: the walk tells them apart.)
            [
                "halves",
                <CoinFront
                    token={psi}
                    front={{ ...none(), halves: [half(1, "psi", PLAIN), half(2, "carol.tin", OTHER)] }}
                    size="row"
                />,
            ],
            ["back", <Coin token={psi} front={{ ...drawn(PLAIN), backSvg: OTHER }} size="row" />],
            ["rim", <CoinFront token={psi} front={{ ...drawn(PLAIN), rim: "2026-12-20" }} size="hero" />],
            // (And words on the rim of a coin with no picture: over the wallet's own disc.)
            ["rimdisc", <CoinFront token={psi} front={{ ...none(), rim: "MMXXVI" }} size="row" />],
        ];
        const made = cases
            .map(([name, element]) => `<div data-case="${name}">${renderToStaticMarkup(element)}</div>\n`)
            .join("");
        const file = fixture("coin.guard.html");
        if (process.env.COIN_WRITE_FIXTURES) fs.writeFileSync(file, made);
        expect(fs.readFileSync(file, "utf8")).toBe(made);
        // (Every drawing in it is one of the two plain ones: the walk
        // knows what it replaces, and tells the two by their colours.)
        expect(new Set(images(made).map(drawingOf))).toEqual(new Set([PLAIN, OTHER]));
        expect(images(made)).toHaveLength(9);
    });
});
