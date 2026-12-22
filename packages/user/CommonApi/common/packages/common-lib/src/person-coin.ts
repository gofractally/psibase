// A PERSON'S IMAGE: how an account is drawn wherever a person is shown (a list's row, a chat, a profile).
//
// An account is shown as a round image, worked out from the account's name by ONE function, `personCoin`, the same
// everywhere and for ever:
//
//   - THE RIM is the coin's ring for that account (coin.ts): the very ring `tokenCoin` draws round every token the
//     account issues, from the same bytes, bits and lists. There is no second ring: this file reads the ring's
//     choices with the coin's own `ringOf` and draws them with the coin's own shapes;
//   - INSIDE, WITH NO PICTURE GIVEN: A ROBOT, put together from the account alone: a body, a face, eyes, a mouth and
//     an accessory, a colour for it and a colour behind it, and which way it looks;
//   - INSIDE, WITH A PICTURE GIVEN: the picture, cut round, the rim round it. A picture never takes the rim's place;
//   - WITHOUT THE RIM (`rim: false`, for an account that has paid to have none): the picture alone, round; or the
//     robot alone on its round field, where there is no picture.
//
// A copy of somebody's name and picture has that person's picture and another rim: the rim cannot be chosen.
//
// NOTHING DRAWN HERE IS EVER STORED. The function is called where a person is shown. It is pure: no page, no
// network, no clock, no counter; it fetches nothing (a picture is an address or a `data:` URL the caller gives, and
// the page that shows the markup loads it: the rules for a picture's address are the coin's, coin.ts). The markup
// has no script, no `id` (any number of people in one document), no outside address, and the same colours on a
// light and on a dark page.
//
// THE ROBOTS' PARTS ARE NOT IN THIS FILE. They are a large file of outlines (robot-parts.ts, which also says whose
// drawings they are based on) that a page loads only where a robot is drawn (`robotParts()`, robots.ts) and hands
// to this function (`robots`). Until it has them the field is drawn empty, in the robot's own colour behind; the
// rim is drawn at once. Which parts an account has is this file's: the recipe names them.
//
// TWO RECIPES, TWO NUMBERS. The rim is `COIN_RECIPE` (coin.ts). The robot is `ROBOT_RECIPE`: a change of any list
// below, of the bytes hashed, of the bits a choice reads, or of a part's drawing that a person would see as another
// part, is ANOTHER RECIPE with another number, never a quiet change: a robot a person has learnt stays that robot.
//
// THE HASH is SHA-256 (FIPS 180-4), of exactly these bytes:
//
//   the rim:    SHA-256( UTF-8(account) )                    (the coin's ring)
//   the robot:  SHA-256( UTF-8(account) , 0xFF , 0xFF )
//
// The byte 0xFF is in no UTF-8 text; a ring is hashed from bytes with none of it and a token's face from bytes with
// one, so a robot is hashed as no ring and no face is. The text is hashed as given: no case is folded, nothing is
// trimmed. WHICH TEXT A CALLER GIVES is the coin's rule: the account's name as every device has it (a hashed name
// as the text of its number).
//
// THE BITS. As in the coin, each choice reads four bytes of its digest that no other choice reads, as one unsigned
// number, first byte highest, and takes the rest of dividing it by the number of its values:
//
//   robot digest   bits   0- 31  field           bits 128-159  eyes
//                  bits  32- 63  paint           bits 160-191  mouth
//                  bits  64- 95  body            bits 192-223  accessory
//                  bits  96-127  face            bits 224-255  turn
//
// TWO DRAWINGS, as the coin has. Under `COIN_LARGE_FROM` pixels (a list's row) the rim is the coin's row ring, and
// the robot is drawn without what nobody can see at that size: no shades, no highlights, no rivets, each part's
// outline heavier. From it upward, in full. What a row cannot show is not counted for a row: each value says which
// look it has there (`row`), and values that share one are counted as one look, though each is still drawn from its
// own outline.
//
// THE COUNT (`personLooks()` works it out from the lists; a test holds these figures to it). "Looks": as many
// equally likely looks. "Half": the number of accounts among which two alike are as likely as not.
//
//   part                           looks    bits      half
//   the rim, a row                   640     9.3        31      (the coin's ring)
//   the rim, large                 1,280    10.3        43
//   the robot, a row                 912     9.8        36
//   the robot, large          50,618,880    25.6     8,378
//   both, a row                  583,608    19.2       900
//   both, large           64,792,166,400    35.9   299,702
//
// In a row the robot is counted by its two colours, its head's shape (four looks) and what it has on its head
// (three); its eyes, mouth and body are drawn and not counted.
//
// WITH A PICTURE the rim is all that is the account's own: 1,280 looks large and 640 in a row. That is what a copy
// of a name and a picture has to match, and the figure to judge the rim by.
//
// THE COLOURS are kept apart by measure, and a test holds each bound (OKLab and contrast as in coin.ts):
//
//   - no two of the robot's colours nearer than 0.11, no two of the colours behind nearer than 0.1;
//   - the outline at least 11 to 1 against every colour behind: a robot reads on its field whatever its own colour.
import { type CoinColour, type CoinCount, COIN_BANDS, COIN_BLANKS, COIN_EDGES, COIN_LARGE_FROM, COIN_METALS, COIN_RECIPE, SEPARATOR, TONE, blankOf, choice, counted, disc, edgeOf, escaped, hsl, num, pt, ringOf, rows, sha256 } from "./coin.ts";
import type { RobotParts } from "./robot-parts.ts";

