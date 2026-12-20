// THE OPEN APPS IN THE NETWORK'S PANEL, WALKED AS A PERSON DOES IT (src/net-panel.ts, src/open-apps.ts): what the bar's
// first button drops down, which apps it lists and in what order, the close of each, and what a close takes away.
// The steps are given the page by their runner (`t`): the dummy-hooks page (open-apps-mock.mjs), or Home itself on a
// chain (open-apps.mjs). They know of neither: what an app's page is, and how a person moves on in it, is the runner's.
//
// A CONTROL IS PRESSED ONLY WHERE A PERSON CAN SEE IT: `pressOn` and `seen` (launcher-steps.mjs) find it whole in the
// window, at rest, with nothing over it, and press it there with the pointer. What the panel lists is READ AS IT IS
// DRAWN: the rows and cells that have a box, in the order they stand in, and which of them is drawn as the one in
// front (its ground) and said to be (`aria-current`).
//
// WHAT `t` IS (beside the page, the engine, `check`, `errors`, `names` and `picture`, as launcher-steps.mjs has them):
//   state()        what the page holds of the open apps: { list, front, frames, titles, heights, greeted, slots }
//                  (`frames`: the apps whose page is in the document)
//   place(app)     where the app's page is at, as its own page says it
//   moveOn(app)    the app in front goes on to another place of its own (the person's press in its page)
//   firstPlace(app) the place the app's page is at when it is loaded anew
//   homeShown()    the home screen is what the stage shows
//   storeShown()   the store is what the stage shows (the dummy page: its list; Home itself: the store's own page)
import { icon, pressOn, seen, toScreenOf, until } from "./launcher-steps.mjs";

const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const NET = "#net";
const PANEL = "#panel-net";
const rowOf = (app) => `${PANEL} [data-open="${app}"]`;
const closeOf = (app) => `${PANEL} [data-close="${app}"]`;

