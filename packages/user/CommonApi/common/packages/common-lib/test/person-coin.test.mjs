// A person's image (src/person-coin.ts): the rim is the coin's ring for the account, to the choice and to the
// shape; the robot is from the account alone, by SHA-256 of the stated bytes, each choice from its own bits; the
// answers and the drawings these recipes give for ever; a picture inside the rim and never in its place; no rim
// only where the option says so; markup that is safe to place any number of times; the two sizes; the colours; the
// count; and the robots' parts (src/robot-parts.ts, src/robots.ts): every part the recipe names, inside the field.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { test } from "node:test";

const { COIN_BANDS, COIN_BLANKS, COIN_EDGES, COIN_LARGE_FROM, COIN_METALS, COIN_RECIPE, coinLooks, tokenCoin } = await import("../src/coin.ts");
const { ROBOT_ACCESSORIES, ROBOT_BODIES, ROBOT_EYES, ROBOT_FACES, ROBOT_FIELDS, ROBOT_MOUTHS, ROBOT_OUTLINE, ROBOT_PAINTS, ROBOT_RECIPE, ROBOT_TONES, ROBOT_TURNS, emptyCoin, personCoin, personLooks } = await import("../src/person-coin.ts");
const { ROBOT_PARTS } = await import("../src/robot-parts.ts");
const { robotParts } = await import("../src/robots.ts");

// ---- reading the markup ----

const SHAPE = ["cx", "cy", "r", "x", "y", "width", "height", "rx", "d", "fill", "fill-opacity", "fill-rule", "stroke", "stroke-width", "stroke-opacity", "stroke-linejoin", "stroke-dasharray"];
const ALLOWED = {
    svg: ["xmlns", "width", "height", "viewBox", "role", "aria-label"],
    g: ["transform"],
    circle: SHAPE,
    rect: SHAPE,
    path: SHAPE,
    image: ["href", "x", "y", "width", "height", "preserveAspectRatio", "clip-path"],
};

/** The markup's elements, in order, or a throw: a strict reader (as the coin's test has). */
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
            elements.push({ name, has, depth: open.length, inside: open[open.length - 1] });
            if (!empty) open.push(name);
        }
        rest = rest.slice(whole.length);
    }
    assert.deepEqual(open, [], "every element is closed");
    return elements;
};

/** `read`, and nothing in it but a drawing: no script, no handler, no `id`, no style, no address but a picture's. */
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
            else if (key === "transform") assert.match(value, /^translate\(50 50\) scale\(-?0\.\d+ 0\.\d+\)$/);
            // Numbers, a path's letters, a name: nothing that could be an address or a reference.
            else if (key !== "aria-label") assert.match(value, /^[A-Za-z0-9 .-]*$/, `${key}="${value}"`);
        }
    }
    assert.equal(elements.filter((element) => element.name === "image").length, picture === undefined ? 0 : 1);
    assert.ok(elements.filter((element) => element.name === "g").length <= 1, "one robot at the most");
    return elements;
};

const PICTURE = "/proxy/ipfs/ipfs/bafkreigh2akiscaildcqabsyg3dfr6chu3fgpregiymsck7e7aqa4s52zy";
/** One person's elements: the `svg` itself first. */
const person = (account, options = {}) => drawing(personCoin(account, options).svg, options.picture);
const css = (colour, lighter = 0) => `hsl(${colour[0]},${colour[1]}%,${lighter ? Math.max(8, Math.min(94, colour[2] + lighter)) : colour[2]}%)`;

/**
 * A rimmed image's parts: the rim (the blank and what is on it), the round field's disc, and what is in the field.
 * The disc is the first circle after the blank that is drawn in the blank's outline colour with a fill.
 */
const parts = (elements) => {
    const at = elements.findIndex((element, index) => index > 1 && element.depth === 1 && element.name === "circle" && element.has.fill !== "none" && element.has.stroke === elements[1].has.stroke && element.has["stroke-width"] !== elements[1].has["stroke-width"]);
    assert.ok(at > 0, "the field's disc, in the outline's colour");
    return { rim: elements.slice(1, at), disc: elements[at], field: elements.slice(at + 1) };
};
/** The same of a token's coin (the coin's test's own reading). */
const coinParts = (elements, field) => {
    const at = elements.findIndex((element, index) => index > 1 && element.name === "circle" && element.has.fill === field && element.has.stroke === elements[1].has.stroke);
    assert.ok(at > 0, "the coin's field");
    return { ring: elements.slice(1, at), disc: elements[at], face: elements.slice(at + 1) };
};
const plain = (elements) => elements.map(({ name, has }) => ({ name, has }));

