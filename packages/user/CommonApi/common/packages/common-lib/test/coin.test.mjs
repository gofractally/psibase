// A token's coin (src/coin.ts): the ring from the issuer alone and the face from issuer and name, by SHA-256 of the
// stated bytes, each choice from its own bits; the answers and the drawings this recipe gives for ever; colours an
// eye tells apart, on a light and on a dark page; markup that is safe to place any number of times in one
// document; a picture inside the issuer's ring; and the recipe's count.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { test } from "node:test";

const { COIN_BANDS, COIN_BLANKS, COIN_CENTRES, COIN_EDGES, COIN_FIELDS, COIN_FOLDS, COIN_INKS, COIN_KINDS, COIN_LARGE_FROM, COIN_MARKS, COIN_METALS, COIN_POSES, COIN_RECIPE, coinLooks, tokenCoin } = await import("../src/coin.ts");

// ---- reading the markup ----

const SHAPE = ["cx", "cy", "r", "x", "y", "width", "height", "rx", "d", "fill", "fill-opacity", "stroke", "stroke-width", "stroke-opacity", "stroke-linejoin", "stroke-dasharray"];
const ALLOWED = {
    svg: ["xmlns", "width", "height", "viewBox", "role", "aria-label"],
    circle: SHAPE,
    rect: SHAPE,
    path: SHAPE,
    image: ["href", "x", "y", "width", "height", "preserveAspectRatio", "clip-path"],
};

/**
 * The markup's elements, in order, or a throw: a strict reader. Elements with quoted attributes and nothing else
 * (no text, no comment, no declaration), each closed, `&` only as one of the five escapes.
 */