/** The pointer is put where nothing of the panel is under it (the stage's far corner): what is drawn is read without a hover. */
const pointerAway = async (t) => {
    const size = t.page.viewportSize();
    await t.page.mouse.move(size.width - 6, size.height - 70);
};
/** How light a colour is, 0 to 1; and whether it is drawn at all. */
const lightOf = (colour) => {
    const [r, g, b, a = 1] = (colour.match(/[\d.]+/g) ?? []).map(Number);
    return { light: (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255, drawn: a > 0.9 };
};

/** The panel as it is drawn now: its place, and of what it lists each thing that has a box, in the order they stand in. */
const panelNow = async (t) => {
    await pointerAway(t);
    return t.page.evaluate(() => {
        const panel = document.getElementById("panel-net");
        const box = (node) => {
            const b = node.getBoundingClientRect();
            return { left: b.left, top: b.top, right: b.right, bottom: b.bottom, width: b.width, height: b.height };
        };
        const drawn = (node) => {
            const b = node.getBoundingClientRect();
            const style = getComputedStyle(node);
            return b.width > 0 && b.height > 0 && style.visibility !== "hidden" && style.display !== "none";
        };
        const over = (node) => {
            const b = node.getBoundingClientRect();
            const hit = document.elementFromPoint(b.left + b.width / 2, b.top + b.height / 2);
            return !!hit && (hit === node || node.contains(hit));
        };
        const clear = "rgba(0, 0, 0, 0)";
        const entries = [...panel.querySelectorAll("[data-open], [data-do='desktop']")].filter(drawn);
        const closes = [...panel.querySelectorAll("[data-close]")].filter(drawn);
        const words = (node) => (node.querySelector(".name") ?? node.lastElementChild ?? node).textContent ?? "";
        return {
            open: panel.classList.contains("open") && getComputedStyle(panel).visibility !== "hidden",
            box: box(panel),
            bar: box(document.getElementById("top")),
            wide: innerWidth,
            tall: innerHeight,
            ground: getComputedStyle(panel).backgroundColor,
            ink: getComputedStyle(panel.querySelector(".item") ?? panel).color,
            // (In the order they stand in: Home is "home", an app its account.)
            order: entries.map((node) => node.dataset.open ?? "home"),
            apps: entries.filter((node) => node.dataset.open).map((node) => node.dataset.open),
            names: entries.filter((node) => node.dataset.open).map(words),
            marked: entries.filter((node) => getComputedStyle(node).backgroundColor !== clear).map((node) => node.dataset.open ?? "home"),
            current: entries.filter((node) => node.getAttribute("aria-current") === "true").map((node) => node.dataset.open ?? "home"),
            // (Everything the panel says, a line a thing, as it is drawn from the top: what a person reads.)
            lines: [...panel.children].filter(drawn).map((node) => (node.classList.contains("rule") ? "—" : (node.textContent ?? "").replace(/\s+/g, " ").trim())),
            closes: closes.map((node) => {
                const app = node.getAttribute("data-close");
                const own = panel.querySelector(`[data-open="${app}"]`);
                const glyph = node.querySelector("span") ?? node;
                const behind = getComputedStyle(glyph).backgroundColor;
                return {
                    app,
                    label: node.getAttribute("aria-label"),
                    tag: node.tagName,
                    box: box(node),
                    own: own ? box(own) : null,
                    cell: box(node.parentElement),
                    over: over(node),
                    ownOver: own ? over(own) : false,
                    ink: getComputedStyle(glyph).color,
                    behind: behind === clear ? getComputedStyle(panel).backgroundColor : behind,
                };
            }),
        };
    });
};
const hasBox = (inner, outer) => inner.left >= outer.left - 1 && inner.top >= outer.top - 1 && inner.right <= outer.right + 1 && inner.bottom <= outer.bottom + 1;
const apart = (a, b) => a.right <= b.left + 0.5 || b.right <= a.left + 0.5 || a.bottom <= b.top + 0.5 || b.bottom <= a.top + 0.5;

/** The network's button is pressed and the panel has come down: what it shows. Null: it did not come down. */
const openPanel = async (t) => {
    if (!(await pressOn(t, NET, "the bar's network button"))) return null;
    // (It slides down and comes into view: it is looked at where it has come to rest, as the browser says its style is then.)
    const down = await until(t.page, () => {
        const panel = document.getElementById("panel-net");
        const style = getComputedStyle(panel);
        return panel.classList.contains("open") && style.opacity === "1" && style.visibility === "visible" && (style.transform === "none" || style.transform === "matrix(1, 0, 0, 1, 0, 0)");
    });
    return down ? panelNow(t) : null;
};
/** The panel is put away as a person does it: the bar's button again. */
const putAway = async (t) => (await pressOn(t, NET, "the bar's network button, to put its panel away")) && (await until(t.page, () => !document.getElementById("panel-net").classList.contains("open")));
/** What the runner is asked comes to be so (asked again until it is, five seconds at the most): whether it did. */
const comes = async (ask) => {
    for (const end = Date.now() + 5000; ; ) {
        if (await ask()) return true;
        if (Date.now() > end) return false;
        await new Promise((next) => setTimeout(next, 40));
    }
};
/** The app is the one in front, as the runner says it of the page. */
const inFront = (t, app) => comes(async () => (await t.state()).front === app);
const named = (t, apps) => apps.map((app) => t.names[app]);
const says = (t, apps) => named(t, apps).join(", ");

/**
 * A WIDE WINDOW, with `start` open behind Home (three apps, the one most recently in front first): the list, the
 * marks, the closes; an app brought to the front; an app behind closed, the app in front closed, an app opened again;
 * and the panel with no app open.
 */
export const wide = async (t, start) => {
    const [first, second, third] = start;
    let p = await openPanel(t);
    t.check(Boolean(p) && p.open && p.box.top >= p.bar.bottom - 1 && p.box.top <= p.bar.bottom + 12 && p.box.left >= 0 && p.box.right <= p.wide && p.box.bottom <= p.tall, `the network's button drops a panel down from under the bar (${p ? `${Math.round(p.box.top)} under ${Math.round(p.bar.bottom)}` : "none"})`);
    if (!p) return;
    await t.picture("panel");
    t.check(same(p.names, named(t, start)) && same(p.apps, start), `the panel lists the open apps, the one most recently in front first: ${says(t, start)} (${p.names.join(", ")})`);
    t.check(same(p.order, [...start, "home"]) && same(p.marked, ["home"]) && p.current.length === 0, `with Home in front, Home stands under the open apps and is the one that is marked (${p.marked.join(", ")}; ${p.current.join(", ")})`);
    const ends = p.closes.length === start.length && p.closes.every((close) => close.own && close.over && close.box.left >= close.own.right - 1 && Math.abs((close.box.top + close.box.bottom) / 2 - (close.own.top + close.own.bottom) / 2) < 2 && close.box.width >= 24 && close.box.height >= 24 && hasBox(close.box, p.box));
    t.check(ends, `every open app has a close at its row's end, drawn with the pointer elsewhere and with nothing over it (${p.closes.map((close) => `${close.app} ${Math.round(close.box.width)}x${Math.round(close.box.height)}${close.over ? "" : " covered"}`).join(", ")})`);
    t.check(same(p.closes.map((close) => [close.tag, close.label]), start.map((app) => ["BUTTON", `Close ${t.names[app]}`])), `each close is a button named for its app: ${start.map((app) => `"Close ${t.names[app]}"`).join(", ")} (${p.closes.map((close) => close.label).join(", ")})`);
    const ink = lightOf(p.closes[0]?.ink ?? "");
    const ground = lightOf(p.ground);
    t.check(ink.drawn && Math.abs(ink.light - ground.light) > 0.25, `a close's × stands out from the panel (${ink.light.toFixed(2)} on ${ground.light.toFixed(2)})`);
    t.check(ground.light > 0.7 && lightOf(p.ink).light < 0.35, `in light the panel's ground is light and its words dark (${ground.light.toFixed(2)}, ${lightOf(p.ink).light.toFixed(2)})`);

    // ---- an app behind is brought to the front by its row ----
    await pressOn(t, rowOf(second), `${t.names[second]}'s row in the panel`);
    const front = (await until(t.page, () => !document.getElementById("panel-net").classList.contains("open"))) && (await t.state()).front === second;
    t.check(front, `a press on ${t.names[second]}'s row brings ${t.names[second]} to the front, and the panel is put away`);
    await t.moveOn(second);
    await t.moveOn(second);
    const moved = await t.place(second);
    p = await openPanel(t);
    if (!p) return;
    const order = [second, first, third];
    t.check(same(p.apps, order), `brought to the front, ${t.names[second]} is the first of the list: ${says(t, order)} (${p.names.join(", ")})`);
    t.check(same(p.marked, [second]) && same(p.current, [second]), `the app in front is the one that is marked, and Home is not (${p.marked.join(", ")}; ${p.current.join(", ")})`);
    await t.picture("panel-app-in-front");

    // ---- an app behind is closed ----
    const before = await t.state();
    await pressOn(t, closeOf(third), `the close of ${t.names[third]}`);
    await until(t.page, (app) => !document.querySelector(`#panel-net [data-close="${app}"]`), third);
    p = await panelNow(t);
    let now = await t.state();
    t.check(!now.frames.includes(third) && same(p.apps, [second, first]) && same([...now.frames].sort(), [first, second].sort()), `${t.names[third]} is closed: its page is out of the document, and the panel lists ${says(t, [second, first])} (${p.names.join(", ")}; in the document: ${now.frames.join(", ")})`);
    t.check(p.open && now.front === second && (await t.place(second)) === moved, `the panel stays, and ${t.names[second]} is still in front where it was (${now.front}, ${await t.place(second)})`);
    const kept = ["titles", "heights", "greeted", "slots"].filter((record) => (Array.isArray(now[record]) ? now[record].includes(third) : third in now[record]));
    t.check(kept.length === 0, `nothing ${t.names[third]}'s page said of itself is kept: its title, its height, its hello, its slot (${kept.join(", ")})`);
    const others = ["titles", "heights"].every((record) => [first, second].every((app) => now[record][app] === before[record][app])) && [first, second].every((app) => now.greeted.includes(app) && now.slots.includes(app));
    t.check(others, `what the pages of ${says(t, [first, second])} said of themselves is as it was`);

    // ---- the app in front is closed ----
    await pressOn(t, closeOf(second), `the close of ${t.names[second]}, the app in front`);
    await until(t.page, (app) => !document.querySelector(`#panel-net [data-close="${app}"]`), second);
    now = await t.state();
    p = await panelNow(t);
    t.check((await t.homeShown()) && now.front === null && same(p.apps, [first]) && same(p.marked, ["home"]), `the app in front closed: the home screen is shown, and the panel lists ${says(t, [first])} (${now.front}; ${p.names.join(", ")})`);
    await t.picture("after-closing-the-app-in-front");

    // ---- opened again ----
    await putAway(t);
    // (By its icon, on the screen it stands on: that screen's dot first, where another is in front.)
    if (await toScreenOf(t, second)) await pressOn(t, icon(second), `${t.names[second]}'s icon on the home screen`);
    await inFront(t, second);
    const again = await t.place(second);
    const anew = t.firstPlace(second);
    t.check((await t.state()).front === second && again === anew && moved !== anew, `opened again, ${t.names[second]} is loaded anew at its first page (it was closed at "${moved}": "${again}")`);

    // ---- with no app open ----
    p = await openPanel(t);
    if (!p) return;
    for (const app of [second, first]) {
        await pressOn(t, closeOf(app), `the close of ${t.names[app]}`);
        await until(t.page, (app) => !document.querySelector(`#panel-net [data-close="${app}"]`), app);
    }
    p = await panelNow(t);
    t.check(same(p.lines, ["⌂Home", "＋Get more apps", "—", `${t.network} website`]) && p.closes.length === 0, `with no app open the panel is Home, "Get more apps" and the website, and not a word more (${p.lines.join(" | ")})`);
    await t.picture("panel-no-app-open");
    await pressOn(t, "#net-store", `"Get more apps"`);
    t.check(await t.storeShown(), `"Get more apps" opens the store`);
    t.check(t.errors.length === 0, `no error in the page ${t.errors.join(" | ")}`);
};

/**
 * A PHONE, dark, with `start` open behind Home: the panel as wide as the window, the grid with Home first, each
 * cell's close; a close; the app in front marked.
 */
export const phone = async (t, start) => {
    const [first, second, third] = start;
    let p = await openPanel(t);
    t.check(Boolean(p) && p.open && Math.abs(p.box.top - p.bar.bottom) < 1.5 && p.box.left < 0.5 && p.box.right > p.wide - 0.5 && p.box.bottom <= p.tall, `on a phone the panel drops down from under the bar, as wide as the window (${p ? `${Math.round(p.box.left)}..${Math.round(p.box.right)} of ${p.wide}, ${Math.round(p.box.top)} under ${Math.round(p.bar.bottom)}` : "none"})`);
    if (!p) return;
    await t.picture("panel");
    t.check(same(p.order, ["home", ...start]) && same(p.names, named(t, start)), `on a phone the open apps are a grid, Home its first cell: Home, ${says(t, start)} (${p.order.join(", ")})`);
    const corners =
        p.closes.length === start.length &&
        p.closes.every((close, n) => close.over && close.ownOver && close.box.width >= 43.5 && close.box.height >= 43.5 && hasBox(close.box, close.cell) && hasBox(close.box, p.box) && close.box.right > close.cell.right - 2 && close.box.top < close.cell.top + 2 && p.closes.every((other, m) => m === n || apart(close.box, other.box)));
    t.check(corners, `each cell's close is in sight in its own cell's corner, 44 by 44 at the least, over no other close, and the cell's own press is not under it (${p.closes.map((close) => `${close.app} ${Math.round(close.box.width)}x${Math.round(close.box.height)}${close.over ? "" : " covered"}${close.ownOver ? "" : " covers its cell"}${hasBox(close.box, close.cell) ? "" : " outside its cell"}`).join(", ")})`);
    for (const app of start) await seen(t, closeOf(app), `the close of ${t.names[app]}`);
    const ink = lightOf(p.closes[0]?.ink ?? "");
    const behind = lightOf(p.closes[0]?.behind ?? "");
    const ground = lightOf(p.ground);
    t.check(ink.drawn && behind.drawn && Math.abs(ink.light - behind.light) > 0.25, `on a phone a close's × stands out from the round ground it is drawn on (${ink.light.toFixed(2)} on ${behind.light.toFixed(2)})`);
    t.check(ground.light < 0.3 && lightOf(p.ink).light > 0.65, `in dark the panel's ground is dark and its words light (${ground.light.toFixed(2)}, ${lightOf(p.ink).light.toFixed(2)})`);

    // ---- a close, of the app in the middle ----
    await pressOn(t, closeOf(second), `the close of ${t.names[second]}`);
    await until(t.page, (app) => !document.querySelector(`#panel-net [data-close="${app}"]`), second);
    p = await panelNow(t);
    let now = await t.state();
    t.check(!now.frames.includes(second) && same(p.order, ["home", first, third]) && p.open, `on a phone a close closes its own app and the panel stays: Home, ${says(t, [first, third])} (${p.order.join(", ")}; in the document: ${now.frames.join(", ")})`);

    // ---- the app in front, in the grid ----
    await pressOn(t, rowOf(third), `${t.names[third]}'s cell in the panel`);
    await inFront(t, third);
    p = await openPanel(t);
    if (!p) return;
    t.check(same(p.order, ["home", third, first]) && same(p.marked, [third]) && same(p.current, [third]), `on a phone the app in front is the first after Home and the one cell that is marked (${p.order.join(", ")}; ${p.marked.join(", ")})`);
    await t.picture("panel-app-in-front");
    now = await t.state();
    t.check(t.errors.length === 0 && now.front === third, `no error in the page on a phone ${t.errors.join(" | ")}`);
};

/** THE HOME SCREEN'S ORDER, where the icons are (each screen in reading order, one after the other). */
export const placed = (t) =>
    t.page.evaluate(() => {
        const pager = document.getElementById("pager");
        const box = pager.getBoundingClientRect();
        const at = [...document.querySelectorAll("#track .slot")].map((slot) => {
            const cell = slot.getBoundingClientRect();
            return { key: slot.dataset.key, screen: Math.round((cell.left + cell.width / 2 - box.left + pager.scrollLeft - pager.clientWidth / 2) / pager.clientWidth), top: Math.round(cell.top), left: Math.round(cell.left) };
        });
        return at.sort((a, b) => a.screen - b.screen || a.top - b.top || a.left - b.left).map((one) => one.key);
    });