/** The robot recipe's number. See the head: a change of the recipe is another number. */
export const ROBOT_RECIPE = 1;

/** THE COLOUR BEHIND the robot: six light ones. */
export const ROBOT_FIELDS: readonly CoinColour[] = [
    [206, 90, 84],
    [58, 90, 84],
    [126, 52, 79],
    [300, 72, 96],
    [314, 90, 87],
    [28, 90, 81],
];

/** THE ROBOT'S OWN COLOUR. */
export const ROBOT_PAINTS: readonly CoinColour[] = [
    [198, 75, 51],
    [224, 76, 54],
    [262, 64, 64],
    [296, 54, 42],
    [326, 74, 66],
    [356, 76, 52],
    [342, 60, 38],
    [26, 90, 52],
    [46, 92, 50],
    [78, 62, 46],
    [128, 48, 40],
    [158, 58, 58],
    [182, 78, 32],
    [24, 40, 36],
    [214, 10, 58],
    [210, 16, 86],
];

/** The lightness a part's layer is drawn at, against the robot's own colour: by the layer's letter (robot-parts.ts). */
export const ROBOT_TONES: Readonly<Record<string, number>> = { l: 25, m: 15, b: 0, s: -15, d: -23, e: -30 };

/** The outline's colour, on every robot. */
export const ROBOT_OUTLINE: CoinColour = [2, 52, 14];

/** THE BODY. A row shows that there is one, not which. */
export const ROBOT_BODIES = [
    { name: "body-1", row: "" },
    { name: "body-2", row: "" },
    { name: "body-3", row: "" },
    { name: "body-4", row: "" },
    { name: "body-5", row: "" },
    { name: "body-6", row: "" },
    { name: "body-7", row: "" },
    { name: "body-8", row: "" },
    { name: "body-9", row: "" },
    { name: "body-10", row: "" },
] as const;

/** THE FACE: the head's shape. */
export const ROBOT_FACES = [
    { name: "face-1", row: "tall" },
    { name: "face-2", row: "round" },
    { name: "face-3", row: "tall" },
    { name: "face-4", row: "tall" },
    { name: "face-5", row: "tall" },
    { name: "face-6", row: "tall" },
    { name: "face-7", row: "wide" },
    { name: "face-8", row: "square" },
    { name: "face-9", row: "wide" },
    { name: "face-10", row: "round" },
    { name: "face-box", row: "square" },
    { name: "face-dome", row: "square" },
] as const;