const read = (markup) => {
    const elements = [];
    const open = [];
    let rest = markup;
    while (rest.length) {
        const found = /^<\/([A-Za-z][\w-]*)()()>/.exec(rest) ?? /^<([A-Za-z][\w-]*)((?:\s[\w:-]+="[^"<>]*")*)(\/?)>/.exec(rest);
        assert.ok(found, `not an element: ${rest.slice(0, 80)}`);
        const [whole, name, attributes, empty] = found;
        if (whole.startsWith("</")) assert.equal(open.pop(), name, `what closes is what was open: ${name}`);
        else {
            const has = {};
            for (const [, key, value] of attributes.matchAll(/\s([\w:-]+)="([^"]*)"/g)) {
                assert.ok(!(key in has), `${key} twice`);
                assert.ok(!/&(?!(?:amp|lt|gt|quot|#39);)/.test(value), `a bare & in ${key}`);
                has[key] = value.replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&amp;/g, "&");
            }
            elements.push({ name, has, depth: open.length });
            if (!empty) open.push(name);
        }
        rest = rest.slice(whole.length);
    }
    assert.deepEqual(open, [], "every element is closed");
    return elements;
};

/** `read`, and nothing in it but a coin's drawing: no script, no handler, no `id`, no style, no address but a picture's. */
const drawing = (markup, picture) => {
    const elements = read(markup);
    for (const element of elements) {
        assert.ok(element.name in ALLOWED, `an element that draws: <${element.name}>`);
        for (const [key, value] of Object.entries(element.has)) {
            assert.ok(ALLOWED[element.name].includes(key), `<${element.name}> has ${key}`);
            if (key === "fill" || key === "stroke") assert.match(value, /^(none|hsl\(\d+,\d+%,\d+%\))$/, `${key} is a colour`);
            else if (key === "xmlns") assert.equal(value, "http://www.w3.org/2000/svg");
            else if (key === "href") assert.equal(value, picture, "the one address is the picture's");
            else if (key === "clip-path") assert.equal(value, "circle(50%)");
            // Numbers, a path's letters, a name: nothing that could be an address or a reference.
            else if (key !== "aria-label") assert.match(value, /^[A-Za-z0-9 .-]*$/, `${key}="${value}"`);
        }
    }
    assert.equal(elements.filter((element) => element.name === "image").length, picture === undefined ? 0 : 1);
    return elements;
};

/** One coin's elements: the `svg` itself first. */
const coin = (issuer, name, options) => drawing(tokenCoin(issuer, name, options).svg, options?.picture);

/** A coin's ring (the blank and what is on it), its field's disc, and what is drawn on the field. */
const parts = (elements, field) => {
    const at = elements.findIndex((element, index) => index > 1 && element.name === "circle" && element.has.fill === field && element.has.stroke === elements[1].has.stroke);
    assert.ok(at > 0, "the field's disc, in the outline's colour");
    return { ring: elements.slice(1, at), disc: elements[at], face: elements.slice(at + 1) };
};

// ---- colour: OKLab (Björn Ottosson, 2020) and WCAG 2 contrast, from CSS hsl() ----

const css = (colour, lighter = 0) => `hsl(${colour[0]},${colour[1]}%,${colour[2] + lighter}%)`;
const triple = (text) => /^hsl\((\d+),(\d+)%,(\d+)%\)$/.exec(text).slice(1).map(Number);
const rgb = ([h, s, l]) => {
    const a = (s / 100) * Math.min(l / 100, 1 - l / 100);
    const channel = (n) => {
        const k = (n + h / 30) % 12;
        return l / 100 - a * Math.max(-1, Math.min(k - 3, 9 - k, 1));
    };
    return [channel(0), channel(8), channel(4)];
};
const linear = (c) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const oklab = (colour) => {
    const [r, g, b] = rgb(colour).map(linear);
    const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
    const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
    const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
    return [0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s, 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s, 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s];
};
const apart = (one, other) => Math.hypot(...oklab(one).map((v, i) => v - oklab(other)[i]));
const luminance = (channels) => 0.2126 * linear(channels[0]) + 0.7152 * linear(channels[1]) + 0.0722 * linear(channels[2]);
const contrast = (one, other) => {
    const [dim, bright] = [luminance(one), luminance(other)].sort((a, b) => a - b);
    return (bright + 0.05) / (dim + 0.05);
};
const nearest = (colours) => {
    let least = Infinity;
    for (let i = 0; i < colours.length; i++) for (let j = i + 1; j < colours.length; j++) least = Math.min(least, apart(colours[i], colours[j]));
    return least;
};

// ---- finding tokens with a wanted recipe ----

const without = (object, key) => Object.fromEntries(Object.entries(object).filter(([k]) => k !== key));
/** One issuer for each metal, the ring otherwise as it comes. */
const issuerOfMetal = (() => {
    const found = new Map();
    for (let i = 0; found.size < COIN_METALS.length; i++) {
        assert.ok(i < 5000, "an issuer for every metal");
        const metal = tokenCoin(`mint-${i}`, "x").recipe.ring.metal;
        if (!found.has(metal)) found.set(metal, `mint-${i}`);
    }
    return found;
})();

// ---- the recipe's answers ----

const PINNED = [
    ["mybank", "usd", { metal: 19, band: "narrow", blank: "lobed", edge: "notched" }, { field: 1, ink: 2, kind: "dots", fold: 4, centre: "eye", marks: 2, pose: 0 }],
    // One letter from it: another metal, another outline.
    ["mybanc", "usd", { metal: 3, band: "narrow", blank: "round", edge: "notched" }, { field: 2, ink: 1, kind: "blades", fold: 6, centre: "eye", marks: 1, pose: 0 }],
    // The longest account name there is.
    ["intercontinentalexchange", "savings-2027", { metal: 7, band: "wide", blank: "square", edge: "notched" }, { field: 1, ink: 4, kind: "nested", fold: 6, centre: "none", marks: 4, pose: 0 }],
    // A name of one letter.
    ["alice7", "a", { metal: 3, band: "narrow", blank: "eight", edge: "reeded" }, { field: 3, ink: 2, kind: "rose", fold: 4, centre: "none", marks: 4, pose: 1 }],
    ["psi", "psi", { metal: 3, band: "narrow", blank: "lobed", edge: "wavy" }, { field: 1, ink: 5, kind: "rose", fold: 3, centre: "dot", marks: 2, pose: 0 }],
    ["bridge-a", "btc-main", { metal: 3, band: "narrow", blank: "round", edge: "beaded" }, { field: 0, ink: 5, kind: "nested", fold: 6, centre: "none", marks: 1, pose: 0 }],
    // Texts are hashed as UTF-8, whatever they are.
    ["zürich", "ñ", { metal: 17, band: "narrow", blank: "lobed", edge: "rimmed" }, { field: 2, ink: 4, kind: "nested", fold: 3, centre: "none", marks: 4, pose: 0 }],
    ["", "", { metal: 10, band: "narrow", blank: "round", edge: "dashed" }, { field: 10, ink: 0, kind: "star", fold: 3, centre: "eye", marks: 3, pose: 0 }],
];

test("recipe 1: the ring and the face of these tokens, for ever", () => {
    assert.equal(COIN_RECIPE, 1);
    for (const [issuer, name, ring, face] of PINNED) assert.deepEqual(tokenCoin(issuer, name).recipe, { version: 1, ring, face }, `${issuer}.${name}`);
});

const PICTURE = "/proxy/ipfs/ipfs/bafkreigh2akiscaildcqabsyg3dfr6chu3fgpregiymsck7e7aqa4s52zy";
const DRAWN = [
    ["mybank", "usd", { size: 24 }, "fbabbf109c406e3588fad3b32e6c533de8dfc3f96a8298097671ac04c69ce072"],
    ["mybank", "usd", { size: 64 }, "d59d7d2c0912551fdf74d1e89de767e6e73f22ff71a1df01e8cf93c39871dee2"],
    ["mybank", "usd", { size: 24, side: "back" }, "0e9c556b531dd74a84cae4c3d8a8d4dd44cf8bb34a471dfb7349df605c08bf28"],
    ["mybank", "usd", { size: 64, side: "back" }, "c49a7efc77b3589c1b6b4d6d08a074a36dea536244e7d952af3162d96f6c5b53"],
    ["mybank", "usd", { size: 24, picture: PICTURE }, "12b10dc823e011f6fb10f9428a8f1585d2d8c2534c56897b07ee0718bfa5e112"],
    ["mybank", "usd", { size: 64, picture: PICTURE }, "5916b453a1c2713255f3ae5f7c3f53fce920adfbc5b7a8e4db5736225370853d"],
    ["mybanc", "usd", { size: 24 }, "9ce5b76f2d070563f015417509ea921b3d355403175011beecbb68eb30eb2f6e"],
    ["intercontinentalexchange", "savings-2027", { size: 64 }, "419f06640ffc8c8f4a0d93841c636b4aca3f4f77c5e0a796ae9f629a256aaf79"],
    ["alice7", "a", { size: 24 }, "bd42c81756b401a9108c99dd7a682e7402c56fe42446f6d480437b997be6bb93"],
    ["bridge-a", "btc-main", { size: 64 }, "eada876c284a5f874dda10008ae340b3a3dd1947c66512aea67a5c9c5bd2ec6b"],
];

test("recipe 1: the drawing of these coins, to the byte (SHA-256 of the markup)", () => {
    for (const [issuer, name, options, digest] of DRAWN)
        assert.equal(createHash("sha256").update(tokenCoin(issuer, name, options).svg).digest("hex"), digest, `${issuer}.${name} ${JSON.stringify(options)}`);
});

test("the hash is SHA-256 of the stated bytes, and each choice is the rest of its own four bytes", () => {
    const texts = ["mybank", "usd", "a", "", "zürich", "ñ", "硬币", "a.b", "x\u0000y", "intercontinentalexchange"];
    for (let i = 0; i < 400; i++) texts.push(`t${i * 7919}`);
    for (let i = 0; i + 1 < texts.length; i++) {
        const [issuer, name] = [texts[i], texts[i + 1]];
        const ring = createHash("sha256").update(Buffer.from(issuer, "utf8")).digest();
        const face = createHash("sha256").update(Buffer.concat([Buffer.from(issuer, "utf8"), Buffer.from([0xff]), Buffer.from(name, "utf8")])).digest();
        const pick = (digest, place, list) => list[digest.readUInt32BE(4 * place) % list.length];
        assert.deepEqual(
            tokenCoin(issuer, name).recipe,
            {
                version: 1,
                ring: { metal: ring.readUInt32BE(0) % COIN_METALS.length, band: pick(ring, 1, COIN_BANDS).name, blank: pick(ring, 2, COIN_BLANKS).name, edge: pick(ring, 3, COIN_EDGES).name },
                face: {
                    field: face.readUInt32BE(0) % COIN_FIELDS.length,
                    ink: face.readUInt32BE(4) % COIN_INKS.length,
                    kind: pick(face, 2, COIN_KINDS).name,
                    fold: pick(face, 3, COIN_FOLDS).times,
                    centre: pick(face, 4, COIN_CENTRES).name,
                    marks: pick(face, 5, COIN_MARKS).count,
                    pose: pick(face, 6, COIN_POSES).half,
                },
            },
            JSON.stringify([issuer, name]),
        );
    }
});

test("all of an issuer's tokens have its ring, and faces of their own", () => {
    const ring = tokenCoin("mybank", "usd").recipe.ring;
    const faces = new Set();
    for (let i = 0; i < 2000; i++) {
        const recipe = tokenCoin("mybank", `token-${i}`).recipe;
        assert.deepEqual(recipe.ring, ring, `token-${i}`);
        faces.add(JSON.stringify(recipe.face));
    }
    // 2,000 among 138,240 faces: about 14 pairs alike by chance.
    assert.ok(faces.size > 1950, `${faces.size} faces`);
});

test("another issuer's token of the same name has a face that has nothing to do with the first's", () => {
    const issuers = 20000;
    const same = { field: 0, ink: 0, kind: 0, fold: 0, centre: 0, marks: 0, pose: 0 };
    let before = tokenCoin("issuer-0", "usd").recipe.face;
    for (let i = 1; i <= issuers; i++) {
        const face = tokenCoin(`issuer-${i}`, "usd").recipe.face;
        for (const choice of Object.keys(same)) if (face[choice] === before[choice]) same[choice]++;
        before = face;
    }
    // Two unrelated faces agree in a choice of n values once in n: within five standard deviations of that.
    for (const [choice, list] of Object.entries({ field: COIN_FIELDS, ink: COIN_INKS, kind: COIN_KINDS, fold: COIN_FOLDS, centre: COIN_CENTRES, marks: COIN_MARKS, pose: COIN_POSES })) {
        const share = 1 / list.length;
        const within = 5 * Math.sqrt(issuers * share * (1 - share));
        assert.ok(Math.abs(same[choice] - issuers * share) < within, `${choice}: ${same[choice]} of ${issuers} alike, ${Math.round(issuers * share)} expected`);
    }
});

test("issuer and name are kept apart: no text moved from one to the other gives the same face", () => {
    for (let i = 0; i < 300; i++) {
        const whole = `bank${i}usd`;
        const first = tokenCoin(whole.slice(0, 5), whole.slice(5)).recipe.face;
        const second = tokenCoin(whole.slice(0, 6), whole.slice(6)).recipe.face;
        assert.notDeepEqual(first, second, whole);
        // And a dot is a character like another.
        assert.notDeepEqual(tokenCoin(`a${i}.b`, "c").recipe.face, tokenCoin(`a${i}`, "b.c").recipe.face);
    }
});

// ---- the spread ----

/** Pearson's chi-squared as standard deviations from its mean (Wilson and Hilferty, 1931). */
const deviations = (chi, freedom) => (Math.cbrt(chi / freedom) - (1 - 2 / (9 * freedom))) / Math.sqrt(2 / (9 * freedom));

test("each choice takes each of its values equally often, and no two choices move together", () => {
    const TOKENS = 120000;
    const BOUND = 4; // standard deviations of chi-squared: once in 30,000 by chance
    const choices = [
        ["ring.metal", COIN_METALS.length],
        ["ring.band", COIN_BANDS.length],
        ["ring.blank", COIN_BLANKS.length],
        ["ring.edge", COIN_EDGES.length],
        ["face.field", COIN_FIELDS.length],
        ["face.ink", COIN_INKS.length],
        ["face.kind", COIN_KINDS.length],
        ["face.fold", COIN_FOLDS.length],
        ["face.centre", COIN_CENTRES.length],
        ["face.marks", COIN_MARKS.length],
        ["face.pose", COIN_POSES.length],
    ];
    const where = choices.map(([path]) => path.split("."));
    const places = choices.map(() => new Map());
    const taken = choices.map(() => new Uint8Array(TOKENS));
    for (let i = 0; i < TOKENS; i++) {
        const recipe = tokenCoin(`issuer-${i}`, `name-${i}`).recipe;
        for (let c = 0; c < choices.length; c++) {
            const value = recipe[where[c][0]][where[c][1]];
            if (!places[c].has(value)) places[c].set(value, places[c].size);
            taken[c][i] = places[c].get(value);
        }
    }
    const counts = choices.map(([, values], c) => {
        const count = new Array(values).fill(0);
        for (let i = 0; i < TOKENS; i++) count[taken[c][i]]++;
        return count;
    });
    choices.forEach(([path, values], c) => {
        assert.equal(places[c].size, values, `${path} takes each of its ${values} values`);
        const expected = TOKENS / values;
        const chi = counts[c].reduce((sum, count) => sum + (count - expected) ** 2 / expected, 0);
        assert.ok(deviations(chi, values - 1) < BOUND, `${path}: its values are not equally often (${deviations(chi, values - 1).toFixed(1)} deviations): ${counts[c]}`);
    });
    for (let a = 0; a < choices.length; a++)
        for (let b = a + 1; b < choices.length; b++) {
            const [m, n] = [choices[a][1], choices[b][1]];
            const table = new Array(m * n).fill(0);
            for (let i = 0; i < TOKENS; i++) table[taken[a][i] * n + taken[b][i]]++;
            let chi = 0;
            for (let i = 0; i < m; i++)
                for (let j = 0; j < n; j++) {
                    const expected = (counts[a][i] * counts[b][j]) / TOKENS;
                    chi += (table[i * n + j] - expected) ** 2 / expected;
                }
            const far = deviations(chi, (m - 1) * (n - 1));
            assert.ok(far < BOUND, `${choices[a][0]} and ${choices[b][0]} move together (${far.toFixed(1)} deviations)`);
        }
});

// ---- the colours ----

test("no two metals are nearer than 0.12 in OKLab, no two fields than 0.10, no two inks on one kind of field than 0.15", () => {
    assert.ok(nearest(COIN_METALS) >= 0.12, `metals: ${nearest(COIN_METALS).toFixed(3)}`);
    assert.ok(nearest(COIN_FIELDS.map((field) => field.colour)) >= 0.1, `fields: ${nearest(COIN_FIELDS.map((field) => field.colour)).toFixed(3)}`);
    assert.ok(nearest(COIN_INKS.map((ink) => ink.onLight)) >= 0.15, `inks on a light field: ${nearest(COIN_INKS.map((ink) => ink.onLight)).toFixed(3)}`);
    assert.ok(nearest(COIN_INKS.map((ink) => ink.onDark)) >= 0.15, `inks on a dark field: ${nearest(COIN_INKS.map((ink) => ink.onDark)).toFixed(3)}`);
    // The metals as they are drawn are the list's.
    for (const [metal, issuer] of issuerOfMetal) assert.equal(coin(issuer, "x")[1].has.fill, css(COIN_METALS[metal]), `metal ${metal}`);
});

test("the figure reads on its field: each ink, as it is drawn, is 4.5 to 1 against each field", () => {
    const seen = new Set();
    for (let i = 0; seen.size < COIN_FIELDS.length * COIN_INKS.length; i++) {
        assert.ok(i < 20000, "every field with every ink");
        const name = `token-${i}`;
        const { face } = tokenCoin("mybank", name).recipe;
        if (seen.has(`${face.field} ${face.ink}`)) continue;
        seen.add(`${face.field} ${face.ink}`);
        for (const size of [24, 64]) {
            const field = COIN_FIELDS[face.field];
            const drawn = parts(coin("mybank", name, { size }), css(field.colour));
            // What is on the field is in the field's colour and in one other: this field's kind of this ink.
            const paints = new Set(drawn.face.flatMap((element) => [element.has.fill, element.has.stroke]).filter((paint) => paint && paint !== "none" && paint !== css(field.colour)));
            assert.deepEqual([...paints], [css(field.dark ? COIN_INKS[face.ink].onDark : COIN_INKS[face.ink].onLight)], `field ${face.field}, ink ${face.ink}, at ${size}`);
            const ratio = contrast(rgb(triple([...paints][0])), rgb(field.colour));
            assert.ok(ratio >= 4.5, `field ${face.field}, ink ${face.ink}: ${ratio.toFixed(2)} to 1`);
        }
    }
});

test("on a light and on a dark page: each metal's outline is 3 to 1 against white, its body 3 to 1 against a dark page", () => {
    const WHITE = [1, 1, 1];
    const DARK_PAGE = [0x20 / 255, 0x24 / 255, 0x2c / 255];
    for (const [metal, issuer] of issuerOfMetal)
        for (const options of [{ size: 24 }, { size: 64 }, { size: 24, side: "back" }, { size: 64, picture: "p.png" }]) {
            const blank = coin(issuer, "x", options)[1];
            assert.ok(contrast(rgb(triple(blank.has.stroke)), WHITE) >= 3, `metal ${metal}: its outline on white, ${contrast(rgb(triple(blank.has.stroke)), WHITE).toFixed(2)} to 1`);
            assert.ok(contrast(rgb(triple(blank.has.fill)), DARK_PAGE) >= 3, `metal ${metal}: its body on a dark page, ${contrast(rgb(triple(blank.has.fill)), DARK_PAGE).toFixed(2)} to 1`);
            assert.ok(Number(blank.has["stroke-width"]) >= (options.size < COIN_LARGE_FROM ? 3 : 1.5), "an outline a row can show");
        }
});

// ---- the back, a picture ----

test("the back is the issuer's: the same for all its tokens, struck in the ring's metal, 3 to 1", () => {
    for (const [metal, issuer] of issuerOfMetal)
        for (const size of [24, 64]) {
            const back = tokenCoin(issuer, "usd", { size, side: "back" });
            const elements = drawing(back.svg);
            assert.equal(elements[0].has["aria-label"], issuer);
            assert.equal(back.svg, tokenCoin(issuer, "eur", { size, side: "back" }).svg);
            const field = css(COIN_METALS[metal], 12);
            const drawn = parts(elements, field);
            // The same ring as the face's.
            assert.deepEqual(drawn.ring, parts(coin(issuer, "usd", { size }), css(COIN_FIELDS[tokenCoin(issuer, "usd").recipe.face.field].colour)).ring);
            const paints = new Set(drawn.face.flatMap((element) => [element.has.fill, element.has.stroke]).filter((paint) => paint && paint !== "none" && paint !== field));
            assert.deepEqual([...paints], [`hsl(${COIN_METALS[metal][0]},${COIN_METALS[metal][1]}%,${Math.max(8, COIN_METALS[metal][2] - 40)}%)`], "one colour on the metal: the metal's own, darker");
            const ratio = contrast(rgb(triple([...paints][0])), rgb(triple(field)));
            assert.ok(ratio >= 3, `metal ${metal}: the back's figure, ${ratio.toFixed(2)} to 1`);
        }
});

test("a picture is drawn inside the issuer's ring, in place of the figure and of nothing else", () => {
    for (const [issuer, name] of [["mybank", "usd"], ["mybanc", "usd"], ["intercontinentalexchange", "savings-2027"]])
        for (const size of [24, 64])
            for (const picture of [PICTURE, "data:image/png;base64,iVBORw0KGgo="]) {
                const recipe = tokenCoin(issuer, name).recipe;
                const plain = parts(coin(issuer, name, { size }), css(COIN_FIELDS[recipe.face.field].colour));
                const drawn = parts(coin(issuer, name, { size, picture }), css(COIN_METALS[recipe.ring.metal], 12));
                // The ring is the issuer's, as without the picture.
                assert.deepEqual(drawn.ring, plain.ring);
                // On the field: the picture and nothing else, cut to a circle within the disc.
                assert.equal(drawn.face.length, 1);
                const image = drawn.face[0];
                assert.equal(image.has["clip-path"], "circle(50%)");
                assert.equal(image.has.preserveAspectRatio, "xMidYMid slice");
                assert.equal(image.has.width, image.has.height);
                assert.equal(Number(image.has.x), Number(image.has.y));
                assert.ok(Math.abs(Number(image.has.x) + Number(image.has.width) / 2 - 50) < 0.011, "about the coin's centre");
                assert.ok(Number(image.has.width) / 2 <= Number(drawn.disc.has.r), "inside the field");
                assert.ok(Number(image.has.width) / 2 >= Number(drawn.disc.has.r) - 1.5, "and all of it");
            }
    // No picture given: none drawn.
    assert.equal(tokenCoin("mybank", "usd", { picture: "" }).svg, tokenCoin("mybank", "usd").svg);
});

test("the function fetches nothing: a picture is only named in the markup", () => {
    const asked = [];
    const was = globalThis.fetch;
    globalThis.fetch = (...request) => {
        asked.push(request);
        return Promise.reject(new Error("no network in a test"));
    };
    try {
        tokenCoin("mybank", "usd", { picture: "https://files.example/picture.png" });
    } finally {
        globalThis.fetch = was;
    }
    assert.deepEqual(asked, []);
});

// ---- the markup ----

test("the markup is well formed and only a drawing: no script, no id, no outside address", () => {
    for (const [issuer, name] of PINNED)
        for (const options of [undefined, { size: 16 }, { size: 64 }, { size: 64, side: "back" }, { size: 24, picture: PICTURE }]) {
            const elements = coin(issuer, name, options);
            assert.ok(elements.slice(1).every((element) => element.depth === 1 && element.name !== "svg"), "one svg, its shapes inside it");
            assert.deepEqual(without(elements[0].has, "aria-label"), { xmlns: "http://www.w3.org/2000/svg", width: String(options?.size ?? 24), height: String(options?.size ?? 24), viewBox: "0 0 100 100", role: "img" });
            assert.equal(elements[0].has["aria-label"], options?.side === "back" ? issuer : `${issuer}.${name}`);
        }
});

test("two coins in one document, the same coin twice: nothing of one can be taken for the other's", () => {
    const one = tokenCoin("mybank", "usd", { size: 64, picture: PICTURE }).svg;
    const other = tokenCoin("mybanc", "usd", { size: 24 }).svg;
    for (const element of read(one + other + one))
        for (const [key, value] of Object.entries(element.has)) {
            assert.notEqual(key, "id");
            assert.ok(!/url\(|#/.test(value) || key === "aria-label", `${key}="${value}" points at nothing`);
        }
});

test("texts that are not names cannot leave their attribute", () => {
    const issuer = `"><script>alert(1)</script><svg onload="x`;
    const name = `'&<>" onload='y`;
    const picture = `x" onerror="alert(1)"><script>&amp;</script>`;
    for (const options of [{ size: 24 }, { size: 64 }, { size: 64, side: "back" }, { size: 24, picture }])
        assert.equal(coin(issuer, name, options)[0].has["aria-label"], options.side === "back" ? issuer : `${issuer}.${name}`);
});

// ---- the sizes ----

/** The markup without the size it is drawn at. */
const shape = (svg) => svg.replace(/ width="[^"]*" height="[^"]*" viewBox/, " viewBox");

test("under COIN_LARGE_FROM a row's drawing, from it the full one; 24 where no size is given", () => {
    assert.equal(COIN_LARGE_FROM, 40);
    for (const [issuer, name] of PINNED) {
        const row = tokenCoin(issuer, name, { size: 24 }).svg;
        const large = tokenCoin(issuer, name, { size: 64 }).svg;
        assert.notEqual(shape(row), shape(large));
        for (const size of [8, 16, 32, 39.5]) assert.equal(shape(tokenCoin(issuer, name, { size }).svg), shape(row), `${size}`);
        for (const size of [40, 48, 512]) assert.equal(shape(tokenCoin(issuer, name, { size }).svg), shape(large), `${size}`);
        assert.ok(tokenCoin(issuer, name, { size: 39.5 }).svg.includes(' width="39.5" height="39.5" '));
        for (const size of [undefined, 0, -8, NaN, Infinity, "64", null]) assert.equal(tokenCoin(issuer, name, { size }).svg, row, `${size}`);
        assert.equal(tokenCoin(issuer, name).svg, row);
    }
});

test("what a row does not show is not drawn there: the marks, and the second of each pair of patterns", () => {
    // Two tokens of one issuer whose faces differ in the marks alone.
    const byFace = new Map();
    let pair;
    for (let i = 0; !pair; i++) {
        assert.ok(i < 5000, "two tokens whose faces differ in the marks alone");
        const face = tokenCoin("mybank", `token-${i}`).recipe.face;
        const rest = JSON.stringify(without(face, "marks"));
        if (byFace.has(rest) && byFace.get(rest).marks !== face.marks) pair = [byFace.get(rest).name, `token-${i}`];
        byFace.set(rest, { name: `token-${i}`, marks: face.marks });
    }
    const unnamed = (svg) => svg.replace(/ aria-label="[^"]*"/, "");
    assert.equal(unnamed(tokenCoin("mybank", pair[0], { size: 24 }).svg), unnamed(tokenCoin("mybank", pair[1], { size: 24 }).svg));
    assert.notEqual(unnamed(tokenCoin("mybank", pair[0], { size: 64 }).svg), unnamed(tokenCoin("mybank", pair[1], { size: 64 }).svg));

    // Eight issuers whose rings differ in the pattern alone.
    const rings = new Map();
    let eight;
    for (let i = 0; !eight; i++) {
        assert.ok(i < 100000, "issuers whose rings differ in the pattern alone, one for each pattern");
        const ring = tokenCoin(`mint-${i}`, "x").recipe.ring;
        const rest = JSON.stringify(without(ring, "edge"));
        if (!rings.has(rest)) rings.set(rest, new Map());
        rings.get(rest).set(ring.edge, `mint-${i}`);
        if (rings.get(rest).size === COIN_EDGES.length) eight = rings.get(rest);
    }
    const ringAt = (issuer, size) => JSON.stringify(parts(coin(issuer, "x", { size }), css(COIN_FIELDS[tokenCoin(issuer, "x").recipe.face.field].colour)).ring);
    for (const one of COIN_EDGES)
        for (const other of COIN_EDGES) {
            if (one === other) continue;
            assert.notEqual(ringAt(eight.get(one.name), 64), ringAt(eight.get(other.name), 64), `large: ${one.name}, ${other.name}`);
            assert.equal(ringAt(eight.get(one.name), 24) === ringAt(eight.get(other.name), 24), one.row === other.row, `a row: ${one.name}, ${other.name}`);
        }
});

// ---- the count ----

test("half is where two alike are as likely as not, bits are the looks' logarithm, and the count is the head's table", () => {
    const looks = coinLooks();
    // The chance that some two among `among` are alike, each of `of` looks as likely as another.
    const twoAlike = (among, of) => {
        let apartStill = 1;
        for (let i = 1; i < among; i++) apartStill *= 1 - i / of;
        return 1 - apartStill;
    };
    for (const part of [looks.ring, looks.face, looks.both])
        for (const count of [part.row, part.large]) {
            assert.ok(twoAlike(count.half, count.looks) >= 0.5, `${count.looks}: among ${count.half}`);
            assert.ok(twoAlike(count.half - 1, count.looks) < 0.5, `${count.looks}: among ${count.half - 1}`);
            assert.ok(Math.abs(count.bits - Math.log2(count.looks)) <= 0.05, `${count.looks}: ${count.bits} bits`);
        }
    assert.equal(looks.both.large.looks, looks.ring.large.looks * looks.face.large.looks);
    assert.equal(looks.both.row.looks, looks.ring.row.looks * looks.face.row.looks);
    assert.deepEqual(looks, {
        ring: { row: { looks: 640, bits: 9.3, half: 31 }, large: { looks: 1280, bits: 10.3, half: 43 } },
        face: { row: { looks: 10368, bits: 13.3, half: 121 }, large: { looks: 138240, bits: 17.1, half: 439 } },
        both: { row: { looks: 6635520, bits: 22.7, half: 3034 }, large: { looks: 176947200, bits: 27.4, half: 15663 } },
    });
});
