// A TOKEN'S COIN: the generated picture of a token that has none of its own, and the ring round one that has.
//
// A token is shown as a coin and its name. The coin is worked out from the token's issuer (an account's name) and
// the name the issuer gave it, by ONE function, `tokenCoin`, the same everywhere and for ever:
//
//   - THE RING (the metal, the ring's width, the blank's outline, the pattern on the ring) is from the ISSUER ALONE:
//     all of an issuer's tokens have the same ring, and another issuer's have another;
//   - THE FACE (the field's colour, the figure, its colour, how many times it repeats, its centre, the marks under
//     it, its pose) is from the issuer AND the name: two tokens of one issuer differ in the face;
//   - A PICTURE the issuer gave the token is drawn INSIDE the issuer's ring, never in place of it: the same picture
//     under another issuer has another ring round it;
//   - THE BACK is the issuer's side: the face of the empty name, struck in the ring's own metal.
//
// It is a pure function: no page, no network, no clock, no counter. It fetches nothing (a picture is an address
// or a `data:` URL the caller gives, and the page that shows the markup loads it). The markup has no script, no
// `id` (any number of coins in one document), no outside address, and the same colours on a light and on a dark
// page: a coin is a picture, as an icon is.
//
// THE RECIPE HAS A NUMBER, `COIN_RECIPE`. A change of any list below, of the bytes hashed or of the bits a choice
// reads is ANOTHER RECIPE with another number, never a quiet change: a coin a person has learnt stays that coin.
//
// THE HASH is SHA-256 (FIPS 180-4), of exactly these bytes:
//
//   the ring:  SHA-256( UTF-8(issuer) )
//   the face:  SHA-256( UTF-8(issuer) , 0xFF , UTF-8(name) )
//
// The one byte 0xFF is in no UTF-8 text, so no issuer and name are hashed as another issuer and name are, and no
// face is hashed as a ring is. The texts are hashed as given: no case is folded, nothing is trimmed.
//
// WHICH TEXT A CALLER GIVES. A token's coin must be the same on every device and for ever, so the texts are the
// ones every device has. An account or a token's name whose spelling not everybody knows (a hashed name) is given
// as the text of its NUMBER (`#…`), also on a device that was told the spelling; a readable name is given as it is
// written. A token with no name yet is given as `#` and its number: its face changes once if the issuer names it
// later, its ring does not.
//
// WHERE THIS COIN IS SHOWN. It is the DEFAULT, for a token whose issuer draws no coin of its own. Which coin a
// token has is the Wallet's answer for that token; a view draws this one only where that answer says the issuer
// draws none, so that a person never sees two coins for one token.
//
// A PICTURE, two rules for the caller. Its address is one the page built itself from the picture's content id,
// never an address an issuer gave. And no picture is passed for a token the person has not accepted, so nothing
// is fetched for it. With a picture the markup has to be placed in the page itself: an SVG shown as an image
// loads nothing outside itself.
//
// THE BITS. Each choice reads four bytes of its digest that no other choice reads, as one unsigned number, first
// byte highest, and takes the rest of dividing it by the number of its values (over 4,294,967,296 numbers no value
// of a list of at most 20 is more likely than another by more than five parts in a thousand million):
//
//   ring digest   bits   0- 31  metal          face digest   bits   0- 31  field
//                 bits  32- 63  band                         bits  32- 63  ink
//                 bits  64- 95  blank                        bits  64- 95  kind
//                 bits  96-127  edge                         bits  96-127  fold
//                 bits 128-255  not read                     bits 128-159  centre
//                                                            bits 160-191  marks
//                                                            bits 192-223  pose
//                                                            bits 224-255  not read
//
// TWO DRAWINGS. Under `COIN_LARGE_FROM` pixels (a list's row) the coin is drawn with heavier lines and without
// what nobody can see at that size; from it upward, in full. What a row cannot show is not counted for a row:
// each value of a list says which look it has in a row (`row`), and values that share one are one look there. A
// row is taken as 24 pixels on a screen of two device pixels a pixel or more: the ring's four patterns and four
// outlines, the figure's centre, and three, four, five, six and "many" repeats of a figure can be told apart
// there; eight repeats from twelve, the marks and the pose cannot.
//
// THE COUNT (`coinLooks()` works it out from the lists; a test holds these figures to it). "Looks": as many
// equally likely looks. "Half": the number of issuers (the ring) or of tokens among which two alike are as
// likely as not.
//
//   part                 from             looks          bits    half
//   the ring, a row      issuer             640           9.3      31
//   the ring, large      issuer           1,280          10.3      43
//   the face, a row      issuer + name   10,368          13.3     121
//   the face, large      issuer + name  138,240          17.1     439
//   both, a row                       6,635,520          22.7   3,034
//   both, large                     176,947,200          27.4  15,663
//
// THE COLOURS are kept apart by measure, and a test holds each bound (OKLab, Björn Ottosson 2020, the distance
// between two colours being the straight line between them; contrast as WCAG 2 defines it):
//
//   - no two metals nearer than 0.12 (the first sketch's nearest pair was 0.06);
//   - no two fields nearer than 0.10 (the sketch's: 0.03), no two inks on one kind of field nearer than 0.15;
//   - every ink at least 4.5 to 1 against every field it is drawn on, and the back's figure at least 3 to 1
//     against the metal it is struck in;
//   - ON A LIGHT AND ON A DARK PAGE: every metal's outline at least 3 to 1 against a white page, and its body at
//     least 3 to 1 against a dark one (#20242c).
import hashJs from "hash.js";

