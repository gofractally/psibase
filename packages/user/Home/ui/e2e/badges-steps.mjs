// THE APPS' BADGES, WALKED AS A PERSON MEETS THEM (src/badges.ts, src/alerts-panel.ts, src/badge-core.ts): the count
// on an app's icon, the bell by the account's name with the number of notices not seen, the list the bell opens
// ("Alerts"), and what a press on one of its rows does. The steps are given the page by their runner (`t`): the
// dummy-hooks page (badges-mock.mjs). What the sample says (which app counts what, which notices, the chain's time) is
// the runner's, handed in as `t.sample`: nothing of it is read from the page.
//
// A CONTROL IS PRESSED ONLY WHERE A PERSON CAN SEE IT: `pressOn` and `seen` (launcher-steps.mjs) find it whole in the
// window, at rest, with nothing over it, and press it there with the pointer. What is drawn is READ AS IT IS DRAWN:
// the things that have a box, in the order they stand in, with the colours the browser says they have.
//
// THE PRESSES OF HOME'S OWN ARE COUNTED (`t.pressed`), and so are the questions put to the person (`t.asked()`): the
// way from the home screen to a notice's place is the bell and the row, and nothing is asked on it.
//
// A NODE THAT TELLS THE PAGE OF NO BLOCK (`notLive`, `startsNotLive`): what Home shows is brought up to date at a
// moment only (the list opened, an app opened), the fuel's line under the account loses its green, and the list's
// title carries the same line. What the page read and asked for it is the page's own note (`t.badges()`: `headRead`,
// `asked`): how many times the node's head was read, and each `badge` that was asked.
//
// WHAT `t` IS (beside the page, the engine, `check`, `errors`, `names` and `picture`, as launcher-steps.mjs has them):
//   narrow, scheme   the window is a phone's; the device's scheme ("light" or "dark")
//   sample           { counts, folder, inside, none, unseen, rows, opened, closed, arrivals, held, counted }: below
//   me, meAgain, other   who is signed in, the same account in the spelling of its number, and another account
//   badges()         what the page notes of the badges: { asked: [{ app, as }], counts, unseen, refused, kept }
//   state()          what the page holds of the open apps: { front, frames, ... }
//   sentTo(app)      the place inside the app that its page was sent to ("": none)
//   homeShown()      the home screen is what the stage shows
//   goHome()         the person goes back to the home screen from an app's page (their press)
//   again(account)   the page is loaded anew, signed in as `account` (nothing else of the device is changed)
//   asked()          how many questions are put to the person (a sheet of Home's that is up, a dialog, another window)
//   effects()        what the page did that is not drawing, as one text: what was sent, kept and asked of the apps
//   world            the apps and the chain, played by the runner (nobody's press in Home):
//                      notice()  the next app in its turn says one more notice, in a block a little later
//                      count()   the counted app says its next count
//                      block()   ten minutes of blocks with nothing said
//                      read()    the app of the newest notice says it no longer, and counts one less
//                      asks()    an app's page asks to act in the background: a question of Home's own comes up
//                      ends()    that page gives up: the question is over
//                      acts()    an app submits in the background: Home posts a notice of its own under the bar
//                      add(app)  the person adds an app in the store, and is back at the home screen
//                      network() Home's own host says it is not connected any more (the node tells the page of no
//                                block), or, said again, that it is connected again
import { icon, pressOn, seen } from "./launcher-steps.mjs";

const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const BELL = "#alerts";
const PANEL = "#panel-alerts";
const rowOf = (app, id) => `${PANEL} [data-alert-app="${app}"][data-alert-id="${id}"]`;
const CLEAR = "rgba(0, 0, 0, 0)";