/** THE EYES. A row shows that there are eyes, not which. */
export const ROBOT_EYES = [
    { name: "eyes-1", row: "" },
    { name: "eyes-2", row: "" },
    { name: "eyes-3", row: "" },
    { name: "eyes-4", row: "" },
    { name: "eyes-5", row: "" },
    { name: "eyes-6", row: "" },
    { name: "eyes-7", row: "" },
    { name: "eyes-8", row: "" },
    { name: "eyes-9", row: "" },
    { name: "eyes-10", row: "" },
    { name: "eyes-round", row: "" },
    { name: "eyes-screens", row: "" },
    { name: "eyes-one", row: "" },
] as const;

/** THE MOUTH. A row shows none of its kind. */
export const ROBOT_MOUTHS = [
    { name: "mouth-1", row: "" },
    { name: "mouth-2", row: "" },
    { name: "mouth-3", row: "" },
    { name: "mouth-4", row: "" },
    { name: "mouth-5", row: "" },
    { name: "mouth-6", row: "" },
    { name: "mouth-7", row: "" },
    { name: "mouth-8", row: "" },
    { name: "mouth-9", row: "" },
    { name: "mouth-10", row: "" },
    { name: "mouth-smile", row: "" },
    { name: "mouth-grille", row: "" },
    { name: "mouth-oh", row: "" },
] as const;

/** THE ACCESSORY: what is on the head, or at the mouth; or none. */
export const ROBOT_ACCESSORIES = [
    { name: "accessory-1", row: "low" },
    { name: "accessory-2", row: "none" },
    { name: "accessory-3", row: "tall" },
    { name: "accessory-4", row: "low" },
    { name: "accessory-5", row: "tall" },
    { name: "accessory-6", row: "none" },
    { name: "accessory-7", row: "low" },
    { name: "accessory-8", row: "tall" },
    { name: "accessory-9", row: "tall" },
    { name: "accessory-10", row: "tall" },
    { name: "accessory-none", row: "none" },
    { name: "accessory-bulb", row: "low" },
    { name: "accessory-twin", row: "tall" },
] as const;

/** WHICH WAY THE ROBOT LOOKS: as drawn, or mirrored. A row does not show it. */
export const ROBOT_TURNS = [
    { mirrored: 0, row: "" },
    { mirrored: 1, row: "" },
] as const;

/** Which rim and which robot an account has. */
export type PersonRecipe = {
    /** The rim's recipe: `COIN_RECIPE`. */
    coin: number;
    /** The robot's recipe: `ROBOT_RECIPE`. */
    robots: number;
    /** The coin's ring for this account, as `tokenCoin` has it for every token the account issues. */
    rim: { metal: number; band: string; blank: string; edge: string };
    /** The robot. `field`, `paint`: places in `ROBOT_FIELDS`, `ROBOT_PAINTS`; the parts by name; `turn`: 1 mirrored. */
    robot: { field: number; paint: number; body: string; face: string; eyes: string; mouth: string; accessory: string; turn: number };
};

export type PersonOptions = {
    /** The side of the square the image is drawn in, in pixels (24 where none is given). */
    size?: number;
    /** The account's own picture, drawn inside the rim in place of the robot: its address or a `data:` URL. The page that shows the markup loads it. */
    picture?: string;
    /** False: no rim (the account has paid to have none). The picture, or the robot on its field, is drawn alone and round. */
    rim?: boolean;
    /** The robots' parts (`await robotParts()`). None given and no picture: the field is drawn empty. */
    robots?: RobotParts;
};

/** A person's image: which rim and robot the account has, and the drawing. */
export type Person = { recipe: PersonRecipe; svg: string };

const robotOf = (account: string) => {
    const digest = sha256([...new TextEncoder().encode(account), SEPARATOR, SEPARATOR]);
    return {
        field: choice(digest, 0, ROBOT_FIELDS.length),
        paint: choice(digest, 1, ROBOT_PAINTS.length),
        body: choice(digest, 2, ROBOT_BODIES.length),
        face: choice(digest, 3, ROBOT_FACES.length),
        eyes: choice(digest, 4, ROBOT_EYES.length),
        mouth: choice(digest, 5, ROBOT_MOUTHS.length),
        accessory: choice(digest, 6, ROBOT_ACCESSORIES.length),
        turn: choice(digest, 7, ROBOT_TURNS.length),
    };
};

/** How much heavier a part's outline is in a row, in the parts' own measure. */
const ROW_LINE = 12;