/** The recipe's number. See the head: a change of the recipe is another number. */
export const COIN_RECIPE = 1;

/** From this many pixels the coin is drawn in full; under it, as a list's row shows it. */
export const COIN_LARGE_FROM = 40;

/** A colour: hue in degrees, saturation and lightness in percent (CSS `hsl()`). */
export type CoinColour = readonly [number, number, number];

/** THE RING'S METAL. The first four are gold, silver, copper and iron; the rest are laid out to be far from them and from each other. */
export const COIN_METALS: readonly CoinColour[] = [
    [45, 75, 58],
    [210, 8, 76],
    [18, 65, 52],
    [214, 6, 44],
    [164, 76, 44],
    [310, 52, 64],
    [198, 80, 60],
    [110, 64, 70],
    [268, 42, 54],
    [334, 44, 50],
    [340, 10, 60],
    [182, 74, 36],
    [134, 58, 36],
    [12, 80, 72],
    [180, 80, 58],
    [300, 78, 80],
    [46, 60, 36],
    [68, 74, 38],
    [208, 80, 44],
    [238, 80, 74],
];

/** THE RING'S WIDTH, in hundredths of the coin's width. */
export const COIN_BANDS = [
    { name: "narrow", width: 9, row: "narrow" },
    { name: "wide", width: 15, row: "wide" },
] as const;

/** THE BLANK'S OUTLINE. `fits`: the radius of the largest circle inside it. */
export const COIN_BLANKS = [
    { name: "round", fits: 49.75, row: "round" },
    { name: "square", fits: 49.75, row: "square" },
    { name: "eight", fits: 47.5, row: "eight" },
    { name: "lobed", fits: 46, row: "lobed" },
] as const;

/** THE PATTERN ON THE RING. A row has room for four: none, a line, long dashes, short ticks. */
export const COIN_EDGES = [
    { name: "plain", row: "plain" },
    { name: "rimmed", row: "plain" },
    { name: "double", row: "line" },
    { name: "wavy", row: "line" },
    { name: "dashed", row: "dashes" },
    { name: "notched", row: "dashes" },
    { name: "reeded", row: "ticks" },
    { name: "beaded", row: "ticks" },
] as const;

/** THE FIELD the figure is on: six light, six dark. */
export const COIN_FIELDS: readonly { colour: CoinColour; dark: boolean }[] = [
    { colour: [206, 90, 84], dark: false },
    { colour: [58, 90, 84], dark: false },
    { colour: [126, 52, 79], dark: false },
    { colour: [300, 72, 96], dark: false },
    { colour: [314, 90, 87], dark: false },
    { colour: [28, 90, 81], dark: false },
    { colour: [14, 90, 12], dark: true },
    { colour: [196, 86, 22], dark: true },
    { colour: [30, 90, 22], dark: true },
    { colour: [120, 80, 13], dark: true },
    { colour: [300, 46, 23], dark: true },
    { colour: [222, 90, 16], dark: true },
];