/** A colour as the browser says it (`rgb(...)`, `rgba(...)`, `color(srgb ...)`): its three parts 0 to 255, how light it is 0 to 1, and whether it is drawn. */
const colourOf = (colour) => {
    const parts = (colour.match(/-?[\d.]+(?:e-?\d+)?/g) ?? []).map(Number);
    const unit = colour.startsWith("color(");
    const [r, g, b] = parts.slice(0, 3).map((part) => (unit ? part * 255 : part));
    const a = parts[3] ?? 1;
    return { r, g, b, light: (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255, drawn: parts.length >= 3 && a > 0.9, there: parts.length >= 3 && a > 0.02 };
};
/** How far apart two colours are for an eye, as the web's own rule for text counts it (1 to 21). */
const contrast = (one, other) => {
    const lum = ({ r, g, b }) => {
        const [x, y, z] = [r, g, b].map((part) => (part / 255 <= 0.03928 ? part / 255 / 12.92 : ((part / 255 + 0.055) / 1.055) ** 2.4));
        return 0.2126 * x + 0.7152 * y + 0.0722 * z;
    };
    const [hi, lo] = [lum(one), lum(other)].sort((a, b) => b - a);
    return (hi + 0.05) / (lo + 0.05);
};
const isRed = ({ r, g, b, drawn }) => drawn && r >= 180 && g <= 90 && b <= 90;
const round = (box) => (box ? `${Math.round(box.left)}..${Math.round(box.right)} x ${Math.round(box.top)}..${Math.round(box.bottom)}` : "none");
const inside = (inner, outer, slack = 1) => inner.left >= outer.left - slack && inner.top >= outer.top - slack && inner.right <= outer.right + slack && inner.bottom <= outer.bottom + slack;
const apart = (a, b) => a.right <= b.left || b.right <= a.left || a.bottom <= b.top || b.bottom <= a.top;

/** What is asked of the page comes to be so (two seconds at the most: the page answers a press within a frame or two, and a panel slides for a fifth of a second): whether it did. */
const until = (page, test, arg) =>
    page.waitForFunction(test, arg, { timeout: 2000 }).then(
        () => true,
        () => false,
    );
/** What the runner is asked comes to be so (asked again until it is, two seconds at the most): whether it did. */
const comes = async (ask) => {
    for (const end = Date.now() + 2000; ; ) {
        if (await ask()) return true;
        if (Date.now() > end) return false;
        await new Promise((next) => setTimeout(next, 30));
    }
};
/** A press of Home's own, on something in sight: counted. */
const press = async (t, selector, what) => {
    const did = await pressOn(t, selector, what);
    if (did) t.pressed++;
    return did;
};
/** The pointer is put where nothing that is read is under it (just under the bar, at the window's left): what is drawn is read without a hover. */
const pointerAway = async (t) => {
    const bar = await t.page.evaluate(() => document.getElementById("top").getBoundingClientRect().bottom);
    await t.page.mouse.move(3, bar + 3);
};

// ---------------------------------------------------------------------------------------------------------
// What is read of the page (reading is not pressing). The readers are handed on (`export`): the walk of Home's own
// page on a chain reads the same things the same way.
// ---------------------------------------------------------------------------------------------------------
/** The icons under `root` as they are drawn (`cells`: what an icon stands in there; the copy of one that is carried stands in none of the screens'): for each its count (null: none is drawn), and where the count, the icon's picture, its "Remove" and its cell are. */
export const iconsNow = (t, root = "#track", cells = ".slot") =>
    t.page.evaluate(([root, cells]) => {
        const box = (node) => {
            const b = node.getBoundingClientRect();
            return { left: b.left, top: b.top, right: b.right, bottom: b.bottom, width: b.width, height: b.height };
        };
        const drawn = (node) => {
            if (!node) return false;
            const b = node.getBoundingClientRect();
            const style = getComputedStyle(node);
            return b.width > 0 && b.height > 0 && style.visibility !== "hidden" && style.display !== "none";
        };
        const view = (document.querySelector(root === "#track" ? "#pager" : root) ?? document.body).getBoundingClientRect();
        return [...document.querySelectorAll(`${root} ${cells}`)].map((slot) => {
            const count = slot.querySelector(".launch .count");
            const has = drawn(count);
            const picture = slot.querySelector(".launch > .mark, .launch > .tile");
            const remove = slot.querySelector(".badge");
            const cell = box(slot);
            return {
                key: slot.dataset.key ?? slot.querySelector(".launch")?.dataset.key,
                count: has ? count.textContent : null,
                at: has ? box(count) : null,
                picture: box(picture),
                cell,
                remove: drawn(remove) ? box(remove) : null,
                ground: has ? getComputedStyle(count).backgroundColor : "",
                ink: has ? getComputedStyle(count).color : "",
                inFront: cell.left >= view.left - 0.5 && cell.right <= view.right + 0.5,
            };
        });
    }, [root, cells]);
/** The counts of the icons on the screen in front, by key (null: the icon has none). */
const countsOf = (icons) => Object.fromEntries(icons.filter((one) => one.inFront).map((one) => [one.key, one.count]));
const saysCounts = (t, counts) => Object.entries(counts).map(([key, count]) => `${t.names[key] ?? key} ${count ?? "none"}`).join(", ");

/** The bell as it is drawn in the bar; null: the bar has none. */
export const bellNow = (t) =>
    t.page.evaluate(() => {
        const bell = document.getElementById("alerts");
        if (!bell) return null;
        const box = (node) => {
            const b = node.getBoundingClientRect();
            return { left: b.left, top: b.top, right: b.right, bottom: b.bottom, width: b.width, height: b.height };
        };
        const glyph = bell.querySelector(".bell");
        const count = bell.querySelector(".count");
        const has = Boolean(count) && count.getBoundingClientRect().width > 0 && getComputedStyle(count).display !== "none" && getComputedStyle(count).visibility !== "hidden";
        const shape = glyph ? getComputedStyle(glyph) : null;
        return {
            tag: bell.tagName,
            box: box(bell),
            me: box(document.getElementById("me")),
            bar: box(document.getElementById("top")),
            barGround: getComputedStyle(document.getElementById("top")).backgroundColor,
            wide: innerWidth,
            label: bell.getAttribute("aria-label"),
            expanded: bell.getAttribute("aria-expanded"),
            count: has ? count.textContent : null,
            countBox: has ? box(count) : null,
            countGround: has ? getComputedStyle(count).backgroundColor : "",
            countInk: has ? getComputedStyle(count).color : "",
            glyph: glyph ? { box: box(glyph), ink: shape.backgroundColor, mask: [shape.maskImage, shape.webkitMaskImage].find((mask) => mask && mask !== "none") ?? "none" } : null,
        };
    });

/** The list as it is drawn now: its place, its head, and each row with what it says and where. */
export const listNow = async (t) => {
    await pointerAway(t);
    return t.page.evaluate(() => {
        const panel = document.getElementById("panel-alerts");
        const box = (node) => {
            const b = node.getBoundingClientRect();
            return { left: b.left, top: b.top, right: b.right, bottom: b.bottom, width: b.width, height: b.height };
        };
        const drawn = (node) => {
            const b = node.getBoundingClientRect();
            const style = getComputedStyle(node);
            return b.width > 0 && b.height > 0 && style.visibility !== "hidden" && style.display !== "none";
        };
        const style = getComputedStyle(panel);
        const kids = [...panel.children].filter(drawn);
        const rows = kids
            .filter((node) => node.hasAttribute("data-alert-app"))
            .map((row) => {
                const part = (cls) => row.querySelector(cls);
                const text = (cls) => part(cls)?.textContent ?? null;
                const partBox = (cls) => (part(cls) ? box(part(cls)) : null);
                const mark = row.querySelector(".mark");
                return {
                    app: row.getAttribute("data-alert-app"),
                    id: row.getAttribute("data-alert-id"),
                    tag: row.tagName,
                    name: text(".alert-app"),
                    ago: text(".alert-ago"),
                    title: text(".alert-title"),
                    text: text(".alert-text"),
                    mark: mark ? { letter: mark.textContent, box: box(mark), first: row.firstElementChild === mark } : null,
                    box: box(row),
                    from: partBox(".alert-from"),
                    titleBox: partBox(".alert-title"),
                    textBox: partBox(".alert-text"),
                    titleLine: part(".alert-title") ? parseFloat(getComputedStyle(part(".alert-title")).lineHeight) : 0,
                    ground: getComputedStyle(row).backgroundColor,
                    ink: part(".alert-title") ? getComputedStyle(part(".alert-title")).color : "",
                    marked: row.classList.contains("new"),
                    // (The elements inside the app's two lines: there are none, where its words are put in as text.)
                    within: (part(".alert-title")?.childElementCount ?? 0) + (part(".alert-text")?.childElementCount ?? 0),
                };
            });
        return {
            open: panel.classList.contains("open") && style.visibility !== "hidden",
            box: box(panel),
            bar: box(document.getElementById("top")),
            wide: innerWidth,
            tall: innerHeight,
            ground: style.backgroundColor,
            first: kids[0] ? { tag: kids[0].tagName, text: kids[0].textContent } : null,
            lines: kids.map((node) => (node.textContent ?? "").replace(/\s+/g, " ").trim()),
            rows,
            sideways: panel.scrollWidth - panel.clientWidth,
            planted: Boolean(document.getElementById("planted")),
            title: document.title,
        };
    });
};
const lineOf = (row) => [row.app, row.id, row.ago];
const tinted = (list) => list.rows.filter((row) => row.marked && colourOf(row.ground).there && row.ground !== CLEAR);
const saysRows = (t, rows) => rows.map((row) => `${row.name ?? t.names[row.app] ?? row.app} ${row.ago}`).join(", ");

/** The list has come to rest open (it slides down and comes into view): asked of the browser's own style. */
export const atRest = (t) =>
    until(t.page, () => {
        const panel = document.getElementById("panel-alerts");
        const style = getComputedStyle(panel);
        return panel.classList.contains("open") && style.opacity === "1" && style.visibility === "visible" && (style.transform === "none" || style.transform === "matrix(1, 0, 0, 1, 0, 0)");
    });
export const isOpen = (t) => t.page.evaluate(() => document.getElementById("panel-alerts").classList.contains("open"));
export const putAway = (t) => until(t.page, () => !document.getElementById("panel-alerts").classList.contains("open"));
/** The bell is pressed and its list has come down: what it shows. Null: it did not come down. */
const openList = async (t) => {
    if (!(await press(t, BELL, "the bell"))) return null;
    return (await atRest(t)) ? listNow(t) : null;
};
/** The list says these rows (each [app, id, ago]) and no others, in this order: waited for, then read. */
const listSays = async (t, lines) => {
    await comes(async () => same((await listNow(t)).rows.map(lineOf), lines));
    return listNow(t);
};
const bellSays = async (t, count) => {
    await comes(async () => (await bellNow(t))?.count === count);
    return bellNow(t);
};
const iconSays = async (t, key, count) => {
    await comes(async () => countsOf(await iconsNow(t))[key] === count);
    return countsOf(await iconsNow(t))[key];
};

/** The fuel's lines that are drawn in the bar (under the account's name; on a phone under its picture): whether each is without its green, its tip, the colour of its filled part, and where it and that part are. */
export const fuelLines = (t) =>
    t.page.evaluate(() => {
        const box = (node) => {
            const b = node.getBoundingClientRect();
            return { left: b.left, top: b.top, right: b.right, bottom: b.bottom, width: b.width, height: b.height };
        };
        return [...document.querySelectorAll("#me .fuel")]
            .filter((line) => line.getClientRects().length > 0)
            .map((line) => ({ off: line.classList.contains("off"), tip: line.title, ink: getComputedStyle(line.querySelector("i")).backgroundColor, box: box(line), filled: box(line.querySelector("i")) }));
    });
/** The line under the title of the list of alerts, as it is drawn; null: the title has none. */
export const titleLine = (t) =>
    t.page.evaluate(() => {
        const head = document.querySelector("#panel-alerts .alerts-head");
        const line = head?.querySelector(".fuel");
        if (!head || !line || line.getClientRects().length === 0) return null;
        const box = (node) => {
            const b = node.getBoundingClientRect();
            return { left: b.left, top: b.top, right: b.right, bottom: b.bottom, width: b.width, height: b.height };
        };
        // (The title's own word, as it is drawn: the text before the line.)
        const word = document.createRange();
        word.selectNodeContents(line.previousSibling);
        return { off: line.classList.contains("off"), tip: line.title, label: line.getAttribute("aria-label"), role: line.getAttribute("role"), ink: getComputedStyle(line.querySelector("i")).backgroundColor, box: box(line), filled: box(line.querySelector("i")), head: box(head), word: box(word), wordSays: line.previousSibling.textContent };
    });
/** The page has drawn what it had to draw (two frames). */
const drawn = (t) => t.page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
/** How many times each app was asked `badge`, of the asks from `from` on; and whether each was asked as the account signed in. */
const askedSince = (t, noted, from) => {
    const asks = noted.asked.slice(from);
    const times = {};
    for (const one of asks) times[one.app] = (times[one.app] ?? 0) + 1;
    return { times, mine: asks.every((one) => t.sameAccount(one.as, t.me)) };
};
const eachOnce = (t, since, times = 1) => same(Object.keys(since.times).sort(), [...t.sample.apps].sort()) && Object.values(since.times).every((n) => n === times) && since.mine;
const saysTimes = (since) => {
    const counts = Object.values(since.times);
    return counts.length ? `${counts.length} apps, ${Math.min(...counts)} to ${Math.max(...counts)} times each` : "nobody was asked";
};

/** A long-press with the mouse on something in sight: down, and held until the icons can be arranged. The button stays DOWN. */
const holdDown = async (t, selector, what) => {
    const at = await seen(t, selector, what);
    if (!at) return null;
    await t.page.mouse.move(at.x, at.y);
    await t.page.mouse.down();
    const edit = await until(t.page, () => document.getElementById("launcher").dataset.mode === "edit");
    return { ...at, edit };
};

// ---------------------------------------------------------------------------------------------------------
// THE WALK, at a wide window and on a phone, in light and in dark: the same steps (`t.narrow` and `t.scheme` say what
// is looked for where the two differ). It starts at the sample as a device meets it for the first time: nothing seen.
// ---------------------------------------------------------------------------------------------------------
export async function walk(t) {
    const { page, check, sample: s } = t;
    const name = (app) => t.names[app];
    t.pressed = 0;

    // ---- THE HOME SCREEN: the count on each icon ----
    let icons = await iconsNow(t);
    let counts = countsOf(icons);
    const own = Object.fromEntries(Object.entries(s.counts).filter(([, count]) => !count.endsWith("+")));
    const most = Object.fromEntries(Object.entries(s.counts).filter(([, count]) => count.endsWith("+")));
    const got = (keys) => Object.fromEntries(keys.map((key) => [key, counts[key]]));
    check(same(got(Object.keys(own)), own), `an icon carries the count its app says: ${saysCounts(t, own)} (${saysCounts(t, got(Object.keys(own)))})`);
    check(same(got(Object.keys(most)), most), `a count above 999 is written "999+": ${saysCounts(t, most)} (${saysCounts(t, got(Object.keys(most)))})`);
    check(s.none.every((key) => key in counts && counts[key] === null), `an icon whose app says no count, a count of none, or what is no badge carries nothing: ${s.none.map(name).join(", ")} (${saysCounts(t, got(s.none))})`);
    check(counts[s.folder.key] === s.folder.count, `a folder carries the sum of its apps' counts: ${name(s.folder.key)} ${s.folder.count} (${counts[s.folder.key] ?? "none"})`);
    const counted = icons.filter((one) => one.inFront && one.at);
    const corner = (one, grown = 1) => one.at.right > one.picture.right && one.at.right <= one.picture.right + 12 * grown && one.at.left < one.picture.right && one.at.left > one.picture.left && one.at.top <= one.picture.top + 2 && one.at.bottom > one.picture.top && one.at.bottom < one.picture.top + one.picture.height / 2;
    const short = counted.find((one) => one.count.length === 1);
    const long = counted.find((one) => one.count.endsWith("+"));
    const grows = Boolean(short && long) && Math.abs(long.at.right - long.picture.right - (short.at.right - short.picture.right)) < 0.6 && long.at.width > short.at.width + 6 && Math.abs(long.at.height - short.at.height) < 0.6;
    check(counted.length > 0 && counted.every((one) => corner(one) && inside(one.at, one.cell)) && grows, `a count stands over its icon's upper right corner, whole inside the icon's own cell, and a longer one grows to the left (${counted.map((one) => `${one.key} ${round(one.at)} on ${round(one.picture)}`).join("; ")})`);
    const red = counted.map((one) => ({ ground: colourOf(one.ground), ink: colourOf(one.ink) }));
    check(red.length > 0 && red.every((one) => isRed(one.ground) && one.ink.drawn && one.ink.light > 0.95 && contrast(one.ground, one.ink) >= 4.5), `in ${t.scheme} a count is white on red, and can be read (${counted[0]?.ground} under ${counted[0]?.ink}, ${red[0] ? contrast(red[0].ground, red[0].ink).toFixed(1) : "?"} to 1)`);
    await t.picture("home");

    // ---- inside the folder each app carries its own ----
    if (await press(t, icon(s.folder.key), `${name(s.folder.key)}, the folder`)) {
        await seen(t, "#folder-panel", "the open folder");
        await until(page, () => document.getElementById("folder-panel").getAnimations().length === 0);
        const within = Object.fromEntries((await iconsNow(t, "#folder-grid")).map((one) => [one.key, one.count]));
        check(same(within, s.inside), `in the open folder each app carries its own count: ${saysCounts(t, s.inside)} (${saysCounts(t, within)})`);
        await t.picture("folder");
        await page.keyboard.press("Escape");
        await until(page, () => document.getElementById("folder").hidden);
    }

    // ---- while the icons wiggle, and while one is carried (a wide window: a mouse) ----
    if (!t.narrow) {
        const [held, carried] = [s.none[0], Object.keys(own)[0]];
        let down = await holdDown(t, icon(held), `${name(held)}'s icon`);
        if (down) {
            await page.mouse.up();
            icons = await iconsNow(t);
            const wiggling = icons.filter((one) => one.inFront && one.at);
            check(down.edit && same(countsOf(icons), counts) && wiggling.every((one) => !one.remove || apart(one.at, one.remove)) && wiggling.some((one) => one.remove), `while the icons wiggle each count stays on its icon, clear of the icon's "Remove" (${wiggling.map((one) => `${one.key} ${one.count}: ${round(one.at)}${one.remove ? `, Remove ${round(one.remove)}` : ""}`).join("; ")})`);
            await t.picture("wiggle");
            down = await holdDown(t, icon(carried), `${name(carried)}'s icon, to carry it`);
            if (down) {
                await page.mouse.move(down.x + 120, down.y + 90, { steps: 12 });
                const lifted = await until(page, () => Boolean(document.querySelector(".lx-air .ghost .launch")));
                const [air] = lifted ? await iconsNow(t, ".lx-air", ".ghost") : [];
                const flies = Boolean(air?.at) && air.count === own[carried] && isRed(colourOf(air.ground)) && colourOf(air.ink).light > 0.95 && corner(air, 1.2);
                check(lifted && flies, `an icon that is carried takes its count with it, on its corner (${air?.at ? `${air.count}: ${round(air.at)} on ${round(air.picture)}, ${air.ground}` : "the copy in the air has none"})`);
                await t.picture("carried");
                await page.keyboard.press("Escape");
                await page.mouse.up();
                await until(page, () => !document.querySelector(".lx-air .ghost"));
            }
            await page.keyboard.press("Escape");
            await until(page, () => document.getElementById("launcher").dataset.mode === "normal");
        }
    }

    // ---- THE BELL, by the account's name ----
    let bell = await bellNow(t);
    const bellSeen = await seen(t, BELL, "the bell");
    check(Boolean(bell && bellSeen) && bell.tag === "BUTTON" && bell.box.right <= bell.me.left + 0.5 && bell.me.left - bell.box.right < 24 && Math.abs((bell.box.top + bell.box.bottom) / 2 - (bell.me.top + bell.me.bottom) / 2) < 3 && inside(bell.box, bell.bar), `the bar has a bell by the account's name, to its left, in sight (${round(bell?.box)}; the account ${round(bell?.me)})`);
    if (!bell) return;
    const shape = bell.glyph ? { ink: colourOf(bell.glyph.ink), ground: colourOf(bell.barGround) } : null;
    check(Boolean(shape) && bell.glyph.box.width >= 16 && bell.glyph.box.height >= 16 && bell.glyph.mask !== "none" && shape.ink.drawn && Math.abs(shape.ink.light - shape.ground.light) > 0.3, `the bell is a bell's shape, drawn in the bar's ink (${bell.glyph ? `${Math.round(bell.glyph.box.width)}x${Math.round(bell.glyph.box.height)}, ${bell.glyph.ink} on ${bell.barGround}, ${bell.glyph.mask === "none" ? "no shape" : "a shape"}` : "nothing is drawn in it"})`);
    check(bell.count === String(s.unseen) && bell.label === `Alerts, ${s.unseen} new` && isRed(colourOf(bell.countGround)) && colourOf(bell.countInk).light > 0.95 && Boolean(bell.countBox) && inside(bell.countBox, bell.bar) && bell.countBox.right <= bell.wide, `the bell carries how many notices were not seen on this device, white on red, and says so to who cannot see it: ${s.unseen} (${bell.count ?? "no number"}, "${bell.label}", ${round(bell.countBox)})`);
    if (t.narrow) check(bell.box.width >= 36 && bell.box.height >= 36 && bell.me.right <= bell.wide + 0.5 && bell.box.left >= 0, `on a phone the bell is large enough for a thumb and nothing of the bar runs past the window (${Math.round(bell.box.width)}x${Math.round(bell.box.height)}; the account to ${Math.round(bell.me.right)} of ${bell.wide})`);

    // ---- THE LIST: what it shows the first time it is opened ----
    let list = await openList(t);
    if (t.narrow) check(Boolean(list) && list.open && Math.abs(list.box.top - list.bar.bottom) < 1.5 && list.box.left < 0.5 && list.box.right > list.wide - 0.5 && list.box.bottom <= list.tall, `on a phone the bell drops the list down from under the bar, as wide as the window (${list ? `${Math.round(list.box.left)}..${Math.round(list.box.right)} of ${list.wide}, ${Math.round(list.box.top)} under ${Math.round(list.bar.bottom)}` : "none"})`);
    else check(Boolean(list) && list.open && list.box.top >= list.bar.bottom - 1 && list.box.top <= list.bar.bottom + 12 && list.box.right <= list.wide && list.box.right > list.wide - 40 && list.box.width <= 420 && list.box.left <= bell.box.left && list.box.bottom <= list.tall, `the bell drops the list down from under the bar, at the window's right, under the bell (${list ? `${round(list.box)} of ${list.wide}, under ${Math.round(list.bar.bottom)}` : "none"})`);
    if (!list) return;
    await t.picture("alerts");
    check(list.first?.tag === "H2" && list.first.text === "Alerts" && list.rows.every((row) => row.box.top >= list.box.top), `the list is headed "Alerts" (${list.first ? `${list.first.tag} "${list.first.text}"` : "nothing"})`);
    const order = list.rows.every((row, n) => n === 0 || row.box.top >= list.rows[n - 1].box.bottom - 0.5);
    check(same(list.rows.map((row) => [row.app, row.id]), s.rows.map((row) => [row.app, row.id])) && order, `it lists what the apps tell now and nothing else, the newest first across the apps: ${s.rows.map((row) => name(row.app)).join(", ")} (${list.rows.map((row) => `${row.app} ${row.id}`).join(", ")})`);
    check(same(list.rows.map((row) => row.ago), s.rows.map((row) => row.ago)), `each row says how long ago its notice is, by the chain's time: ${s.rows.map((row) => row.ago).join(", ")} (${list.rows.map((row) => row.ago).join(", ")})`);
    const drawnAs = list.rows.every((row) => row.tag === "BUTTON" && row.mark?.first && row.mark.letter === name(row.app).charAt(0) && row.name === name(row.app) && row.mark.box.right <= row.from.left && row.from.bottom <= row.titleBox.top + 0.5 && row.titleBox.bottom <= row.textBox.top + 0.5 && inside(row.textBox, row.box));
    check(drawnAs && same(list.rows.map((row) => [row.title, row.text]), s.rows.map((row) => [row.title, row.text])), `a row is one press: its app's mark and listed name as Home draws them, and under them the notice's title and its text (${list.rows.map((row) => `${row.mark?.letter ?? "?"} ${row.name}: ${row.title} / ${row.text}`).join("; ")})`);
    bell = await bellNow(t);
    check(Boolean(bell) && bell.count === null && bell.label === "Alerts" && bell.expanded === "true" && Boolean(bell.glyph) && bell.glyph.box.width >= 16, `opening the list is seeing: the number by the bell is gone, and the bell stays (${bell?.count ?? "no number"}, "${bell?.label}")`);
    const ground = colourOf(list.ground);
    check(tinted(list).length === s.rows.length && list.rows.every((row) => row.ground !== list.ground), `what was not seen until now is tinted while the list stays open: every row (${tinted(list).length} of ${list.rows.length}; ${list.rows[0]?.ground} on ${list.ground})`);
    const ink = colourOf(list.rows[0]?.ink ?? "");
    check(t.scheme === "dark" ? ground.light < 0.3 && ink.light > 0.65 : ground.light > 0.7 && ink.light < 0.35, `in ${t.scheme} the list's ground is ${t.scheme} and its words stand out (${ground.light.toFixed(2)}, ${ink.light.toFixed(2)})`);

    // ---- put away, and opened again: seen stays seen, and nothing left the list ----
    const beside = list.box.left > 120 ? { x: list.box.left - 60, y: list.box.top + 160 } : { x: list.wide / 2, y: Math.min(list.box.bottom + 60, list.tall - 80) };
    await page.mouse.click(beside.x, beside.y);
    t.pressed++;
    check((await putAway(t)) && (await t.homeShown()) && (await t.state()).front === null, `a press beside the list puts it away, and presses nothing under it (at ${Math.round(beside.x)},${Math.round(beside.y)})`);
    list = await openList(t);
    if (!list) return;
    check(same(list.rows.map(lineOf), s.rows.map((row) => [row.app, row.id, row.ago])) && tinted(list).length === 0, `opened again, the list has the same rows (seeing takes nothing off it), and none is tinted (${saysRows(t, list.rows)}; ${tinted(list).length} tinted)`);
    await press(t, BELL, "the bell, to put its list away");
    check(await putAway(t), "the bell puts its own list away");

    // ---- loaded again: what was seen is kept on this device ----
    await t.again(t.me);
    bell = await bellNow(t);
    const kept = (await t.badges()).kept;
    check(Boolean(bell) && bell.count === null && bell.label === "Alerts", `after the page is loaded again the bell has no number: what was seen is kept on this device (${bell?.count ?? "no number"}; kept ${kept})`);

    // ---- a notice arrives: not seen; its app counts one more ----
    const [first, second, markup, longest] = s.arrivals;
    await t.world.notice();
    bell = await bellSays(t, "1");
    check(bell?.count === "1" && bell.label === "Alerts, 1 new", `a notice that comes after that is not seen yet: the bell says 1 (${bell?.count ?? "no number"}, "${bell?.label}")`);
    const more = await iconSays(t, first.app, first.count);
    check(more === first.count, `and its app's icon counts one more: ${name(first.app)} ${first.count} (${more ?? "none"})`);
    list = await openList(t);
    if (!list) return;
    list = await listSays(t, s.opened);
    check(same(list.rows.map(lineOf), s.opened), `the list counts how long ago against the chain's time as it is when the list is opened: after a block 45 seconds later, ${s.opened.map((row) => row[2]).join(", ")} (${list.rows.map((row) => row.ago).join(", ")})`);
    check(same(tinted(list).map((row) => [row.app, row.id]), [s.opened[0].slice(0, 2)]) && list.rows[0].title === first.title, `opened again, only what came since is tinted: the first row, ${name(first.app)}'s "${first.title}" (${tinted(list).map((row) => `${row.app} ${row.id}`).join(", ") || "none"})`);

    // ---- while the list is open: a notice comes; an app's words are text; the longest lines; a notice held back ----
    await t.world.notice();
    await comes(async () => (await listNow(t)).rows[0]?.app === second.app && (await listNow(t)).rows.length === s.opened.length + 1);
    list = await listNow(t);
    bell = await bellNow(t);
    check(list.rows.length === s.opened.length + 1 && list.rows[0].app === second.app && list.rows[0].title === second.title && list.rows[0].marked && tinted(list).length === 2 && bell?.count === null, `a notice that comes while the list is open is listed first and tinted, and the bell stays without a number: "${second.title}" of ${name(second.app)} (${list.rows[0]?.app} "${list.rows[0]?.title}", ${tinted(list).length} tinted, the bell ${bell?.count ?? "no number"})`);
    const titleWas = list.title;
    await t.world.notice();
    await t.world.notice();
    await comes(async () => (await listNow(t)).rows[0]?.app === longest.app);
    list = await listNow(t);
    const said = list.rows.find((row) => row.app === markup.app);
    check(Boolean(said) && said.title === markup.title && said.text === markup.text && said.within === 0 && !list.planted && list.title === titleWas && list.rows.every((row) => row.within === 0), `an app's words are put in the list as text, never as markup: the row of ${name(markup.app)} says its tags as they were written (${said ? `"${said.title}" / "${said.text}", ${said.within} elements` : "no such row"}${list.planted ? ", and what it planted is in the page" : ""})`);
    const far = list.rows.find((row) => row.app === longest.app);
    check(Boolean(far) && far.title === longest.title && far.text === longest.text && inside(far.titleBox, far.box) && inside(far.textBox, far.box) && inside(far.box, list.box) && far.titleBox.height > far.titleLine * 1.6 && list.sideways <= 0, `the longest lines an app can say (80 characters each) are wrapped inside their row: nothing is cut, nothing runs past the list (${far ? `title ${round(far.titleBox)} in ${round(far.box)}, ${Math.round(far.titleBox.height / far.titleLine)} lines` : "no such row"}; the list is ${list.sideways}px wider than it shows)`);
    await t.picture("alerts-more");
    const heldBefore = list.rows.some((row) => row.app === s.held.app);
    await t.world.block();
    list = await listSays(t, s.later);
    check(!heldBefore && list.rows[0]?.app === s.held.app && list.rows[0].title === s.held.title && list.rows[0].marked, `a notice stamped later than the chain's time is held back until a block has reached it: ${name(s.held.app)}'s "${s.held.title}" comes after ten minutes of blocks (${heldBefore ? "it was listed before" : `first now: ${list.rows[0]?.app} "${list.rows[0]?.title}"`})`);
    check(same(list.rows.map(lineOf), s.later), `and with it every row says its age by the chain's time now: ${s.later.map((row) => row[2]).join(", ")} (${list.rows.map((row) => row.ago).join(", ")})`);

    // ---- a row leaves when its app says the notice no longer ----
    await t.world.read();
    list = await listSays(t, s.later.slice(1));
    check(same(list.rows.map(lineOf), s.later.slice(1)), `a row leaves when its app says the notice no longer: ${name(s.held.app)}'s is gone, the others stay (${saysRows(t, list.rows)})`);

    // ---- A PRESS ON A ROW: its app in front, at the notice's place; the list put away; nothing else ----
    const [here, there] = s.pressed;
    const was = { effects: await t.effects(), rows: list.rows.map(lineOf), asked: await t.asked(), open: (await t.state()).frames };
    if (await press(t, rowOf(here.app, here.id), `${name(here.app)}'s row "${here.title}"`)) {
        await comes(async () => (await t.state()).front === here.app);
        check((await putAway(t)) && (await t.state()).front === here.app && (await t.sentTo(here.app)) === here.place, `a press on a row brings its app to the front at the notice's place, and the list is put away: ${name(here.app)} at ${here.place} (${(await t.state()).front} at "${await t.sentTo(here.app)}")`);
        await t.picture("at-the-place");
        await t.goHome();
        const still = countsOf(await iconsNow(t))[here.app];
        const from = t.pressed;
        list = await openList(t);
        if (!list) return;
        const questions = (await t.asked()) - was.asked;
        check(same(list.rows.map(lineOf), was.rows) && (await t.effects()) === was.effects && questions === 0 && still === first.count, `the press did nothing else: the row is still listed, its app counts what it did, no app was asked anything, nothing was sent or kept, and the person was asked nothing (${list.rows.length} rows, ${name(here.app)} ${still ?? "none"}; ${questions} questions; ${await t.effects()})`);
        if (await press(t, rowOf(there.app, there.id), `${name(there.app)}'s row "${there.title}"`)) {
            await comes(async () => (await t.state()).front === there.app);
            check((await putAway(t)) && (await t.state()).front === there.app && (await t.sentTo(there.app)) === there.place && !was.open.includes(there.app) && t.pressed - from === 2, `an app that was not open is opened at the notice's place, two presses from the home screen (the bell, the row): ${name(there.app)} at ${there.place} (${(await t.state()).front} at "${await t.sentTo(there.app)}"; ${t.pressed - from} presses; open before: ${was.open.join(", ")})`);
            await t.goHome();
        }
    }

    // ---- the folder's count follows its apps; a count that changes ----
    const sum = await iconSays(t, s.folder.key, s.folder.later);
    check(sum === s.folder.later, `a folder's count follows its apps: ${name(s.folder.key)} ${s.folder.later} once ${name(second.app)} says one more (${sum ?? "none"})`);
    const turns = [];
    for (const count of s.counted.says) {
        await t.world.count();
        turns.push(await iconSays(t, s.counted.app, count));
    }
    check(same(turns, s.counted.says), `an icon's count is its app's as soon as the app says another: ${name(s.counted.app)} ${s.counted.says.map((count) => count ?? "none").join(", ")} (${turns.map((count) => count ?? "none").join(", ")})`);

    // ---- THE LIST GIVES WAY to what Home itself must show: a question of its own, and a notice of its own ----
    if (await openList(t)) {
        await t.world.asks();
        const gone = await putAway(t);
        const sheet = await seen(t, "#bg-ask", "Home's own question");
        check(gone && Boolean(sheet), "when a question of Home's own comes up, the list puts itself away");
        await t.world.ends();
        await until(page, () => !document.getElementById("bg-ask"));
    }
    if (await openList(t)) {
        await t.world.acts();
        const gone = await putAway(t);
        const posted = await seen(t, "#bg-notices .bg-notice", "Home's own notice", false);
        check(gone && Boolean(posted), "when Home posts a notice of its own under the bar, the list puts itself away and the notice is in sight");
        await t.picture("home-notice");
        // (The person puts Home's notice away: it hangs over what is under the bar.)
        if (posted) await press(t, "#bg-notices .ask-x", "the close of Home's notice");
        await until(page, () => !document.querySelector("#bg-notices .bg-notice"));
    }

    // ---- an app that is added is asked once; nobody is asked twice ----
    const askedBefore = (await t.badges()).asked;
    await t.world.add(s.added);
    await comes(async () => (await t.badges()).asked.length > askedBefore.length);
    const asked = (await t.badges()).asked;
    const since = asked.slice(askedBefore.length).map((one) => one.app);
    check(same(since, [s.added]), `an app that is added is asked for its badge, once, and no other app is asked again (${since.join(", ") || "nobody was asked"})`);
    const apps = asked.map((one) => one.app);
    const once = same([...apps].sort(), [...s.apps, s.added].sort());
    check(once && asked.every((one) => t.sameAccount(one.as, t.me)), `after all of that every app of the person's was asked once, as the account that is signed in: no second ask, whatever came (${apps.length} asks for ${new Set(apps).size} apps)`);

    // ---- another account on this device; and the same account in another spelling ----
    await t.again(t.other);
    bell = await bellNow(t);
    check(bell?.count === String(s.unseen), `another account on this device has seen nothing: its bell says ${s.unseen} (${bell?.count ?? "no number"})`);
    await t.again(t.meAgain);
    bell = await bellNow(t);
    check(Boolean(bell) && bell.count === null, `the first account again, in the spelling of its number, has seen it all: no number by the bell (${bell?.count ?? "no number"})`);
    check(t.errors.length === 0, `no error in the page, and nothing asked of anywhere ${t.errors.join(" | ")}`);
    console.log(`     (${t.pressed} presses of Home's own in this part; the one question put to the person was the one the runner had an app ask)`);
}

/** NOBODY IS SIGNED IN: no bell, and no app is asked anything. */
export async function signedOut(t) {
    const bell = await bellNow(t);
    const call = await seen(t, "#me", "the call to sign in");
    const says = await t.page.evaluate(() => document.getElementById("me")?.textContent ?? "");
    t.check(bell === null && Boolean(call) && says === "Sign in", `with nobody signed in the bar has no bell: where the account would be it says "Sign in" (${bell ? "a bell" : "no bell"}, "${says}")`);
    const noted = await t.badges();
    t.check(noted.asked.length === 0 && Object.keys(noted.counts).length === 0, `and no app is asked anything (${noted.asked.length} asks)`);
    await t.picture("signed-out");
}

/** NO APP SAYS A BADGE: no count on any icon, a bell with no number, and a list that says so. */
export async function nothingSaid(t) {
    const counts = countsOf(await iconsNow(t));
    const bell = await bellNow(t);
    t.check(Object.keys(counts).length > 0 && Object.values(counts).every((count) => count === null) && Boolean(bell) && bell.count === null && bell.label === "Alerts" && Boolean(await seen(t, BELL, "the bell")), `where no app says a badge no icon has a count, and the bell is there without a number (${Object.values(counts).filter((count) => count !== null).length} counts, the bell ${bell ? (bell.count ?? "no number") : "is not there"})`);
    const list = await openList(t);
    if (!list) return;
    t.check(same(list.lines, ["Alerts", "No alerts"]) && list.rows.length === 0, `its list says "No alerts" under its head, and not a word more (${list.lines.join(" | ")})`);
    await t.picture("no-alerts");
}

// ---------------------------------------------------------------------------------------------------------
// HOW LONG AGO GOES ON BY ITSELF, the list standing open: blocks in which no app says anything make each row older by
// the chain's time, with nothing pressed in Home and no app asked. The strip's "Block" is ten minutes of such blocks.
// THE FIRST brings the one notice that was held back until then (so something is said to the page with it); THE
// SECOND BRINGS NOTHING WITH IT: only the chain's time goes on, and the rows must turn all the same.
// ---------------------------------------------------------------------------------------------------------
export async function agesAlone(t) {
    const { check, sample: s } = t;
    t.pressed = 0;
    let list = await openList(t);
    if (!list) return check(false, "the bell does not open the list");
    await t.world.block();
    list = await listSays(t, s.alone.first);
    check(same(list.rows.map(lineOf), s.alone.first), `ten minutes of blocks, the list open: the notice that was held back comes, and each row says its age by the chain's time (${saysRows(t, list.rows)})`);
    const was = { asked: (await t.badges()).asked.length, effects: await t.effects() };
    await t.world.block();
    list = await listSays(t, s.alone.second);
    check(same(list.rows.map(lineOf), s.alone.second), `ten minutes more in which no app says anything and no notice comes: each row of the open list says its new age BY ITSELF (${list.rows.map((row) => row.ago).join(", ")}; before: ${s.alone.first.map((row) => row[2]).join(", ")})`);
    const now = { asked: (await t.badges()).asked.length, effects: await t.effects() };
    check(now.asked === was.asked && same(now.effects, was.effects) && (await isOpen(t)) && t.pressed === 1, `for which no app was asked again (${now.asked - was.asked}), nothing was done anywhere, and nothing was pressed in Home but the bell that opened the list (${t.pressed} presses)`);
    await t.picture("ages-alone");
    check(t.errors.length === 0, `no error in the page, and nothing asked of anywhere ${t.errors.join(" | ")}`);
}

// ---------------------------------------------------------------------------------------------------------
// A NODE THAT TELLS THE PAGE OF NO BLOCK (it is at its limit of pages to tell, or the connection to it is lost): what
// Home shows does not change by itself any more. It is brought up to date AT A MOMENT, and at nothing else: here, the
// list opened and an app opened. The sign of it is the one Home has for "no network": the fuel's line without its
// green; the list's title carries the same line while what it lists is as of a moment.
// ---------------------------------------------------------------------------------------------------------
/** The title's line is the bar's: the same grey, the tip and the name "No network", under the title's word and as wide as it, filled from end to end. */
const isTheSign = (line, bar) =>
    Boolean(line && bar) &&
    line.off &&
    line.tip === "No network" &&
    line.label === "No network" &&
    line.role === "img" &&
    line.ink === bar.ink &&
    line.wordSays === "Alerts" &&
    inside(line.box, line.head) &&
    line.box.top >= line.word.bottom - 0.5 &&
    line.box.top <= line.word.bottom + 8 &&
    Math.abs(line.box.left - line.word.left) < 1 &&
    Math.abs(line.box.width - line.word.width) < 1.5 &&
    line.box.height >= 2 &&
    line.box.height <= 5 &&
    Math.abs(line.filled.width - line.box.width) < 0.6;
const saysLine = (line) => (line ? `${line.off ? "grey" : "green"} ${line.ink}, "${line.tip}", ${round(line.box)} under the word at ${round(line.word)}, filled ${Math.round(line.filled.width)} of ${Math.round(line.box.width)}` : "no line");

/** THE NODE COMES TO TELL THE PAGE OF NO BLOCK WHILE THE PAGE IS OPEN, and later tells it again. Starts at the sample, connected, nothing seen. */
export async function notLive(t) {
    const { page, check, sample: s } = t;
    const name = (app) => t.names[app];
    const [arrival] = s.arrivals;
    const [first, second, third] = s.counted.says;
    t.pressed = 0;
    const start = await t.badges();

    // ---- CONNECTED: the fuel's line is green and says the fuel; the list's title is the word alone ----
    const green = await fuelLines(t);
    check(green.length === 1 && !green[0].off && /^Fuel: \d+%$/.test(green[0].tip) && colourOf(green[0].ink).drawn && green[0].filled.width > 0, `connected, the account has one fuel line in the bar, in its own colour, and its tip says the fuel (${green.map((line) => `${line.off ? "grey" : "green"} ${line.ink} "${line.tip}"`).join("; ") || "none"})`);
    let list = await openList(t);
    if (!list) return check(false, "the bell does not open the list");
    check((await titleLine(t)) === null && same(list.first, { tag: "H2", text: "Alerts" }), `connected, the list's title is the word alone, with no line under it (${saysLine(await titleLine(t))})`);
    await press(t, BELL, "the bell, to put the list away");
    await putAway(t);
    let noted = await t.badges();
    check(noted.headRead === 0 && noted.asked.length === start.asked.length, `connected, opening the list read nothing of the node and asked no app a second time (${noted.headRead} reads of the head, ${noted.asked.length - start.asked.length} more asks)`);
    const before = countsOf(await iconsNow(t));

    // ---- THE NODE TELLS THE PAGE OF NO BLOCK: the one sign, and nothing else changes ----
    await t.world.network();
    await comes(async () => (await fuelLines(t))[0]?.off === true);
    const grey = await fuelLines(t);
    const [was, now] = [green[0], grey[0]];
    check(grey.length === 1 && now.off && now.tip === "No network" && now.ink !== was.ink && colourOf(now.ink).drawn, `the fuel's line loses its green, and its tip says "No network" (${now ? `${now.off ? "grey" : "green"} ${now.ink} "${now.tip}"` : "no line"}; it was ${was?.ink})`);
    check(Boolean(now && was) && same(round(now.box), round(was.box)) && Math.abs(now.filled.width - was.filled.width) < 0.6, `the line is where it was and filled as far as it was: the figure is the one last seen (${round(now?.box)}, ${Math.round(now?.filled.width ?? 0)} wide; ${round(was?.box)}, ${Math.round(was?.filled.width ?? 0)} wide)`);
    await t.picture("not-live-home");
    noted = await t.badges();
    let bell = await bellNow(t);
    check(noted.headRead === 0 && noted.asked.length === start.asked.length && same(countsOf(await iconsNow(t)), before) && bell?.count === null, `by that alone nothing is read, nobody is asked, and what is shown stays as last seen (${noted.headRead} reads, ${noted.asked.length - start.asked.length} more asks, the bell ${bell?.count ?? "with no number"})`);

    // ---- the apps and the chain go on, and nothing of it comes by itself ----
    await t.world.notice();
    await t.world.count();
    await drawn(t);
    noted = await t.badges();
    bell = await bellNow(t);
    check(same(countsOf(await iconsNow(t)), before) && bell?.count === null, `${name(arrival.app)} says a notice and ${name(s.counted.app)} a count: nothing of it reaches the page by itself (${saysCounts(t, countsOf(await iconsNow(t)))}; the bell ${bell?.count ?? "with no number"})`);
    check(noted.headRead === 0 && noted.asked.length === start.asked.length, `and nothing is read or asked for it: no clock runs (${noted.headRead} reads, ${noted.asked.length - start.asked.length} more asks)`);

    // ---- A MOMENT: THE LIST IS OPENED ----
    let from = noted.asked.length;
    list = await openList(t);
    if (!list) return check(false, "the bell does not open the list");
    list = await listSays(t, s.opened);
    check(same(list.rows.map(lineOf), s.opened), `opening the list is a moment: what the apps say now is listed, counted from the node's head as it was read (${saysRows(t, list.rows)})`);
    noted = await t.badges();
    let since = askedSince(t, noted, from);
    check(noted.headRead === 1, `the node's head was read once for it (${noted.headRead})`);
    check(eachOnce(t, since), `and each of the person's apps was asked once more, as the account that is signed in (${saysTimes(since)})`);
    let line = await titleLine(t);
    check(isTheSign(line, (await fuelLines(t))[0]), `the list's title carries the same line as the fuel's: grey, "No network", under the word and as wide as it (${saysLine(line)})`);
    check(same(list.first, { tag: "H2", text: "Alerts" }) && list.lines[0] === "Alerts", `no sentence says it: the head reads "Alerts" and nothing else ("${list.lines[0]}")`);
    await t.picture("not-live-alerts");
    await press(t, BELL, "the bell, to put the list away");
    await putAway(t);
    const [paid, filed] = [await iconSays(t, arrival.app, arrival.count), await iconSays(t, s.counted.app, first)];
    check(paid === arrival.count && filed === first, `and the icons carry what their apps say now: ${name(arrival.app)} ${arrival.count}, ${name(s.counted.app)} ${first} (${paid ?? "none"}, ${filed ?? "none"})`);

    // ---- again nothing comes by itself; THE NEXT MOMENT: AN APP IS OPENED ----
    await t.world.count();
    await t.world.block();
    await drawn(t);
    noted = await t.badges();
    bell = await bellNow(t);
    check((await iconSays(t, s.counted.app, first)) === first && bell?.count === null && noted.headRead === 1, `${name(s.counted.app)} says another count and ten minutes of blocks pass: nothing changes, and nothing is read (${name(s.counted.app)} ${countsOf(await iconsNow(t))[s.counted.app] ?? "none"}, ${noted.headRead} reads)`);
    from = noted.asked.length;
    const opens = s.pressed[1].app;
    if (!(await press(t, icon(opens), `${name(opens)}'s icon`))) return;
    await until(page, () => !document.getElementById("mock-app").hidden);
    await comes(async () => (await t.badges()).asked.length >= from + s.apps.length);
    noted = await t.badges();
    since = askedSince(t, noted, from);
    check(noted.headRead === 2 && eachOnce(t, since), `an app opened is a moment: the head is read once more, and each app is asked once more (${noted.headRead} reads; ${saysTimes(since)})`);
    await t.goHome();
    bell = await bellSays(t, "1");
    const filedNow = await iconSays(t, s.counted.app, second);
    check(filedNow === second && bell?.count === "1", `back at the home screen ${name(s.counted.app)} carries ${second}, and the bell counts the notice that ${name(s.held.app)} held back until the chain's time reached it (${filedNow ?? "none"}; the bell ${bell?.count ?? "with no number"})`);
    noted = await t.badges();
    check(noted.headRead === 2 && noted.asked.length === from + s.apps.length, `going back to the home screen is no moment: nothing is read and nobody is asked for it (${noted.headRead} reads, ${noted.asked.length - from - s.apps.length} more asks)`);

    // ---- the list again: how long ago is counted from the head as it was read ----
    from = noted.asked.length;
    list = await openList(t);
    if (!list) return;
    list = await listSays(t, s.notLive.second);
    check(same(list.rows.map(lineOf), s.notLive.second), `the list counts how long ago from the head's time as it was read at the moment, and lists the notice that was held back (${saysRows(t, list.rows)})`);
    line = await titleLine(t);
    check(isTheSign(line, (await fuelLines(t))[0]), `its title still carries the line (${saysLine(line)})`);
    await comes(async () => (await t.badges()).asked.length >= from + s.apps.length);
    noted = await t.badges();
    since = askedSince(t, noted, from);
    check(noted.headRead === 3 && eachOnce(t, since), `and that opening was a moment too: one more read, each app once more (${noted.headRead} reads; ${saysTimes(since)})`);
    await press(t, BELL, "the bell, to put the list away");
    await putAway(t);

    // ---- THE NODE TELLS THE PAGE AGAIN: everything comes by itself, and nobody is asked for it ----
    await t.world.count();
    await drawn(t);
    check((await iconSays(t, s.counted.app, second)) === second, `${name(s.counted.app)} says yet another count: not shown (${countsOf(await iconsNow(t))[s.counted.app] ?? "none"})`);
    from = (await t.badges()).asked.length;
    await t.world.network();
    await comes(async () => (await fuelLines(t))[0]?.off === false);
    const back = await fuelLines(t);
    check(back.length === 1 && !back[0].off && back[0].tip === was.tip && back[0].ink === was.ink, `connected again, the fuel's line is green and its tip says the fuel (${back[0] ? `${back[0].off ? "grey" : "green"} ${back[0].ink} "${back[0].tip}"` : "no line"})`);
    const filedBack = await iconSays(t, s.counted.app, third);
    noted = await t.badges();
    check(filedBack === third && noted.asked.length === from && noted.headRead === 3, `and what the apps hold comes by itself, with no press: ${name(s.counted.app)} ${third}; nobody was asked for it and nothing was read (${filedBack ?? "none"}, ${noted.asked.length - from} more asks, ${noted.headRead} reads)`);
    list = await openList(t);
    if (!list) return;
    noted = await t.badges();
    check((await titleLine(t)) === null && noted.asked.length === from && noted.headRead === 3, `the list's title is the word alone again, and opening it reads nothing and asks nobody (${saysLine(await titleLine(t))}, ${noted.asked.length - from} more asks, ${noted.headRead} reads)`);
    await t.picture("live-again-alerts");
    since = askedSince(t, noted, 0);
    check(eachOnce(t, since, 4), `in all, each app was asked when the page started and once at each of the three moments, and at nothing else (${saysTimes(since)})`);
    check(t.errors.length === 0, `no error in the page, and nothing asked of anywhere ${t.errors.join(" | ")}`);
    console.log(`     (${t.pressed} presses of Home's own in this part)`);
}

/** THE PAGE STARTS AT SUCH A NODE: the head is read once for the start, each app is asked once, and what is shown is as of that moment. */
export async function startsNotLive(t) {
    const { check, sample: s } = t;
    t.pressed = 0;
    const lines = await fuelLines(t);
    check(lines.length === 1 && lines[0].off && lines[0].tip === "No network", `from the first the fuel's line is without its green, and its tip says "No network" (${lines.map((line) => `${line.off ? "grey" : "green"} "${line.tip}"`).join("; ") || "none"})`);
    let noted = await t.badges();
    let since = askedSince(t, noted, 0);
    check(noted.headRead === 1 && eachOnce(t, since), `the page's start is a moment: the node's head was read once, and each of the person's apps asked once, as the account that is signed in (${noted.headRead} reads; ${saysTimes(since)})`);
    const counts = countsOf(await iconsNow(t));
    const bell = await bellNow(t);
    check(Object.entries(s.counts).every(([key, count]) => counts[key] === count) && bell?.count === String(s.unseen), `the icons and the bell say what the apps said then: ${saysCounts(t, s.counts)}; the bell ${s.unseen} (${saysCounts(t, Object.fromEntries(Object.keys(s.counts).map((key) => [key, counts[key]])))}; the bell ${bell?.count ?? "with no number"})`);
    await t.picture("starts-not-live-home");
    const from = noted.asked.length;
    let list = await openList(t);
    if (!list) return check(false, "the bell does not open the list");
    list = await listSays(t, s.rows.map((row) => [row.app, row.id, row.ago]));
    check(same(list.rows.map(lineOf), s.rows.map((row) => [row.app, row.id, row.ago])), `the list is the apps' notices as they were said (${saysRows(t, list.rows)})`);
    const line = await titleLine(t);
    check(isTheSign(line, (await fuelLines(t))[0]), `and its title carries the fuel's grey line: grey, "No network", under the word and as wide as it (${saysLine(line)})`);
    await comes(async () => (await t.badges()).asked.length >= from + s.apps.length);
    noted = await t.badges();
    since = askedSince(t, noted, from);
    check(noted.headRead === 2 && eachOnce(t, since), `opening it was the second moment: one more read of the head, each app asked once more (${noted.headRead} reads; ${saysTimes(since)})`);
    await t.picture("starts-not-live-alerts");
    check(t.errors.length === 0, `no error in the page, and nothing asked of anywhere ${t.errors.join(" | ")}`);
}