/** The robot, in a field of `radius` about the image's centre. Drawn in the order the parts lie on each other. */
const robotDrawn = (parts: RobotParts, robot: PersonRecipe["robot"], radius: number, row: boolean): string => {
    const paint = ROBOT_PAINTS[robot.paint];
    const outline = hsl(ROBOT_OUTLINE);
    const colourOf = (role: string | number): string => (typeof role === "number" ? hsl(parts.fixed[role]) : role === "o" ? outline : hsl(paint, ROBOT_TONES[role]));
    const scale = Math.round((radius / parts.radius) * 100000) / 100000;
    let out = `<g transform="translate(50 50) scale(${robot.turn ? -scale : scale} ${scale})">`;
    for (const [kind, name] of [["body", robot.body], ["face", robot.face], ["accessory", robot.accessory], ["eyes", robot.eyes], ["mouth", robot.mouth]] as const) {
        const part = parts[kind].find((one) => one.name === name);
        if (!part) throw new Error(`the robots' parts have no ${name}`);
        part.layers.forEach(([role, path, on], place) => {
            if (row && on) return;
            const heavier = row && place === 0 ? ` stroke="${outline}" stroke-width="${ROW_LINE}" stroke-linejoin="round"` : "";
            out += `<path d="${path}" fill="${colourOf(role)}" fill-rule="evenodd"${heavier}/>`;
        });
        if (!row) for (let at = 0; at + 2 < part.dots.length; at += 3) out += `<circle cx="${part.dots[at]}" cy="${part.dots[at + 1]}" r="${part.dots[at + 2]}" fill="${outline}"/>`;
    }
    return `${out}</g>`;
};

const sizeOf = (size: unknown): number => (typeof size === "number" && Number.isFinite(size) && size > 0 ? size : 24);

/**
 * A PERSON'S IMAGE, from the account's name: which rim and which robot the account has (`recipe`), and its drawing
 * (`svg`, markup for the page to place). The same answer for the same text and options, everywhere and for ever
 * (`COIN_RECIPE`, `ROBOT_RECIPE`).
 */