/** THE FIGURE'S COLOUR: what it is on a light field, and on a dark one. */
export const COIN_INKS: readonly { onLight: CoinColour; onDark: CoinColour }[] = [
    { onLight: [346, 86, 38], onDark: [14, 88, 75] },
    { onLight: [50, 90, 22], onDark: [60, 88, 56] },
    { onLight: [158, 50, 14], onDark: [120, 90, 50] },
    { onLight: [204, 82, 32], onDark: [174, 90, 67] },
    { onLight: [244, 90, 29], onDark: [212, 90, 75] },
    { onLight: [258, 90, 50], onDark: [88, 44, 59] },
    { onLight: [294, 88, 36], onDark: [298, 90, 78] },
    { onLight: [312, 90, 20], onDark: [290, 90, 93] },
];

/** THE FIGURE. */
export const COIN_KINDS = [
    { name: "petals", row: "petals" },
    { name: "star", row: "star" },
    { name: "rose", row: "rose" },
    { name: "nested", row: "nested" },
    { name: "rays", row: "rays" },
    { name: "dots", row: "dots" },
    { name: "wheel", row: "wheel" },
    { name: "blades", row: "blades" },
] as const;

/** HOW MANY TIMES the figure repeats round its centre. In a row eight and twelve are both "many". */
export const COIN_FOLDS = [
    { times: 3, row: "3" },
    { times: 4, row: "4" },
    { times: 5, row: "5" },
    { times: 6, row: "6" },
    { times: 8, row: "many" },
    { times: 12, row: "many" },
] as const;

/** THE FIGURE'S CENTRE. */
export const COIN_CENTRES = [
    { name: "none", row: "none" },
    { name: "eye", row: "eye" },
    { name: "dot", row: "dot" },
] as const;

/** THE MARKS under the figure, one to five: a row shows none. */
export const COIN_MARKS = [
    { count: 1, row: "" },
    { count: 2, row: "" },
    { count: 3, row: "" },
    { count: 4, row: "" },
    { count: 5, row: "" },
] as const;

/** THE POSE: upright, or turned by half a step. Drawn at every size, counted only large. */
export const COIN_POSES = [
    { half: 0, row: "" },
    { half: 1, row: "" },
] as const;

/** Which ring and which face a token has. */
export type CoinRecipe = {
    /** `COIN_RECIPE`. */
    version: number;
    /** From the issuer alone. `metal`: its place in `COIN_METALS`; the others, a name of their list. */
    ring: { metal: number; band: string; blank: string; edge: string };
    /** From the issuer and the name. `field`, `ink`: places in `COIN_FIELDS`, `COIN_INKS`. */
    face: { field: number; ink: number; kind: string; fold: number; centre: string; marks: number; pose: number };
};

export type CoinOptions = {
    /** The side of the square the coin is drawn in, in pixels (24 where none is given). */
    size?: number;
    /** "face": the token's side. "back": the issuer's side, the same for all of the issuer's tokens. */
    side?: "face" | "back";
    /** The token's own picture, drawn inside the ring in place of the figure: its address or a `data:` URL. The page that shows the markup loads it. */
    picture?: string;
};

/** A token's coin: which it is, and its drawing. */
export type Coin = { recipe: CoinRecipe; svg: string };

export const sha256 = (bytes: number[]): number[] => hashJs.sha256().update(bytes).digest() as number[];

/** The choice that reads the digest's bytes `4 * place` to `4 * place + 3`, among `values`. */
export const choice = (digest: number[], place: number, values: number): number => {
    const at = 4 * place;
    return (digest[at] * 16777216 + digest[at + 1] * 65536 + digest[at + 2] * 256 + digest[at + 3]) % values;
};

export const SEPARATOR = 0xff;