// ---- colour: OKLab (Björn Ottosson, 2020) and WCAG 2 contrast, from CSS hsl() ----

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
const luminance = (colour) => {
    const [r, g, b] = rgb(colour).map(linear);
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const contrast = (one, other) => {
    const [dim, bright] = [luminance(one), luminance(other)].sort((a, b) => a - b);
    return (bright + 0.05) / (dim + 0.05);
};
const nearest = (colours) => {
    let least = Infinity;
    for (let i = 0; i < colours.length; i++) for (let j = i + 1; j < colours.length; j++) least = Math.min(least, apart(colours[i], colours[j]));
    return least;
};

// ---- the recipes' answers ----

const PINNED = [
    ["alice7", { metal: 3, band: "narrow", blank: "eight", edge: "reeded" }, { field: 2, paint: 1, body: "body-1", face: "face-box", eyes: "eyes-round", mouth: "mouth-smile", accessory: "accessory-none", turn: 0 }],
    ["alice8", { metal: 19, band: "narrow", blank: "square", edge: "reeded" }, { field: 1, paint: 10, body: "body-6", face: "face-9", eyes: "eyes-4", mouth: "mouth-6", accessory: "accessory-twin", turn: 0 }],
    ["mybank", { metal: 19, band: "narrow", blank: "lobed", edge: "notched" }, { field: 5, paint: 6, body: "body-10", face: "face-5", eyes: "eyes-4", mouth: "mouth-4", accessory: "accessory-2", turn: 0 }],
    ["intercontinentalexchange", { metal: 7, band: "wide", blank: "square", edge: "notched" }, { field: 3, paint: 13, body: "body-8", face: "face-9", eyes: "eyes-10", mouth: "mouth-7", accessory: "accessory-9", turn: 0 }],
    ["psi", { metal: 3, band: "narrow", blank: "lobed", edge: "wavy" }, { field: 3, paint: 4, body: "body-8", face: "face-3", eyes: "eyes-7", mouth: "mouth-8", accessory: "accessory-10", turn: 1 }],
    ["zürich", { metal: 17, band: "narrow", blank: "lobed", edge: "rimmed" }, { field: 5, paint: 5, body: "body-3", face: "face-1", eyes: "eyes-1", mouth: "mouth-9", accessory: "accessory-4", turn: 0 }],
    ["#1k4p9z2q7w3xa", { metal: 16, band: "wide", blank: "lobed", edge: "rimmed" }, { field: 0, paint: 0, body: "body-10", face: "face-10", eyes: "eyes-9", mouth: "mouth-4", accessory: "accessory-1", turn: 0 }],
    ["", { metal: 10, band: "narrow", blank: "round", edge: "dashed" }, { field: 1, paint: 7, body: "body-8", face: "face-6", eyes: "eyes-2", mouth: "mouth-smile", accessory: "accessory-1", turn: 1 }],
];

test("coin recipe 1 and robot recipe 1: the rim and the robot of these accounts, for ever", () => {
    assert.equal(COIN_RECIPE, 1);
    assert.equal(ROBOT_RECIPE, 1);
    for (const [account, rim, robot] of PINNED) assert.deepEqual(personCoin(account).recipe, { coin: 1, robots: 1, rim, robot }, account);
});

const DRAWN = [
    ["alice7", { size: 24 }, "21efafc941502887a0fd088a2535a7991794c2cf56be21aa8419c7643678ab3f"],
    ["alice7", { size: 64 }, "51a736c65f8b6853542088ffb07bef41cfb4de7bc723846598f75e55b4f52924"],
    ["alice7", { size: 24, robots: true }, "3bcbc98778dc59f6db2c7ecd73033126690f2b8b105f229f358e116abd966ecb"],
    ["alice7", { size: 64, robots: true }, "75a33a1a029cbe0277391990f495a4b7b803a95aba52bddd82963585a6b91ff1"],
    ["alice7", { size: 24, picture: PICTURE }, "1a4fcf31a8d25f5935e94e47e047e6f1050c000cf31a7f057d1addd91707ddd5"],
    ["alice7", { size: 64, picture: PICTURE }, "1659635d2d0d0bc0d51a5d80fa8609956f21bd2abbb1d761bfdca23cd69aaf53"],
    ["alice7", { size: 64, picture: PICTURE, rim: false }, "9992ef6524623aefd25cbf1354235ade63c4b40b1a8588aeec046a33dcd43533"],
    ["alice7", { size: 24, rim: false, robots: true }, "10099d7cdb52b3dfd7070823a23de7cef9087ec11d731889ad735f9cb4368a96"],
    ["alice7", { size: 64, rim: false, robots: true }, "9b48bc9099daa77ca0dcc609d5e8a554a32c1ce209688207813fe8da33ebf6bb"],
    ["alice8", { size: 64, robots: true }, "be5b9d05b504687b3a333fcb04b36f3dedb368e66c41c27860073ad48650bc7d"],
    ["mybank", { size: 24, robots: true }, "c4f288205995bf38a61b1804dc32727991284a0e59cf3e1fa0b31cc2f4f4095e"],
    ["intercontinentalexchange", { size: 64, robots: true }, "55aaf67fce9d45381dc65de2d21bec480c4f5de9c651fb39b1ea62544e2fb323"],
    ["psi", { size: 64, robots: true }, "f4eb8f94a368ac05442e10c3d59e8b3a32e9b97e94e34bdb8b1511520683c5c3"],
    ["zürich", { size: 24, robots: true }, "cb1151eb53103bb15b37270aa0edbc66f3d1a7adfc5e8a862fea8d5c895fd9a5"],
];

test("the drawing of these people, to the byte (SHA-256 of the markup)", () => {
    for (const [account, options, digest] of DRAWN) {
        const given = { ...options, ...(options.robots ? { robots: ROBOT_PARTS } : {}) };
        assert.equal(createHash("sha256").update(personCoin(account, given).svg).digest("hex"), digest, `${account} ${JSON.stringify(options)}`);
    }
});

// ---- the rim is the coin's ring ----

/** Accounts whose rings between them have every metal, band, blank and edge. */
const ACCOUNTS = (() => {
    const wanted = new Set([...COIN_METALS.map((_, i) => `metal ${i}`), ...COIN_BANDS.map((b) => `band ${b.name}`), ...COIN_BLANKS.map((b) => `blank ${b.name}`), ...COIN_EDGES.map((e) => `edge ${e.name}`)]);
    const found = [];
    for (let i = 0; wanted.size; i++) {
        assert.ok(i < 5000, "an account for every value of the ring");
        const ring = tokenCoin(`person-${i}`, "x").recipe.ring;
        const has = [`metal ${ring.metal}`, `band ${ring.band}`, `blank ${ring.blank}`, `edge ${ring.edge}`].filter((value) => wanted.has(value));
        if (!has.length) continue;
        has.forEach((value) => wanted.delete(value));
        found.push(`person-${i}`);
    }
    return [...found, "alice7", "mybank", "intercontinentalexchange", "zürich", "", "#1k4p9z2q7w3xa"];
})();

test("the rim is the coin's ring for the account: the same choices as every token the account issues", () => {
    for (const account of ACCOUNTS) for (const name of ["usd", "", "savings-2027"]) assert.deepEqual(personCoin(account).recipe.rim, tokenCoin(account, name).recipe.ring, account);
    // And over many accounts, not only the chosen ones.
    for (let i = 0; i < 3000; i++) assert.deepEqual(personCoin(`account-${i}`).recipe.rim, tokenCoin(`account-${i}`, "x").recipe.ring);
});

test("the rim is drawn as the coin's ring is, shape for shape, at a row's size and large, whatever is inside", () => {
    for (const account of ACCOUNTS)
        for (const size of [24, 64]) {
            // The coin with a picture: its ring, its field's disc on the metal, the picture.
            const metal = COIN_METALS[tokenCoin(account, "x").recipe.ring.metal];
            const coin = coinParts(drawing(tokenCoin(account, "x", { size, picture: PICTURE }).svg, PICTURE), css(metal, 12));
            for (const options of [{ size }, { size, robots: ROBOT_PARTS }, { size, picture: PICTURE }, { size, picture: PICTURE, robots: ROBOT_PARTS }]) {
                const drawn = parts(person(account, options));
                assert.deepEqual(plain(drawn.rim), plain(coin.ring), `${account} at ${size}, ${Object.keys(options)}`);
                // The round field is where the coin's is.
                assert.equal(drawn.disc.has.r, coin.disc.has.r);
                assert.equal(drawn.disc.has.stroke, coin.disc.has.stroke);
                assert.equal(drawn.disc.has["stroke-width"], coin.disc.has["stroke-width"]);
            }
            // With a picture the whole image is the coin's with that picture, but for whom it names.
            assert.deepEqual(plain(person(account, { size, picture: PICTURE }).slice(1)), plain(drawing(tokenCoin(account, "x", { size, picture: PICTURE }).svg, PICTURE).slice(1)));
        }
});

// ---- the robot's hash and bits ----

const digestOf = (account) => createHash("sha256").update(Buffer.concat([Buffer.from(account, "utf8"), Buffer.from([0xff, 0xff])])).digest();
const LISTS = [
    ["field", ROBOT_FIELDS, (value, i) => i],
    ["paint", ROBOT_PAINTS, (value, i) => i],
    ["body", ROBOT_BODIES, (value) => value.name],
    ["face", ROBOT_FACES, (value) => value.name],
    ["eyes", ROBOT_EYES, (value) => value.name],
    ["mouth", ROBOT_MOUTHS, (value) => value.name],
    ["accessory", ROBOT_ACCESSORIES, (value) => value.name],
    ["turn", ROBOT_TURNS, (value) => value.mirrored],
];

test("the robot's hash is SHA-256 of the account's bytes and 0xFF 0xFF, and each choice is the rest of its own four bytes", () => {
    const texts = ["alice7", "a", "", "zürich", "ñ", "硬币", "a.b", "x\u0000y", "intercontinentalexchange", "#1k4p9z2q7w3xa"];
    for (let i = 0; i < 400; i++) texts.push(`t${i * 7919}`);
    for (const account of texts) {
        const digest = digestOf(account);
        const expected = Object.fromEntries(LISTS.map(([choice, list, said], place) => [choice, said(list[digest.readUInt32BE(4 * place) % list.length], digest.readUInt32BE(4 * place) % list.length)]));
        assert.deepEqual(personCoin(account).recipe.robot, expected, JSON.stringify(account));
    }
});

/** Pearson's chi-squared as standard deviations from its mean (Wilson and Hilferty, 1931). */
const deviations = (chi, freedom) => (Math.cbrt(chi / freedom) - (1 - 2 / (9 * freedom))) / Math.sqrt(2 / (9 * freedom));

test("accounts that differ have rims and robots that have nothing to do with each other: each choice takes each value equally often, no two move together", () => {
    const ACCOUNTS_MANY = 120000;
    const BOUND = 4; // standard deviations of chi-squared: once in 30,000 by chance
    const choices = [
        ["rim.metal", COIN_METALS.length],
        ["rim.band", COIN_BANDS.length],
        ["rim.blank", COIN_BLANKS.length],
        ["rim.edge", COIN_EDGES.length],
        ...LISTS.map(([choice, list]) => [`robot.${choice}`, list.length]),
    ];
    const where = choices.map(([path]) => path.split("."));
    const places = choices.map(() => new Map());
    const taken = choices.map(() => new Uint8Array(ACCOUNTS_MANY));
    for (let i = 0; i < ACCOUNTS_MANY; i++) {
        const recipe = personCoin(`account-${i}`).recipe;
        for (let c = 0; c < choices.length; c++) {
            const value = recipe[where[c][0]][where[c][1]];
            if (!places[c].has(value)) places[c].set(value, places[c].size);
            taken[c][i] = places[c].get(value);
        }
    }
    const counts = choices.map(([, values], c) => {
        const count = new Array(values).fill(0);
        for (let i = 0; i < ACCOUNTS_MANY; i++) count[taken[c][i]]++;
        return count;
    });
    choices.forEach(([path, values], c) => {
        assert.equal(places[c].size, values, `${path} takes each of its ${values} values`);
        const expected = ACCOUNTS_MANY / values;
        const chi = counts[c].reduce((sum, count) => sum + (count - expected) ** 2 / expected, 0);
        assert.ok(deviations(chi, values - 1) < BOUND, `${path}: its values are not equally often (${deviations(chi, values - 1).toFixed(1)} deviations): ${counts[c]}`);
    });
    for (let a = 0; a < choices.length; a++)
        for (let b = a + 1; b < choices.length; b++) {
            const [m, n] = [choices[a][1], choices[b][1]];
            const table = new Array(m * n).fill(0);
            for (let i = 0; i < ACCOUNTS_MANY; i++) table[taken[a][i] * n + taken[b][i]]++;
            let chi = 0;
            for (let i = 0; i < m; i++)
                for (let j = 0; j < n; j++) {
                    const expected = (counts[a][i] * counts[b][j]) / ACCOUNTS_MANY;
                    chi += (table[i * n + j] - expected) ** 2 / expected;
                }
            const far = deviations(chi, (m - 1) * (n - 1));
            assert.ok(far < BOUND, `${choices[a][0]} and ${choices[b][0]} move together (${far.toFixed(1)} deviations)`);
        }
});

test("a robot is hashed as no ring and no token's face is: the account's robot does not follow a token's face", () => {
    // If the robot read the ring's digest, or a face's, its first choices would be theirs whenever the lists'
    // lengths divide alike. Over many accounts the robot's field agrees with the ring's metal, and with the face
    // of the empty name, no oftener than chance.
    const many = 20000;
    let withRing = 0;
    let withFace = 0;
    for (let i = 0; i < many; i++) {
        const account = `account-${i}`;
        const coin = tokenCoin(account, "").recipe;
        const robot = personCoin(account).recipe.robot;
        if (robot.field === coin.ring.metal % ROBOT_FIELDS.length) withRing++;
        if (robot.field === coin.face.field % ROBOT_FIELDS.length) withFace++;
    }
    const share = 1 / ROBOT_FIELDS.length;
    const within = 5 * Math.sqrt(many * share * (1 - share));
    assert.ok(Math.abs(withRing - many * share) < within, `with the ring: ${withRing}`);
    assert.ok(Math.abs(withFace - many * share) < within, `with a face: ${withFace}`);
});

// ---- the same account, the same drawing ----

test("the same account gives the same drawing: at every call, whatever was drawn between, with no clock and no chance", () => {
    const options = [{}, { size: 24, robots: ROBOT_PARTS }, { size: 64, robots: ROBOT_PARTS }, { size: 64, picture: PICTURE }, { size: 64, rim: false, robots: ROBOT_PARTS }, { size: 64, rim: false, picture: PICTURE }];
    const first = ACCOUNTS.map((account) => options.map((given) => personCoin(account, given).svg));
    const [now, random, date] = [Date.now, Math.random, globalThis.Date];
    Date.now = () => assert.fail("the clock was read");
    Math.random = () => assert.fail("chance was asked");
    try {
        // In another order, and each twice.
        for (let pass = 0; pass < 2; pass++)
            for (let a = ACCOUNTS.length - 1; a >= 0; a--) for (let o = options.length - 1; o >= 0; o--) assert.equal(personCoin(ACCOUNTS[a], options[o]).svg, first[a][o], `${ACCOUNTS[a]} ${JSON.stringify(Object.keys(options[o]))}`);
    } finally {
        [Date.now, Math.random, globalThis.Date] = [now, random, date];
    }
    // Two accounts: two drawings.
    assert.notEqual(personCoin("alice7", { size: 64, robots: ROBOT_PARTS }).svg.replace(/aria-label="[^"]*"/, ""), personCoin("alice8", { size: 64, robots: ROBOT_PARTS }).svg.replace(/aria-label="[^"]*"/, ""));
});

test("the function fetches nothing: a picture is only named in the markup", () => {
    const asked = [];
    const was = globalThis.fetch;
    globalThis.fetch = (...request) => {
        asked.push(request);
        return Promise.reject(new Error("no network in a test"));
    };
    try {
        personCoin("alice7", { picture: "https://files.example/picture.png" });
        personCoin("alice7", { robots: ROBOT_PARTS, size: 64 });
    } finally {
        globalThis.fetch = was;
    }
    assert.deepEqual(asked, []);
});

// ---- a picture, the rim, and no rim ----

test("a picture is drawn inside the rim, in place of the robot and of nothing else", () => {
    for (const account of ACCOUNTS.slice(0, 12))
        for (const size of [24, 64])
            for (const picture of [PICTURE, "data:image/png;base64,iVBORw0KGgo="]) {
                const robot = parts(person(account, { size, robots: ROBOT_PARTS }));
                // (Given the robots' parts as well: the picture is what is drawn.)
                for (const options of [{ size, picture }, { size, picture, robots: ROBOT_PARTS }, { size, picture, rim: true }]) {
                    const drawn = parts(person(account, options));
                    assert.deepEqual(plain(drawn.rim), plain(robot.rim), "the rim is there, and is the account's");
                    assert.ok(drawn.rim.length >= 1);
                    assert.equal(drawn.field.length, 1, "in the field: the picture and nothing else");
                    const image = drawn.field[0];
                    assert.equal(image.name, "image");
                    assert.equal(image.has["clip-path"], "circle(50%)");
                    assert.equal(image.has.preserveAspectRatio, "xMidYMid slice");
                    assert.equal(image.has.width, image.has.height);
                    assert.ok(Math.abs(Number(image.has.x) + Number(image.has.width) / 2 - 50) < 0.011 && Number(image.has.x) === Number(image.has.y), "about the image's centre");
                    assert.ok(Number(image.has.width) / 2 <= Number(drawn.disc.has.r), "inside the field");
                    assert.ok(Number(image.has.width) / 2 >= Number(drawn.disc.has.r) - 1.5, "and all of it");
                }
            }
    // No picture given: none drawn.
    assert.equal(personCoin("alice7", { picture: "" }).svg, personCoin("alice7").svg);
});

test("no rim only where the option says so: then the picture alone, round; or the robot alone on its field", () => {
    for (const account of ACCOUNTS.slice(0, 12))
        for (const size of [24, 64]) {
            const rimmed = person(account, { size, picture: PICTURE });
            const metal = COIN_METALS[personCoin(account).recipe.rim.metal];
            // The rim is drawn unless `rim` is false, and only false takes it away.
            for (const rim of [undefined, true, null, 0, "", "no"]) assert.deepEqual(plain(person(account, { size, picture: PICTURE, rim })), plain(rimmed), `rim: ${rim}`);
            assert.equal(rimmed[1].has.fill, css(metal), "the blank, in the account's metal");

            const alone = person(account, { size, picture: PICTURE, rim: false });
            assert.equal(alone.length, 2, "the picture and nothing else");
            assert.equal(alone[1].name, "image");
            assert.equal(alone[1].has["clip-path"], "circle(50%)");
            assert.deepEqual([alone[1].has.x, alone[1].has.y, alone[1].has.width, alone[1].has.height], ["0.25", "0.25", "99.5", "99.5"], "the whole image, round");

            // No picture and no rim: the robot on its field, the field's own edge round it, and none of the metal.
            const robot = person(account, { size, rim: false, robots: ROBOT_PARTS });
            const field = ROBOT_FIELDS[personCoin(account).recipe.robot.field];
            assert.deepEqual([robot[1].name, robot[1].has.fill, robot[1].has.r], ["circle", css(field), "49.75"]);
            assert.equal(robot[2].name, "g");
            const edge = robot[robot.length - 1];
            assert.deepEqual([edge.name, edge.has.fill, edge.has.stroke], ["circle", "none", css(field, -34)]);
            assert.ok(Number(edge.has.r) + Number(edge.has["stroke-width"]) / 2 <= 49.76, "inside the image");
            const paints = new Set(robot.flatMap((element) => [element.has.fill, element.has.stroke]));
            for (const tone of [0, 22, 12, -12, -26, -30, -40]) assert.ok(!paints.has(css(metal, tone)) || ROBOT_PAINTS.concat(ROBOT_FIELDS).some((colour) => Object.values(ROBOT_TONES).concat([-34]).some((t) => css(colour, t) === css(metal, tone))), `none of the rim's metal (${tone})`);
        }
});

test("without the robots' parts the rim is drawn at once and the field is empty, in the robot's own colour behind", () => {
    for (const account of ACCOUNTS.slice(0, 12))
        for (const size of [24, 64]) {
            const drawn = parts(person(account, { size }));
            const full = parts(person(account, { size, robots: ROBOT_PARTS }));
            assert.deepEqual(plain(drawn.rim), plain(full.rim));
            assert.equal(drawn.disc.has.fill, css(ROBOT_FIELDS[personCoin(account).recipe.robot.field]));
            assert.deepEqual(drawn.field.map((element) => element.name), ["circle"], "the field's edge, and no robot");
            assert.equal(full.field[0].name, "g");
        }
});

// ---- the robot as it is drawn ----

/** The robot's group and what is in it. */
const robotOf = (elements) => {
    const at = elements.findIndex((element) => element.name === "g");
    assert.ok(at > 0, "a robot");
    return { group: elements[at], shapes: elements.filter((element) => element.inside === "g"), after: elements.slice(at + 1).filter((element) => element.inside !== "g") };
};
const partOf = (kind, name) => ROBOT_PARTS[kind].find((part) => part.name === name);
const KINDS = ["body", "face", "accessory", "eyes", "mouth"];

test("the robot is the recipe's parts and no others, in the order they lie on each other, in the recipe's colours", () => {
    for (const account of [...ACCOUNTS, ...Array.from({ length: 300 }, (_, i) => `robot-${i}`)]) {
        const { recipe } = personCoin(account);
        const { group, shapes, after } = robotOf(person(account, { size: 64, robots: ROBOT_PARTS }));
        const paint = ROBOT_PAINTS[recipe.robot.paint];
        const colour = (role) => (typeof role === "number" ? css(ROBOT_PARTS.fixed[role]) : role === "o" ? css(ROBOT_OUTLINE) : css(paint, ROBOT_TONES[role]));
        const expected = [];
        for (const kind of KINDS) {
            const part = partOf(kind, recipe.robot[kind]);
            for (const [role, path] of part.layers) expected.push({ name: "path", has: { d: path, fill: colour(role), "fill-rule": "evenodd" } });
            for (let at = 0; at < part.dots.length; at += 3) expected.push({ name: "circle", has: { cx: String(part.dots[at]), cy: String(part.dots[at + 1]), r: String(part.dots[at + 2]), fill: css(ROBOT_OUTLINE) } });
        }
        assert.deepEqual(plain(shapes), expected, account);
        // Scaled to the round field, about the image's centre; mirrored where the recipe says so.
        const [, x, y] = /scale\((-?[\d.]+) ([\d.]+)\)/.exec(group.has.transform).map(Number);
        const inner = Number(parts(person(account, { size: 64 })).disc.has.r);
        assert.ok(Math.abs(y * ROBOT_PARTS.radius - inner) < 0.01, `${account}: the parts' field is the image's (${y * ROBOT_PARTS.radius} against ${inner})`);
        assert.equal(x, recipe.robot.turn ? -y : y);
        // The field's edge is drawn again over the robot.
        assert.deepEqual(after.map((element) => [element.name, element.has.fill]), [["circle", "none"]]);
    }
});

test("the robot's colours as drawn: the body colour's tones are lighter and darker steps of the one colour", () => {
    assert.deepEqual(ROBOT_TONES, { l: 25, m: 15, b: 0, s: -15, d: -23, e: -30 });
    // Every letter a part uses has its tone, and every number its fixed colour.
    for (const kind of KINDS)
        for (const part of ROBOT_PARTS[kind])
            for (const [role] of part.layers) assert.ok(typeof role === "number" ? role >= 0 && role < ROBOT_PARTS.fixed.length && Number.isInteger(role) : role === "o" || role in ROBOT_TONES, `${part.name}: ${role}`);
});

// ---- the markup ----

test("the markup is well formed and only a drawing: no script, no id, no outside address", () => {
    for (const account of ACCOUNTS)
        for (const options of [undefined, { size: 16 }, { size: 64 }, { size: 24, robots: ROBOT_PARTS }, { size: 96, robots: ROBOT_PARTS }, { size: 24, picture: PICTURE }, { size: 64, picture: PICTURE, rim: false }, { size: 64, rim: false, robots: ROBOT_PARTS }]) {
            const elements = person(account, options);
            assert.ok(elements.slice(1).every((element) => (element.depth === 1 || element.inside === "g") && element.name !== "svg"), "one svg, its shapes inside it");
            assert.deepEqual(elements[0].has, { xmlns: "http://www.w3.org/2000/svg", width: String(options?.size ?? 24), height: String(options?.size ?? 24), viewBox: "0 0 100 100", role: "img", "aria-label": account });
        }
});

test("two people in one document, the same one twice: nothing of one can be taken for the other's", () => {
    const one = personCoin("alice7", { size: 64, robots: ROBOT_PARTS }).svg;
    const other = personCoin("bob2", { size: 24, picture: PICTURE }).svg;
    for (const element of read(one + other + one))
        for (const [key, value] of Object.entries(element.has)) {
            assert.notEqual(key, "id");
            assert.ok(!/url\(|#/.test(value) || key === "aria-label", `${key}="${value}" points at nothing`);
        }
});

test("texts that are not names cannot leave their attribute", () => {
    const account = `"><script>alert(1)</script><svg onload="x`;
    const picture = `x" onerror="alert(1)"><script>&amp;</script>`;
    for (const options of [{ size: 24 }, { size: 64, robots: ROBOT_PARTS }, { size: 24, picture }, { size: 64, picture, rim: false }]) assert.equal(person(account, options)[0].has["aria-label"], account);
});

// ---- the sizes ----

/** The markup without the size it is drawn at. */
const shape = (svg) => svg.replace(/ width="[^"]*" height="[^"]*" viewBox/, " viewBox");

test("under COIN_LARGE_FROM a row's drawing, from it the full one; 24 where no size is given", () => {
    for (const account of ACCOUNTS.slice(0, 10))
        for (const more of [{ robots: ROBOT_PARTS }, { picture: PICTURE }, { rim: false, robots: ROBOT_PARTS }]) {
            const row = personCoin(account, { ...more, size: 24 }).svg;
            const large = personCoin(account, { ...more, size: 64 }).svg;
            assert.notEqual(shape(row), shape(large));
            for (const size of [8, 16, 32, 39.5]) assert.equal(shape(personCoin(account, { ...more, size }).svg), shape(row), `${size}`);
            for (const size of [COIN_LARGE_FROM, 48, 512]) assert.equal(shape(personCoin(account, { ...more, size }).svg), shape(large), `${size}`);
            assert.ok(personCoin(account, { ...more, size: 39.5 }).svg.includes(' width="39.5" height="39.5" '));
            for (const size of [undefined, 0, -8, NaN, Infinity, "64", null]) assert.equal(personCoin(account, { ...more, size }).svg, row, `${size}`);
        }
});

test("in a row the robot is drawn without its shades, highlights and rivets, and each part's outline is heavier", () => {
    let left = 0;
    for (const account of [...ACCOUNTS, ...Array.from({ length: 200 }, (_, i) => `robot-${i}`)]) {
        const { recipe } = personCoin(account);
        const row = robotOf(person(account, { size: 24, robots: ROBOT_PARTS })).shapes;
        const large = robotOf(person(account, { size: 64, robots: ROBOT_PARTS })).shapes;
        const expected = [];
        for (const kind of KINDS) {
            const part = partOf(kind, recipe.robot[kind]);
            part.layers.forEach(([, path, on], place) => {
                if (on) left++;
                else expected.push({ d: path, heavier: place === 0 });
            });
            left += part.dots.length / 3;
        }
        assert.deepEqual(row.map((element) => element.name), expected.map(() => "path"), `${account}: no rivets, no layer that lies on another`);
        row.forEach((element, i) => {
            assert.equal(element.has.d, expected[i].d);
            assert.deepEqual([element.has.stroke, element.has["stroke-linejoin"]], expected[i].heavier ? [css(ROBOT_OUTLINE), "round"] : [undefined, undefined]);
            if (expected[i].heavier) assert.ok(Number(element.has["stroke-width"]) >= 8, "a line a row can show");
        });
        assert.ok(large.every((element) => !("stroke" in element.has)), "large: the outline as it is drawn");
        assert.ok(large.length >= row.length);
    }
    assert.ok(left > 0, "there was something to leave out");
});

// ---- the robots' parts ----

test("the parts are every part the recipe names and no other", () => {
    for (const [kind, list] of [["body", ROBOT_BODIES], ["face", ROBOT_FACES], ["eyes", ROBOT_EYES], ["mouth", ROBOT_MOUTHS], ["accessory", ROBOT_ACCESSORIES]]) {
        assert.deepEqual(ROBOT_PARTS[kind].map((part) => part.name).sort(), list.map((value) => value.name).sort(), kind);
        assert.equal(new Set(list.map((value) => value.name)).size, list.length, `${kind}: no name twice`);
    }
    // A recipe that names a part the parts do not have is said, not drawn without it.
    const lacking = { ...ROBOT_PARTS, eyes: ROBOT_PARTS.eyes.slice(0, 1) };
    assert.throws(() => {
        for (let i = 0; i < 50; i++) personCoin(`robot-${i}`, { size: 64, robots: lacking });
    }, /the robots' parts have no eyes-/);
});

/** Points along a path's text, each curve walked in 32 steps (its commands: M, l, c, z; whole numbers). */
const pointsOf = (path) => {
    const points = [];
    let at = [0, 0];
    for (const [, command, numbers] of path.matchAll(/([Mlcz])([^Mlcz]*)/g)) {
        const values = [...numbers.matchAll(/-?\d+/g)].map((found) => Number(found[0]));
        if (command === "M") {
            assert.equal(values.length, 2);
            at = values;
            points.push(at);
        } else if (command === "l") {
            assert.equal(values.length % 2, 0);
            for (let i = 0; i < values.length; i += 2) points.push((at = [at[0] + values[i], at[1] + values[i + 1]]));
        } else if (command === "c") {
            assert.equal(values.length % 6, 0);
            for (let i = 0; i < values.length; i += 6) {
                const [a, b, c, d] = [at, [at[0] + values[i], at[1] + values[i + 1]], [at[0] + values[i + 2], at[1] + values[i + 3]], [at[0] + values[i + 4], at[1] + values[i + 5]]];
                for (let step = 1; step <= 32; step++) {
                    const t = step / 32;
                    const u = 1 - t;
                    points.push([0, 1].map((axis) => u * u * u * a[axis] + 3 * u * u * t * b[axis] + 3 * u * t * t * c[axis] + t * t * t * d[axis]));
                }
                at = d;
            }
        } else assert.equal(values.length, 0);
    }
    return points;
};

test("every part is drawn inside the round field: nothing of a robot is ever on the rim", () => {
    for (const kind of KINDS)
        for (const part of ROBOT_PARTS[kind]) {
            for (const [, path] of part.layers) {
                assert.match(path, /^(M-?\d+[ -]\d+([lc][\d -]+)+z)+$/, `${part.name}: closed outlines in whole numbers`);
                // (One unit is half a pixel of the drawings the parts were made from, and a curve laid along the
                // field's edge is within one unit of it.)
                for (const [x, y] of pointsOf(path)) assert.ok(Math.hypot(x, y) <= ROBOT_PARTS.radius + 1, `${part.name}: a point at ${x}, ${y}`);
            }
            assert.equal(part.dots.length % 3, 0);
            for (let at = 0; at < part.dots.length; at += 3) assert.ok(Math.hypot(part.dots[at], part.dots[at + 1]) + part.dots[at + 2] <= ROBOT_PARTS.radius, `${part.name}: a rivet`);
            // The first layer is the whole part in the outline's colour, and no layer that lies on another is first.
            if (part.layers.length) assert.deepEqual([part.layers[0][0], part.layers[0][2]], ["o", 0], part.name);
        }
    // Parts of our own are beside the borrowed ones in every kind but the body.
    assert.deepEqual(Object.fromEntries(KINDS.map((kind) => [kind, [ROBOT_PARTS[kind].filter((part) => !part.ours).length, ROBOT_PARTS[kind].filter((part) => part.ours).length]])), { body: [10, 0], face: [10, 2], accessory: [10, 3], eyes: [10, 3], mouth: [10, 3] });
});

test("the parts are fetched when asked for, once", async () => {
    const first = robotParts();
    assert.equal(robotParts(), first, "one fetch");
    assert.equal(await first, ROBOT_PARTS);
    assert.equal(await robotParts(), ROBOT_PARTS);
});

// ---- the colours ----

test("no two of the robot's colours are nearer than 0.11 in OKLab, no two colours behind nearer than 0.1; the outline is 11 to 1 against each colour behind", () => {
    assert.ok(nearest(ROBOT_PAINTS) >= 0.11, `paints: ${nearest(ROBOT_PAINTS).toFixed(3)}`);
    assert.ok(nearest(ROBOT_FIELDS) >= 0.1, `fields: ${nearest(ROBOT_FIELDS).toFixed(3)}`);
    for (const field of ROBOT_FIELDS) assert.ok(contrast(ROBOT_OUTLINE, field) >= 11, `the outline on ${field}: ${contrast(ROBOT_OUTLINE, field).toFixed(1)} to 1`);
    // As they are drawn: the field's disc and the robot's base are the lists' colours.
    for (let i = 0; i < 400; i++) {
        const account = `robot-${i}`;
        const { recipe } = personCoin(account);
        const drawn = parts(person(account, { size: 64, robots: ROBOT_PARTS }));
        assert.equal(drawn.disc.has.fill, css(ROBOT_FIELDS[recipe.robot.field]));
    }
});

// ---- the empty place ----

test("the place of a person with no name yet: an empty round place, no account's rim and no robot", () => {
    for (const size of [24, 64]) {
        const elements = drawing(emptyCoin(size));
        assert.deepEqual(elements[0].has, { xmlns: "http://www.w3.org/2000/svg", width: String(size), height: String(size), viewBox: "0 0 100 100", role: "img", "aria-label": "" });
        assert.deepEqual(elements.slice(1).map((element) => [element.name, element.has.fill]), [["circle", "none"]]);
        // A grey that is 3 to 1 against a white page and against a dark one.
        const grey = /^hsl\((\d+),(\d+)%,(\d+)%\)$/.exec(elements[1].has.stroke).slice(1).map(Number);
        assert.ok(contrast(grey, [0, 0, 100]) >= 3 && contrast(grey, [220, 16, 15]) >= 3, `${grey}`);
        // It is nobody's: not the image of the account with the empty name.
        assert.notEqual(emptyCoin(size), personCoin("", { size }).svg);
        assert.ok(Number(elements[1].has.r) + Number(elements[1].has["stroke-width"]) / 2 <= 50);
    }
    assert.equal(emptyCoin(), emptyCoin(24));
    assert.equal(emptyCoin(NaN), emptyCoin(24));
});

// ---- the count ----

test("the count is the head's table: the rim's is the coin's ring's, the robot's from its lists", () => {
    const looks = personLooks();
    assert.deepEqual(looks.rim, coinLooks().ring);
    assert.equal(looks.robot.large.looks, ROBOT_FIELDS.length * ROBOT_PAINTS.length * ROBOT_BODIES.length * ROBOT_FACES.length * ROBOT_EYES.length * ROBOT_MOUTHS.length * ROBOT_ACCESSORIES.length * ROBOT_TURNS.length);
    assert.equal(looks.both.large.looks, looks.rim.large.looks * looks.robot.large.looks);
    assert.deepEqual(looks, {
        rim: { row: { looks: 640, bits: 9.3, half: 31 }, large: { looks: 1280, bits: 10.3, half: 43 } },
        robot: { row: { looks: 912, bits: 9.8, half: 36 }, large: { looks: 50618880, bits: 25.6, half: 8378 } },
        both: { row: { looks: 583608, bits: 19.2, half: 900 }, large: { looks: 64792166400, bits: 35.9, half: 299702 } },
    });
});