export const personCoin = (account: string, options: PersonOptions = {}): Person => {
    const ring = ringOf(account);
    const robot = robotOf(account);
    const recipe: PersonRecipe = {
        coin: COIN_RECIPE,
        robots: ROBOT_RECIPE,
        rim: { metal: ring.metal, band: COIN_BANDS[ring.band].name, blank: COIN_BLANKS[ring.blank].name, edge: COIN_EDGES[ring.edge].name },
        robot: {
            field: robot.field,
            paint: robot.paint,
            body: ROBOT_BODIES[robot.body].name,
            face: ROBOT_FACES[robot.face].name,
            eyes: ROBOT_EYES[robot.eyes].name,
            mouth: ROBOT_MOUTHS[robot.mouth].name,
            accessory: ROBOT_ACCESSORIES[robot.accessory].name,
            turn: ROBOT_TURNS[robot.turn].mirrored,
        },
    };

    const size = sizeOf(options.size);
    const row = size < COIN_LARGE_FROM;
    const rimmed = options.rim !== false;
    const metal = COIN_METALS[ring.metal];
    let out = "";
    // The round field's radius: inside the rim, or the whole image where there is none.
    let inner = 49.75;
    if (rimmed) {
        // THE COIN'S RING, as `tokenCoin` lays it out (coin.ts): a test holds the two to each other, part by part.
        const line = row ? 3 : 1.5;
        const rim = COIN_BLANKS[ring.blank].fits - line - 0.25;
        inner = rim - COIN_BANDS[ring.band].width;
        out = blankOf(COIN_BLANKS[ring.blank].name, line, `fill="${hsl(metal)}" stroke="${hsl(metal, TONE.line)}" stroke-width="${num(line)}" stroke-linejoin="round"`);
        if (!row) {
            const mid = (rim + inner) / 2;
            const arc = (from: number, to: number, paint: string) => `<path d="M${pt(mid, from)}A${num(mid)} ${num(mid)} 0 0 1 ${pt(mid, to)}" fill="none" stroke="${paint}" stroke-width="${num((rim - inner) * 0.8)}" stroke-opacity=".5"/>`;
            out += arc(255, 15, hsl(metal, TONE.light)) + arc(75, 195, hsl(metal, TONE.shade));
        }
        out += edgeOf(row ? COIN_EDGES[ring.edge].row : COIN_EDGES[ring.edge].name, inner, rim, hsl(metal, TONE.light), hsl(metal, TONE.mark));
    }
    const inside = `stroke="${hsl(metal, TONE.line)}" stroke-width="${row ? 2.5 : 1.2}"`;
    const picture = (half: number) => `<image href="${escaped(options.picture ?? "")}" x="${num(50 - half)}" y="${num(50 - half)}" width="${num(half * 2)}" height="${num(half * 2)}" preserveAspectRatio="xMidYMid slice" clip-path="circle(50%)"/>`;
    if (options.picture) {
        // The picture: inside the rim on the rim's own metal, as a token's is; alone where there is no rim.
        out += rimmed ? disc(inner, `fill="${hsl(metal, TONE.field)}" ${inside}`) + picture(inner - (row ? 1.25 : 0.6)) : picture(inner);
    } else {
        // The robot on its field. The field's edge is drawn again over the robot: a body ends at it.
        const field = ROBOT_FIELDS[robot.field];
        const edge = row ? 2.5 : 1.2;
        out += disc(inner, `fill="${hsl(field)}"${rimmed ? ` ${inside}` : ""}`);
        if (options.robots) out += robotDrawn(options.robots, recipe.robot, rimmed ? inner : inner - edge, row);
        out += rimmed ? disc(inner, `fill="none" ${inside}`) : disc(inner - edge / 2, `fill="none" stroke="${hsl(field, -34)}" stroke-width="${edge}"`);
    }
    return { recipe, svg: `<svg xmlns="http://www.w3.org/2000/svg" width="${num(size)}" height="${num(size)}" viewBox="0 0 100 100" role="img" aria-label="${escaped(account)}">${out}</svg>` };
};

/**
 * THE PLACE OF A PERSON WHO HAS NO NAME YET (a name being typed, and nothing typed): an empty round place, no
 * account's rim and no robot. The same grey on a light and on a dark page.
 */
export const emptyCoin = (size?: number): string => {
    const side = sizeOf(size);
    return `<svg xmlns="http://www.w3.org/2000/svg" width="${num(side)}" height="${num(side)}" viewBox="0 0 100 100" role="img" aria-label="">${disc(45, `fill="none" stroke="hsl(220,8%,50%)" stroke-width="${side < COIN_LARGE_FROM ? 5 : 3}" stroke-dasharray="8.5 5.64"`)}</svg>`;
};

/** THE COUNT of the two recipes, from the lists: the rim (the coin's ring), the robot and both, as a row shows them and large. */
export const personLooks = (): { rim: { row: CoinCount; large: CoinCount }; robot: { row: CoinCount; large: CoinCount }; both: { row: CoinCount; large: CoinCount } } => {
    const rim = {
        row: COIN_METALS.length * rows(COIN_BANDS) * rows(COIN_BLANKS) * rows(COIN_EDGES),
        large: COIN_METALS.length * COIN_BANDS.length * COIN_BLANKS.length * COIN_EDGES.length,
    };
    const colours = ROBOT_FIELDS.length * ROBOT_PAINTS.length;
    const robot = {
        row: colours * rows(ROBOT_BODIES) * rows(ROBOT_FACES) * rows(ROBOT_EYES) * rows(ROBOT_MOUTHS) * rows(ROBOT_ACCESSORIES) * rows(ROBOT_TURNS),
        large: colours * ROBOT_BODIES.length * ROBOT_FACES.length * ROBOT_EYES.length * ROBOT_MOUTHS.length * ROBOT_ACCESSORIES.length * ROBOT_TURNS.length,
    };
    return {
        rim: { row: counted(rim.row), large: counted(rim.large) },
        robot: { row: counted(robot.row), large: counted(robot.large) },
        both: { row: counted(rim.row * robot.row), large: counted(rim.large * robot.large) },
    };
};