export const ringOf = (issuer: string) => {
    const digest = sha256(Array.from(new TextEncoder().encode(issuer)));
    return {
        metal: choice(digest, 0, COIN_METALS.length),
        band: choice(digest, 1, COIN_BANDS.length),
        blank: choice(digest, 2, COIN_BLANKS.length),
        edge: choice(digest, 3, COIN_EDGES.length),
    };
};

const faceOf = (issuer: string, name: string) => {
    const text = new TextEncoder();
    const digest = sha256([...text.encode(issuer), SEPARATOR, ...text.encode(name)]);
    return {
        field: choice(digest, 0, COIN_FIELDS.length),
        ink: choice(digest, 1, COIN_INKS.length),
        kind: choice(digest, 2, COIN_KINDS.length),
        fold: choice(digest, 3, COIN_FOLDS.length),
        centre: choice(digest, 4, COIN_CENTRES.length),
        marks: choice(digest, 5, COIN_MARKS.length),
        pose: choice(digest, 6, COIN_POSES.length),
    };
};

// THE DRAWING: a square of 100 by 100, the coin's centre at 50, 50; angles in degrees, clockwise from the top.

export const num = (value: number): string => String(Math.round(value * 100) / 100);
const point = (radius: number, degrees: number): [number, number] => {
    const turn = ((degrees - 90) * Math.PI) / 180;
    return [50 + radius * Math.cos(turn), 50 + radius * Math.sin(turn)];
};
export const pt = (radius: number, degrees: number): string => point(radius, degrees).map(num).join(" ");
/** A colour as CSS; a metal's lighter or darker tone is kept off white and off black. */
export const hsl = (colour: CoinColour, lighter = 0): string => `hsl(${colour[0]},${colour[1]}%,${lighter ? Math.max(8, Math.min(94, colour[2] + lighter)) : colour[2]}%)`;
export const escaped = (text: string): string => text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;").replace(/'/g, "&#39;");
export const disc = (radius: number, paint: string, at: [number, number] = [50, 50]): string => `<circle cx="${num(at[0])}" cy="${num(at[1])}" r="${num(radius)}" ${paint}/>`;

/** The lightness the metal's parts are drawn at, against the metal's own. */
export const TONE = { light: 22, field: 12, shade: -12, mark: -26, line: -30, struck: -40 };

export const blankOf = (blank: string, line: number, paint: string): string => {
    if (blank === "round") return disc(49.75 - line / 2, paint);
    if (blank === "square") return `<rect x="${num(0.25 + line / 2)}" y="${num(0.25 + line / 2)}" width="${num(99.5 - line)}" height="${num(99.5 - line)}" rx="30" ${paint}/>`;
    let path = "";
    if (blank === "eight") for (let i = 0; i < 8; i++) path += `${i ? "L" : "M"}${pt(51.41, 22.5 + i * 45)}`;
    else for (let i = 0; i < 8; i++) path += `${i ? "" : `M${pt(46, 0)}`}Q${pt(58.7, 22.5 + i * 45)} ${pt(46, 45 + i * 45)}`;
    return `<path d="${path}Z" ${paint}/>`;
};

export const edgeOf = (edge: string, inner: number, rim: number, light: string, dark: string): string => {
    const mid = (rim + inner) / 2;
    const band = rim - inner;
    const ring = (radius: number, paint: string) => disc(radius, `fill="none" ${paint}`);
    let out = "";
    // A row's four.
    if (edge === "line") out = ring(mid, `stroke="${dark}" stroke-width="${num(band * 0.34)}"`);
    if (edge === "dashes") {
        const step = (2 * Math.PI * mid) / 6;
        out = ring(mid, `stroke="${dark}" stroke-width="${num(band * 0.5)}" stroke-dasharray="${num(step * 0.56)} ${num(step * 0.44)}"`);
    }
    if (edge === "ticks") for (let i = 0; i < 16; i++) out += `<path d="M${pt(inner + 1.5, i * 22.5)}L${pt(rim - 1, i * 22.5)}" stroke="${dark}" stroke-width="3.4"/>`;
    // The eight of a large coin.
    if (edge === "rimmed") out = ring(rim - 1.6, `stroke="${light}" stroke-width="1.6"`);
    if (edge === "double") out = ring(rim - 2, `stroke="${dark}" stroke-width="1.6"`) + ring(inner + 2.5, `stroke="${dark}" stroke-width="1.6"`);
    if (edge === "wavy") {
        for (let i = 0; i < 12; i++) out += `${i ? "" : `M${pt(rim - 1.5, 0)}`}Q${pt(inner + 1 - (rim - inner) * 0.35, i * 30 + 15)} ${pt(rim - 1.5, i * 30 + 30)}`;
        out = `<path d="${out}Z" fill="none" stroke="${dark}" stroke-width="2.2" stroke-linejoin="round"/>`;
    }
    if (edge === "dashed") {
        const step = (2 * Math.PI * mid) / 16;
        out = ring(mid, `stroke="${dark}" stroke-width="${num(band * 0.5)}" stroke-dasharray="${num(step * 0.6)} ${num(step * 0.4)}"`);
    }
    if (edge === "notched") {
        for (let i = 0; i < 12; i++) out += `M${pt(rim + 0.5, i * 30 - 5.5)}L${pt(inner + 2, i * 30)}L${pt(rim + 0.5, i * 30 + 5.5)}Z`;
        out = `<path d="${out}" fill="${dark}"/>`;
    }
    if (edge === "reeded") {
        for (let i = 0; i < 48; i++) out += `M${pt(inner + 1.5, i * 7.5)}L${pt(rim - 1, i * 7.5)}`;
        out = `<path d="${out}" stroke="${dark}" stroke-width="1.6"/>`;
    }
    if (edge === "beaded") for (let i = 0; i < 20; i++) out += disc(Math.min(2.8, band * 0.34), `fill="${light}" stroke="${dark}" stroke-width=".6"`, point(mid, i * 18));
    return out;
};

const figureOf = (kind: string, times: number, turn: number, reach: number, ink: string, field: string, row: boolean): string => {
    const step = 360 / times;
    let path = "";
    if (kind === "petals") {
        const half = (step / 2) * 0.72;
        for (let i = 0; i < times; i++) path += `M50 50Q${pt(reach * 0.75, turn + i * step - half)} ${pt(reach, turn + i * step)}Q${pt(reach * 0.75, turn + i * step + half)} 50 50Z`;
        return `<path d="${path}" fill="${ink}"/>`;
    }
    if (kind === "star") {
        for (let i = 0; i < times * 2; i++) path += `${i ? "L" : "M"}${pt(i % 2 ? reach * (row ? 0.5 : 0.42) : reach, turn + (i * step) / 2)}`;
        return `<path d="${path}Z" fill="${ink}"/>`;
    }
    if (kind === "rose") {
        // A smooth flower: through the middles of a star's sides, each of its corners pulling the line.
        const corner = (i: number) => point(i % 2 ? reach * 0.3 : reach * 1.12, turn + (i * step) / 2);
        const middle = (i: number) => {
            const a = corner(i);
            const b = corner(i + 1);
            return `${num((a[0] + b[0]) / 2)} ${num((a[1] + b[1]) / 2)}`;
        };
        for (let i = 0; i < times * 2; i++) path += `${i ? "" : `M${middle(times * 2 - 1)}`}Q${corner(i).map(num).join(" ")} ${middle(i)}`;
        return `<path d="${path}Z" fill="${ink}" fill-opacity=".35" stroke="${ink}" stroke-width="${row ? 4 : 3}" stroke-linejoin="round"/>`;
    }
    if (kind === "nested") {
        let out = "";
        for (let level = 0; level < 3; level++) {
            path = "";
            for (let i = 0; i < times; i++) path += `${i ? "L" : "M"}${pt(reach * (1 - level * 0.3), turn + (level * step) / 2 + i * step)}`;
            out += `<path d="${path}Z" fill="${level % 2 ? field : ink}"/>`;
        }
        return out;
    }
    if (kind === "rays") {
        const half = step * 0.24;
        for (let i = 0; i < times; i++) path += `M${pt(reach * 0.3, turn + i * step - half * 1.5)}L${pt(reach, turn + i * step - half)}L${pt(reach, turn + i * step + half)}L${pt(reach * 0.3, turn + i * step + half * 1.5)}Z`;
        return `<path d="${path}" fill="${ink}"/>`;
    }
    if (kind === "dots") {
        let out = "";
        for (let i = 0; i < times; i++) out += disc(Math.min(reach * 0.26, (reach * 2) / times), `fill="${ink}"`, point(reach * 0.72, turn + i * step));
        return out;
    }
    if (kind === "wheel") {
        for (let i = 0; i < times; i++) path += `M50 50L${pt(reach * 0.86, turn + i * step)}`;
        return disc(reach * 0.86, `fill="none" stroke="${ink}" stroke-width="${num(reach * (row ? 0.2 : 0.16))}"`) + `<path d="${path}" stroke="${ink}" stroke-width="${num(reach * (row ? 0.17 : 0.13))}"/>`;
    }
    // "blades": a pinwheel, each blade straight on one side and full on the other.
    for (let i = 0; i < times; i++) path += `M50 50L${pt(reach, turn + i * step)}Q${pt(reach * 0.95, turn + i * step + step * 0.5)} ${pt(reach * 0.42, turn + i * step + step * 0.62)}Z`;
    return `<path d="${path}" fill="${ink}"/>`;
};

/**
 * A TOKEN'S COIN, from its issuer (an account's name) and the name the issuer gave it: which ring and which face
 * it has (`recipe`), and its drawing (`svg`, markup for the page to place). The same answer for the same texts,
 * everywhere and for ever (`COIN_RECIPE`).
 */
export const tokenCoin = (issuer: string, name: string, options: CoinOptions = {}): Coin => {
    const ring = ringOf(issuer);
    const face = faceOf(issuer, name);
    const recipe: CoinRecipe = {
        version: COIN_RECIPE,
        ring: { metal: ring.metal, band: COIN_BANDS[ring.band].name, blank: COIN_BLANKS[ring.blank].name, edge: COIN_EDGES[ring.edge].name },
        face: {
            field: face.field,
            ink: face.ink,
            kind: COIN_KINDS[face.kind].name,
            fold: COIN_FOLDS[face.fold].times,
            centre: COIN_CENTRES[face.centre].name,
            marks: COIN_MARKS[face.marks].count,
            pose: COIN_POSES[face.pose].half,
        },
    };

    const size = typeof options.size === "number" && Number.isFinite(options.size) && options.size > 0 ? options.size : 24;
    const row = size < COIN_LARGE_FROM;
    const back = options.side === "back";
    const metal = COIN_METALS[ring.metal];
    const line = row ? 3 : 1.5;
    const rim = COIN_BLANKS[ring.blank].fits - line - 0.25;
    const inner = rim - COIN_BANDS[ring.band].width;
    const dark = hsl(metal, TONE.mark);
    const outline = `stroke="${hsl(metal, TONE.line)}" stroke-width="${num(line)}" stroke-linejoin="round"`;

    let out = blankOf(COIN_BLANKS[ring.blank].name, line, `fill="${hsl(metal)}" ${outline}`);
    if (!row) {
        // The light from the upper left: a lighter and a darker arc along the ring.
        const mid = (rim + inner) / 2;
        const arc = (from: number, to: number, paint: string) => `<path d="M${pt(mid, from)}A${num(mid)} ${num(mid)} 0 0 1 ${pt(mid, to)}" fill="none" stroke="${paint}" stroke-width="${num((rim - inner) * 0.8)}" stroke-opacity=".5"/>`;
        out += arc(255, 15, hsl(metal, TONE.light)) + arc(75, 195, hsl(metal, TONE.shade));
    }
    out += edgeOf(row ? COIN_EDGES[ring.edge].row : COIN_EDGES[ring.edge].name, inner, rim, hsl(metal, TONE.light), dark);

    // The back and a picture are on the ring's own metal; the face, on its field.
    const shown = back ? faceOf(issuer, "") : face;
    const own = back || !!options.picture;
    const field = own ? hsl(metal, TONE.field) : hsl(COIN_FIELDS[shown.field].colour);
    const ink = own ? hsl(metal, TONE.struck) : hsl(COIN_FIELDS[shown.field].dark ? COIN_INKS[shown.ink].onDark : COIN_INKS[shown.ink].onLight);
    const inside = `stroke="${hsl(metal, TONE.line)}" stroke-width="${row ? 2.5 : 1.2}"`;
    out += disc(inner, `fill="${field}" ${inside}`);
    if (options.picture) {
        const half = inner - (row ? 1.25 : 0.6);
        out += `<image href="${escaped(options.picture)}" x="${num(50 - half)}" y="${num(50 - half)}" width="${num(half * 2)}" height="${num(half * 2)}" preserveAspectRatio="xMidYMid slice" clip-path="circle(50%)"/>`;
    } else {
        const reach = inner - (row ? 5 : 6);
        const times = COIN_FOLDS[shown.fold].times;
        out += figureOf(COIN_KINDS[shown.kind].name, times, (COIN_POSES[shown.pose].half * 180) / times, reach, ink, field, row);
        const centre = COIN_CENTRES[shown.centre].name;
        // An eye is open and a dot is full; a row has no room for the dot's own small hole.
        if (centre === "eye") out += disc(reach * (row ? 0.3 : 0.2), `fill="${field}" stroke="${ink}" stroke-width="${row ? 3.5 : 2.4}"`);
        if (centre === "dot") out += disc(reach * (row ? 0.34 : 0.3), `fill="${ink}"`) + (row ? "" : disc(reach * 0.13, `fill="${field}"`));
        if (!row && !back) {
            const count = COIN_MARKS[shown.marks].count;
            for (let i = 0; i < count; i++) out += disc(1.9, `fill="${ink}"`, point(inner - 3.2, 180 + (i - (count - 1) / 2) * 14));
        }
    }
    const label = escaped(back ? issuer : `${issuer}.${name}`);
    return { recipe, svg: `<svg xmlns="http://www.w3.org/2000/svg" width="${num(size)}" height="${num(size)}" viewBox="0 0 100 100" role="img" aria-label="${label}">${out}</svg>` };
};

/** How many looks a part has, the same in bits, and among how many two alike are as likely as not. */
export type CoinCount = { looks: number; bits: number; half: number };

export const counted = (looks: number): CoinCount => {
    // The smallest number among which two alike are at least as likely as not.
    let half = 1;
    for (let apart = 1; apart > 0.5; half++) apart *= 1 - half / looks;
    return { looks: Math.round(looks), bits: Math.round(Math.log2(looks) * 10) / 10, half };
};

/**
 * As how many equally likely looks a list counts in a row: one over the chance that two of its values, each taken
 * at random, have the same row drawing (four values of four drawings: 4; six of which two share one: 4.5).
 */
export const rows = (list: readonly { row: string }[]): number => {
    const share = new Map<string, number>();
    for (const value of list) share.set(value.row, (share.get(value.row) ?? 0) + 1);
    let alike = 0;
    for (const values of share.values()) alike += (values / list.length) ** 2;
    return 1 / alike;
};

/** THE COUNT of this recipe, from the lists' lengths: the ring, the face and both, as a row shows them and large. */
export const coinLooks = (): { ring: { row: CoinCount; large: CoinCount }; face: { row: CoinCount; large: CoinCount }; both: { row: CoinCount; large: CoinCount } } => {
    const ring = {
        row: COIN_METALS.length * rows(COIN_BANDS) * rows(COIN_BLANKS) * rows(COIN_EDGES),
        large: COIN_METALS.length * COIN_BANDS.length * COIN_BLANKS.length * COIN_EDGES.length,
    };
    const face = {
        row: COIN_FIELDS.length * COIN_INKS.length * rows(COIN_KINDS) * rows(COIN_FOLDS) * rows(COIN_CENTRES) * rows(COIN_MARKS) * rows(COIN_POSES),
        large: COIN_FIELDS.length * COIN_INKS.length * COIN_KINDS.length * COIN_FOLDS.length * COIN_CENTRES.length * COIN_MARKS.length * COIN_POSES.length,
    };
    return {
        ring: { row: counted(ring.row), large: counted(ring.large) },
        face: { row: counted(face.row), large: counted(face.large) },
        both: { row: counted(ring.row * face.row), large: counted(ring.large * face.large) },
    };
};
