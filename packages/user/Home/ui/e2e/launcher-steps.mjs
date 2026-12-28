// THE LAUNCHER'S WALK, as steps that do not know where the launcher is shown: on the dummy hooks (launcher-mock.mjs:
// one file, no node) or in Home on a chain (launcher.mjs). Whoever runs them hands in `t`:
//
//   page, engine                 the page with the launcher in front, and "chromium" | "webkit"
//   check(ok, what)              says one line; a check that fails is counted and the walk goes on
//   picture(name)                takes a picture (or not)
//   store                        the account of the App Store's icon
//   names, lines                 account -> the name a person reads, its one line: WRITTEN BY THE RUNNER, not read
//                                from the page that is being checked
//   start                        the keys expected on the screens at the start, in order (or undefined: not known)
//   keeps()                      how many times a layout has been handed to be kept so far
//   isOpen(app), back()          the app is open in front; the person's way back to the launcher
//   storeOpen(), addInStore(app), storeBack()     the store's list is in front; "Add" beside an app in it; the way back
//   addable                      an app of the store's list that is not the person's
//   offline(on)                  the network cannot / can be asked (or undefined: this runner cannot do that)
//   reload()                     the page is loaded again and the launcher is in front
//   errors                       what went wrong in the page so far (a list the runner fills)
//
// The walk presses only what is in sight: before every press it checks that the thing is on the screen, whole, and
// is what a pointer at its middle would hit; it presses with the mouse (or keys, or a finger) at that place, never by
// calling the element. Nothing waits on a clock, with ONE exception that is marked.
//
// WHAT A HEADLESS WALK CANNOT SHOW: how the wiggle and the drag feel; a real finger's swipe and long-press on a phone
// (Chromium's finger here is an injected one; WebKit takes none, so its phone-width walk uses a wheel and a mouse);
// real Safari (Playwright's WebKit is not Safari).

export const icon = (key) => `#track .slot[data-key="${key}"] .launch`;
export const inFolder = (key) => `#folder-grid .slot[data-key="${key}"] .launch`;
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const isFolderKey = (key) => key.includes(":");

// ---------------------------------------------------------------------------------------------------------
// What the walk reads of the page (reading is not pressing).
// ---------------------------------------------------------------------------------------------------------
/** The keys of the icons on the screens, in the document's order (the layout's, while nothing is in the air). */
export const order = (page) => page.evaluate(() => [...document.querySelectorAll("#track .slot")].map((slot) => slot.dataset.key));
/** The keys by screen, each screen's in reading order: where the icons ARE, not what the document says. */
export const screensOf = (page) =>
    page.evaluate(() => {
        const pager = document.getElementById("pager");
        const box = pager.getBoundingClientRect();
        const at = [...document.querySelectorAll("#track .slot")].map((slot) => {
            const cell = slot.getBoundingClientRect();
            return { key: slot.dataset.key, screen: Math.round((cell.left + cell.width / 2 - box.left + pager.scrollLeft - pager.clientWidth / 2) / pager.clientWidth), top: Math.round(cell.top), left: Math.round(cell.left) };
        });
        const screens = [];
        for (const one of at.sort((a, b) => a.screen - b.screen || a.top - b.top || a.left - b.left)) (screens[one.screen] ??= []).push(one.key);
        return [...screens].map((keys) => keys ?? []);
    });
export const inFolderOrder = (page) =>
    page.evaluate(() =>
        [...document.querySelectorAll("#folder-grid .slot")]
            .map((slot) => ({ key: slot.dataset.key, top: Math.round(slot.getBoundingClientRect().top), left: Math.round(slot.getBoundingClientRect().left) }))
            .sort((a, b) => a.top - b.top || a.left - b.left)
            .map((one) => one.key),
    );
export const mode = (page) => page.evaluate(() => document.getElementById("launcher").dataset.mode);
const screenNow = (page) => page.evaluate(() => ({ at: document.getElementById("pager").scrollLeft, wide: document.getElementById("pager").clientWidth }));
const dotsNow = (page) => page.evaluate(() => [...document.querySelectorAll("#dots .dot")].map((dot) => dot.getAttribute("aria-current") === "true"));
export const until = (page, test, arg) =>
    page.waitForFunction(test, arg, { timeout: 5000 }).then(
        () => true,
        () => false,
    );
const onScreen = (page, n) => until(page, (n) => Math.abs(document.getElementById("pager").scrollLeft - n * document.getElementById("pager").clientWidth) < 0.6, n);
/**
 * The screens have left the place they are at now (asked BEFORE what moves them, awaited after: where they come to
 * rest is looked at once they have gone somewhere, not before they set off). An engine in which a scroll too short
 * to bring another screen moves nothing at all: two seconds of frames, and it is said so.
 */
const movedFrom = (page) =>
    page.evaluate(
        () =>
            new Promise((done) => {
                const pager = document.getElementById("pager");
                const from = pager.scrollLeft;
                let frames = 0;
                const look = () => (pager.scrollLeft !== from || ++frames > 120 ? done(pager.scrollLeft !== from) : requestAnimationFrame(look));
                requestAnimationFrame(look);
            }),
    );
/** The screen an icon stands on is in front: by its dot, where another is. */
export const toScreenOf = async (t, key) => {
    const n = (await screensOf(t.page)).findIndex((screen) => screen.includes(key));
    if (n < 0) return false;
    const { at, wide } = await screenNow(t.page);
    if (Math.abs(at - n * wide) >= 0.6) await pressOn(t, `#dots .dot:nth-child(${n + 1})`, `the dot of the screen ${t.names[key] ?? key} stands on`);
    return onScreen(t.page, n);
};
const labelOf = (page, key) => page.evaluate((key) => document.querySelector(`#track .slot[data-key="${key}"] .name`)?.textContent ?? null, key);
const boxOf = (page, selector) =>
    page.evaluate((selector) => {
        const found = document.querySelector(selector);
        if (!found) return null;
        const box = found.getBoundingClientRect();
        return { left: box.left, top: box.top, right: box.right, bottom: box.bottom, width: box.width, height: box.height, x: box.left + box.width / 2, y: box.top + box.height / 2 };
    }, selector);
const cellOf = (page, key) => boxOf(page, `#track .slot[data-key="${key}"]`);
/** The cell of an item has come to rest where `left` says (the others making room is a slide, not a jump). */
const restsAt = (page, key, left) => until(page, ([key, left]) => Math.abs(document.querySelector(`#track .slot[data-key="${key}"]`).getBoundingClientRect().left - left) < 1, [key, left]);
/**
 * WHAT A CELL IS MOVED BY (gofractally/psibase#3408): the cells under `within` (the screens' track, an open folder's
 * grid), how many there are, and those that have a transform of their own. Under a cell that is moved by a transform,
 * WebKit on iOS gives assistive technology the icon a size that grows with its column and row; placed by `left` and
 * `top` each icon reads as its cell. THIS HOLDS THE MECHANISM, in any engine: the frames WebKit itself gives are read
 * in an iPhone simulator, not by this walk.
 */
const cellsMoved = (page, within) =>
    page.evaluate((within) => {
        const cells = [...document.querySelectorAll(`${within} .slot`)];
        const moved = cells.filter((slot) => {
            const style = getComputedStyle(slot);
            return style.transform !== "none" || (style.translate ?? "none") !== "none";
        });
        return { cells: cells.length, moved: moved.map((slot) => slot.dataset.key) };
    }, within);
/**
 * A cell is listened to from now on: the properties of ITS OWN that begin to be eased (a `transitionrun` of the cell
 * itself, not of what is in it). Read later with `jsonValue()`. A cell that jumps to its new place says nothing.
 */
const easedOf = (page, key) =>
    page.evaluateHandle((key) => {
        const slot = document.querySelector(`#track .slot[data-key="${key}"]`);
        const eased = [];
        slot.addEventListener("transitionrun", (event) => {
            if (event.target === slot) eased.push(event.propertyName);
        });
        return eased;
    }, key);
const noGhost = (page) => until(page, () => !document.querySelector(".lx-air .ghost"));
const tipShown = (page) => until(page, () => !document.getElementById("lx-tip").hidden);

/**
 * Is the thing in sight, as a person needs it: shown, at rest, whole inside the window, and what a pointer at its
 * middle hits? Says where its middle is, or fails the walk and says null.
 */
export const seen = async (t, selector, what, pressed = true) => {
    const found = await t.page.evaluate(
        async ([selector, pressed]) => {
            const node = document.querySelector(selector);
            if (!node) return { why: "is not in the page" };
            // (What slides to its place or grows open is pressed when it has come to rest, as a person presses
            // it. An icon's wiggle is not a slide: its cell says where it is.)
            const mover = node.closest(".slot") ?? node;
            let last = mover.getBoundingClientRect();
            let still = 0;
            for (let n = 0; n < 240 && still < 2; n++) {
                await new Promise((done) => requestAnimationFrame(done));
                const now = mover.getBoundingClientRect();
                still = Math.abs(now.left - last.left) < 0.01 && Math.abs(now.top - last.top) < 0.01 && Math.abs(now.width - last.width) < 0.01 && Math.abs(now.height - last.height) < 0.01 ? still + 1 : 0;
                last = now;
            }
            if (still < 2) return { why: "does not come to rest" };
            const style = getComputedStyle(node);
            const box = node.getBoundingClientRect();
            if (style.visibility === "hidden" || style.display === "none" || !box.width || !box.height) return { why: "is not shown" };
            if (box.left < -0.5 || box.top < -0.5 || box.right > innerWidth + 0.5 || box.bottom > innerHeight + 0.5) return { why: `is not whole on the screen (${Math.round(box.left)}..${Math.round(box.right)} x ${Math.round(box.top)}..${Math.round(box.bottom)})` };
            const x = box.left + box.width / 2;
            const y = box.top + box.height / 2;
            const hit = document.elementFromPoint(x, y);
            if (pressed && (!hit || !(node === hit || node.contains(hit)))) return { why: `is under something else (${hit ? hit.tagName.toLowerCase() + (hit.id ? "#" + hit.id : "") : "nothing"})` };
            return { x, y };
        },
        [selector, pressed],
    );
    if (found.why) {
        t.check(false, `${what} ${found.why}`);
        return null;
    }
    return found;
};
/** A list is scrolled, as a person scrolls it (a wheel over it), until the thing is in sight. */
export const intoSight = async (t, selector) => {
    for (let n = 0; n < 12; n++) {
        const at = await t.page.evaluate((selector) => {
            const box = document.querySelector(selector)?.getBoundingClientRect();
            return box ? { y: box.top + box.height / 2, tall: innerHeight, wide: innerWidth } : null;
        }, selector);
        if (!at) return false;
        if (at.y > 120 && at.y < at.tall - 120) return true;
        await t.page.mouse.move(at.wide / 2, at.tall / 2);
        await t.page.mouse.wheel(0, at.y - at.tall / 2);
        await t.page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
    }
    return false;
};
/** A press with the mouse on something that is in sight. */
export const pressOn = async (t, selector, what) => {
    const at = await seen(t, selector, what);
    if (!at) return false;
    await t.page.mouse.click(at.x, at.y);
    return true;
};
/** What nobody should meet: the page scrolling sideways, an icon of the screen in front cut by the screen's edge, a name on two lines. */
const nothingCut = (page) =>
    page.evaluate(() => {
        const wrong = [];
        if (document.documentElement.scrollWidth > innerWidth) wrong.push(`the page scrolls sideways by ${document.documentElement.scrollWidth - innerWidth}px`);
        const pager = document.getElementById("pager").getBoundingClientRect();
        for (const part of ["#top", "#find-bar", "#dots"]) {
            const box = document.querySelector(part).getBoundingClientRect();
            if (box.left < -0.5 || box.right > innerWidth + 0.5) wrong.push(`${part} runs past the window`);
        }
        for (const node of document.querySelectorAll("#top *, #find-bar *")) {
            const box = node.getBoundingClientRect();
            if (box.width && (box.left < -0.5 || box.right > innerWidth + 0.5)) wrong.push(`${node.tagName.toLowerCase()}${node.id ? "#" + node.id : ""} runs past the window`);
        }
        let inFront = 0;
        for (const slot of document.querySelectorAll("#track .slot")) {
            const box = slot.getBoundingClientRect();
            if (box.right <= pager.left + 0.5 || box.left >= pager.right - 0.5) continue;
            inFront++;
            if (box.left < pager.left - 0.5 || box.right > pager.right + 0.5 || box.top < pager.top - 0.5 || box.bottom > pager.bottom + 0.5) wrong.push(`${slot.dataset.key} is cut by the screen's edge`);
            const name = slot.querySelector(".name");
            const mark = slot.querySelector(".launch > .mark, .launch > .tile").getBoundingClientRect();
            const words = name.getBoundingClientRect();
            if (words.height > parseFloat(getComputedStyle(name).lineHeight) * 1.5) wrong.push(`${slot.dataset.key}: its name is on more than one line`);
            if (words.bottom > box.bottom + 0.5 || mark.top < box.top - 0.5) wrong.push(`${slot.dataset.key}: its mark or name is outside its cell`);
        }
        if (!inFront) wrong.push("no icon is on the screen in front");
        return wrong;
    });

/** A long-press with the mouse on something in sight: down, and held until the page is in edit mode. The button stays DOWN. In edit mode already: down, at once. */
const holdDown = async (t, selector, what) => {
    const at = await seen(t, selector, what);
    if (!at) return null;
    const was = await mode(t.page);
    await t.page.mouse.move(at.x, at.y);
    const from = Date.now();
    await t.page.mouse.down();
    const edit = await until(t.page, () => document.getElementById("launcher").dataset.mode === "edit");
    return { ...at, edit, took: Date.now() - from, was };
};
/** Where a cell stands once it has come to rest (a cell that makes room slides to its new place). */
const cellAtRest = (page, key) =>
    page.evaluate(async (key) => {
        const slot = document.querySelector(`#track .slot[data-key="${key}"]`);
        let last = slot.getBoundingClientRect();
        for (let n = 0, still = 0; n < 240 && still < 2; n++) {
            await new Promise((done) => requestAnimationFrame(done));
            const now = slot.getBoundingClientRect();
            still = Math.abs(now.left - last.left) < 0.01 && Math.abs(now.top - last.top) < 0.01 ? still + 1 : 0;
            last = now;
        }
        return { x: last.left + last.width / 2, y: last.top + last.height / 2 };
    }, key);
/**
 * The icon in the air is brought over the middle of another and held there, until that one shows it would take it
 * in. An icon reached by its side from another row makes room first: it steps aside. The pointer then goes to where
 * it stands now, as a hand does, and comes to its middle along its own row.
 */
const holdOver = async (t, key) => {
    let aim = { x: 0, y: 0 };
    for (let n = 0; n < 4; n++) {
        aim = await cellAtRest(t.page, key);
        await t.page.mouse.move(aim.x, aim.y, { steps: 12 });
        const came = await t.page
            .waitForFunction(
                ([key, x, y]) => {
                    const slot = document.querySelector(`#track .slot[data-key="${key}"]`);
                    if (slot.classList.contains("onto")) return "onto";
                    const box = slot.getBoundingClientRect();
                    return x < box.left || x > box.right || y < box.top || y > box.bottom ? "aside" : false;
                },
                [key, aim.x, aim.y],
                { timeout: 5000 },
            )
            .then(
                (said) => said.jsonValue(),
                () => "never",
            );
        if (came === "onto") return { ...aim, onto: true, tries: n + 1 };
        if (came === "never") break;
    }
    return { ...aim, onto: false };
};
/** For a step that failed with an icon in the air: what the page says of it. */
const inTheAir = (page, key, aimed) =>
    page.evaluate(
        ([key, aimed]) => {
            const cell = document.querySelector(`#track .slot[data-key="${key}"]`).getBoundingClientRect();
            const ghost = document.querySelector(".lx-air .ghost")?.getBoundingClientRect();
            const launcher = document.getElementById("launcher");
            return `mode ${launcher.dataset.mode}, in the air: ${launcher.dataset.drag ?? "nothing"}, its copy ${ghost ? `at ${Math.round(ghost.left)},${Math.round(ghost.top)}` : "is not there"}, aimed at ${Math.round(aimed.x)},${Math.round(aimed.y)}, the cell is at ${Math.round(cell.left)}..${Math.round(cell.right)} x ${Math.round(cell.top)}..${Math.round(cell.bottom)}, the order ${[...document.querySelectorAll("#track .slot")].map((slot) => `${slot.dataset.key}${slot.classList.contains("lifted") ? "^" : ""}@${Math.round(slot.getBoundingClientRect().left)}`).join(" ")}`;
        },
        [key, aimed],
    );
/** A place on the screen in front where nothing stands. */
const emptySpace = (page) =>
    page.evaluate(() => {
        const pager = document.getElementById("pager").getBoundingClientRect();
        const x = pager.left + pager.width / 2;
        const y = pager.bottom - 60;
        const hit = document.elementFromPoint(x, y);
        return { x, y, empty: Boolean(hit) && !hit.closest(".slot") && Boolean(hit.closest("#pager")) };
    });
export const badgesShown = (page) => page.evaluate(() => [...document.querySelectorAll("#track .slot")].filter((slot) => getComputedStyle(slot.querySelector(".badge")).display !== "none").map((slot) => slot.dataset.key));
const focused = (page) => page.evaluate(() => document.activeElement?.closest(".slot")?.dataset.key ?? document.activeElement?.id ?? null);
/** Held at the pager's right edge with the button down, until the next screen is in front; then the pointer is taken to the screen's middle. */
const toNextScreen = async (t, to, key) => {
    const pager = await boxOf(t.page, "#pager");
    await t.page.mouse.move(pager.right - 8, pager.top + pager.height / 2, { steps: 12 });
    const came = await onScreen(t.page, to);
    await t.page.mouse.move(pager.left + pager.width / 2, pager.top + pager.height / 2, { steps: 8 });
    // (The icon in the air has its place on the screen that came.)
    const there = await until(
        t.page,
        (key) => {
            const cell = document.querySelector(`#track .slot[data-key="${key}"]`).getBoundingClientRect();
            const pager = document.getElementById("pager").getBoundingClientRect();
            return cell.left >= pager.left - 0.5 && cell.right <= pager.right + 0.5;
        },
        key,
    );
    return came && there;
};

// ---------------------------------------------------------------------------------------------------------
// THE WIDE WALK: a mouse and a keyboard, 1280 wide. It starts from a new person's launcher: every app on one page,
// in the store's order, no folder.
// ---------------------------------------------------------------------------------------------------------
export async function wide(t) {
    const { page, check } = t;
    // (How many times a layout was handed to be kept, counted through a reload of the page too.)
    let lost = 0;
    const keeps = async () => (await t.keeps()) + lost;
    const reload = async (had) => {
        await t.reload();
        lost = had - (await t.keeps());
    };
    const first = await order(page);
    const plain = (keys) => keys.filter((key) => !isFolderKey(key) && key !== t.store);
    if (t.start) check(same(first, t.start), `the person's apps are on the screen in the store's order (${first.join(" ")})`);
    check(first.includes(t.store) && first.every((key) => !isFolderKey(key)) && same(await screensOf(page), [first]), "a new person's apps are one page of icons, the App Store among them");
    const names = await page.evaluate(() => Object.fromEntries([...document.querySelectorAll("#track .slot")].map((slot) => [slot.dataset.key, slot.querySelector(".name").textContent])));
    check(first.every((key) => names[key] === t.names[key]), `each icon is called by its app's name (${JSON.stringify(first.filter((key) => names[key] !== t.names[key]).map((key) => [key, names[key]]))})`);
    let cut = await nothingCut(page);
    check(cut.length === 0, `nothing is cut, and nothing scrolls sideways but the screens ${cut.join("; ")}`);
    const row = await page.evaluate(() => [...document.querySelectorAll("#track .slot")].slice(0, 9).map((slot) => Math.round(slot.getBoundingClientRect().top)));
    check(row.length < 9 || (row.slice(0, 8).every((top) => top === row[0]) && row[8] > row[0]), "eight icons across, the ninth starts the second row");
    check((await cellOf(page, first[0])).width <= 136.5, "an icon's cell is no wider than the largest cell (136)");
    const placed = await cellsMoved(page, "#track");
    check(placed.cells === first.length && placed.moved.length === 0, `no icon's cell is moved by a transform: each is placed by where it stands (${placed.cells} cells; moved by one: ${placed.moved.join(" ") || "none"})`);
    check((await keeps()) === 0, "nothing has been handed to be kept");
    const [a, b, c] = first;

    // ---- a mouse over an icon: its tip ----
    const tipped = plain(first).find((key) => t.lines[key]);
    let at = await seen(t, icon(tipped), `${t.names[tipped]}'s icon`);
    if (at) {
        await page.mouse.move(at.x, at.y);
        const shown = await tipShown(page);
        check(shown && (await page.evaluate(() => document.getElementById("lx-tip").textContent)) === t.lines[tipped], `the mouse over ${t.names[tipped]} shows a tip with its one line`);
        check(Boolean(await seen(t, "#lx-tip", "the tip", false)), "the tip is whole on the screen");
        await t.picture("tooltip");
        await page.mouse.move(at.x, 700);
        check(await until(page, () => document.getElementById("lx-tip").hidden), "the tip goes when the mouse leaves");
        // (And when it leaves the home screen altogether, in one move: to the bar above it.)
        await page.mouse.move(at.x, at.y);
        const again = await tipShown(page);
        await page.mouse.move(at.x, 8);
        check(again && (await until(page, () => document.getElementById("lx-tip").hidden)), "and when the mouse goes from the icon straight to the bar above the home screen");
    }

    // ---- a click opens; the way back returns ----
    const opened = plain(first)[1];
    if (await pressOn(t, icon(opened), `${t.names[opened]}'s icon`)) {
        check(await t.isOpen(opened), `a click on ${t.names[opened]} opens it`);
        await t.back();
        check(Boolean(await seen(t, icon(opened), `${t.names[opened]}'s icon, back on the screen`)), "the way back returns to the icons");
    }

    // ---- a press that moves is not a long-press ----
    at = await seen(t, icon(c), `${t.names[c]}'s icon`);
    const beside = await boxOf(page, icon(first[3]));
    if (at) {
        await page.mouse.move(at.x, at.y);
        await page.mouse.down();
        await page.mouse.move(beside.x, beside.y, { steps: 4 });
        // (The one wait on a clock in this walk: it shows that something does NOT happen after the half second.)
        await page.waitForTimeout(800);
        check((await mode(page)) === "normal", "a press that moves away before the half second does not start edit mode");
        await page.mouse.up();
        check(!(await t.anyOpen()), "and opens nothing");
    }

    // ---- a long-press: edit mode. "Done" leaves it. ----
    let down = await holdDown(t, icon(c), `${t.names[c]}'s icon`);
    if (down) {
        check(down.edit && down.took >= 400, `a press held still starts edit mode after about half a second (${down.took} ms)`);
        await page.mouse.up();
        check((await mode(page)) === "edit" && !(await t.anyOpen()), "letting go leaves edit mode on, and opens nothing");
        const turns = await page.evaluate(
            async ([one, other]) => {
                const wig = (key) => document.querySelector(`#track .slot[data-key="${key}"] .wig`);
                const before = getComputedStyle(wig(one)).transform;
                await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(done))));
                const x = getComputedStyle(wig(one));
                const y = getComputedStyle(wig(other));
                return { moves: before !== x.transform && x.animationIterationCount === "infinite" && x.animationPlayState === "running", apart: x.animationName !== y.animationName || x.animationDelay !== y.animationDelay };
            },
            [a, b],
        );
        check(turns.moves, "the icons wiggle (an icon's turn changes from one moment to the next, and goes on)");
        check(turns.apart, "neighbours wiggle out of step");
        const badges = await badgesShown(page);
        check(same(badges, first.filter((key) => key !== t.store)), `each app has its badge, and the App Store has none (${badges.length} of ${first.length})`);
        check(Boolean(await seen(t, `#track .slot[data-key="${opened}"] .badge`, `${t.names[opened]}'s badge`)), "a badge is in sight and can be pressed");
        if (await pressOn(t, icon(opened), `${t.names[opened]}'s icon, in edit mode`)) check(!(await t.anyOpen()), "a press on an app in edit mode opens nothing");
        const presses = await page.evaluate(() => [...document.querySelectorAll("#launcher .press")].filter((node) => !node.closest("[hidden]")).map((node) => node.textContent));
        check(same(presses, ["Done"]), `edit mode has one press, "Done" (${JSON.stringify(presses)})`);
        await t.picture("wiggle");
        await pressOn(t, "#done", `"Done"`);
        check((await mode(page)) === "normal" && (await page.evaluate(() => document.getElementById("done").hidden)), `"Done" leaves edit mode`);
        check((await keeps()) === 0, "nothing was arranged: nothing is handed to be kept");
    }

    // ---- a drag moves an icon; the others make room; the order is kept WHEN THE PERSON IS DONE, not at the drop ----
    let now = first.slice();
    const cell = await cellOf(page, a);
    const second = await cellOf(page, b);
    const third = await cellOf(page, c);
    down = await holdDown(t, icon(a), `${t.names[a]}'s icon`);
    if (down) {
        const heard = await easedOf(page, b);
        // (The same press goes on: long-press, then move. To the far side of the third.)
        await page.mouse.move(third.left + third.width * 0.86, third.y, { steps: 24 });
        const made = (await restsAt(page, b, cell.left)) && (await restsAt(page, c, second.left));
        check(made, `as ${t.names[a]} is dragged past them, ${t.names[b]} and ${t.names[c]} move over to make room`);
        const eased = await heard.jsonValue();
        check(eased.includes("left"), `and ${t.names[b]} slides there: its cell's place is eased, not set at once (eased of the cell: ${eased.join(" ") || "nothing"})`);
        const ghost = await boxOf(page, ".lx-air .ghost");
        check(Boolean(ghost) && Math.abs(ghost.x - (third.left + third.width * 0.86)) < third.width / 2 + 1 && Math.abs(ghost.y - third.y) < third.height / 2 + 1, "the icon follows the pointer");
        check(same(await order(page), now), "while it is in the air the document's order is the layout's (only the places change)");
        await t.picture("dragging");
        await page.mouse.up();
        now = [b, c, a, ...first.slice(3)];
        check(same(await order(page), now), `dropped, ${t.names[a]} is third`);
        check(await noGhost(page), "the icon in the air has landed");
        check((await keeps()) === 0, "a drop hands nothing to be kept");
        await pressOn(t, "#done", `"Done"`);
        check((await keeps()) === 1, `"Done" hands the layout to be kept, once (${await keeps()})`);
        await reload(1);
        check(same(await order(page), now), "after a reload the order is the same");
        check((await mode(page)) === "normal", "and edit mode is not kept (it is this screen's, not the layout's)");
    }

    // ---- the second button of a mouse: edit mode ----
    at = await seen(t, icon(b), `${t.names[b]}'s icon`);
    if (at) {
        await page.mouse.click(at.x, at.y, { button: "right" });
        check((await mode(page)) === "edit" && !(await t.anyOpen()), "the mouse's second button on an icon starts edit mode, and opens nothing");
        await page.keyboard.press("Escape");
        check((await mode(page)) === "normal" && (await keeps()) === 1, "Escape leaves edit mode; nothing was arranged, nothing is handed to be kept");
    }

    // ---- an app dragged ONTO an app: a folder of the two, its name ready to type ----
    const [inner, outer] = plain(now).slice(3, 5);
    let folder = null;
    down = await holdDown(t, icon(inner), `${t.names[inner]}'s icon`);
    if (down) {
        const shows = await holdOver(t, outer);
        check(shows.onto, `held over ${t.names[outer]}, it shows it would take ${t.names[inner]} in ${shows.onto ? "" : `(${await inTheAir(page, outer, shows)})`}`);
        await t.picture("onto");
        await page.mouse.up();
        folder = (await order(page)).find(isFolderKey) ?? null;
        check(Boolean(folder) && !(await order(page)).includes(inner) && !(await order(page)).includes(outer), "dropped there, a folder stands where the two were, and neither is an icon of its own");
        const field = await page.evaluate(() => {
            const name = document.getElementById("folder-name");
            return { open: !document.getElementById("folder").hidden, focused: document.activeElement === name, value: name.value, from: name.selectionStart, to: name.selectionEnd };
        });
        check(field.open && field.focused && field.value === "Folder" && field.from === 0 && field.to === 6, `the new folder is open and its name, "Folder", is ready to be typed over (${JSON.stringify(field)})`);
        check(Boolean(await seen(t, "#folder-name", "the folder's name")), "the name is in sight");
        check(same(await inFolderOrder(page), [outer, inner]), `it holds the two: ${t.names[outer]}, then ${t.names[inner]}`);
        const inside = await cellsMoved(page, "#folder-grid");
        check(inside.cells === 2 && inside.moved.length === 0, `in the open folder too no cell is moved by a transform (${inside.cells} cells; moved by one: ${inside.moved.join(" ") || "none"})`);
        // ---- it is named ----
        await page.keyboard.type("Money");
        check((await page.evaluate(() => document.getElementById("folder-name").value)) === "Money", "typing names it");
        const outside = await page.evaluate(() => {
            const panel = document.getElementById("folder-panel").getBoundingClientRect();
            const x = panel.left / 2;
            const y = panel.top + panel.height / 2;
            return { x, y, scrim: document.elementFromPoint(x, y)?.id === "folder-scrim" };
        });
        check(outside.scrim, "the screen beside the open folder is dimmed ground");
        await page.mouse.click(outside.x, outside.y);
        check(await page.evaluate(() => document.getElementById("folder").hidden), "a press beside the folder closes it");
        check((await labelOf(page, folder)) === "Money", "the folder on the screen is called Money");
        const marks = await page.evaluate((id) => [...document.querySelectorAll(`#track .slot[data-key="${id}"] .tile .mark`)].length, folder);
        check(marks === 2, `its icon shows the marks of what it holds (${marks})`);
        check((await badgesShown(page)).includes(folder) === false, "a folder has no badge");
        now = (await order(page)).slice();

        // ---- an app is dragged out of the folder ----
        if (await pressOn(t, icon(folder), "the folder Money")) {
            const came = await until(page, () => !document.getElementById("folder").hidden);
            check(came && Boolean(await seen(t, inFolder(inner), `${t.names[inner]}, in the open folder`)) && Boolean(await seen(t, inFolder(outer), `${t.names[outer]}, in the open folder`)), `a press opens the folder: the two are in it ${came ? "" : `(it did not open: mode ${await mode(page)}, the keyboard on ${await focused(page)})`}`);
            await t.picture("folder");
            const panel = await boxOf(page, "#folder-panel");
            down = await holdDown(t, inFolder(inner), `${t.names[inner]}, in the open folder`);
            if (down) {
                await page.mouse.move(panel.right + 90, panel.y, { steps: 12 });
                check(await until(page, () => document.getElementById("folder").dataset.gone === "1" || document.getElementById("folder").hidden), "held outside the folder, the folder closes and the app is over the screen");
                const last = await cellOf(page, now[now.length - 1]);
                await page.mouse.move(last.x + last.width, last.y, { steps: 12 });
                await restsAt(page, inner, last.left + last.width);
                await page.mouse.up();
                now = [...now, inner];
                check(same(await order(page), now), `dropped on the screen, ${t.names[inner]} is an icon of its own, the last of the page`);
                check((await labelOf(page, folder)) === "Money", "the folder keeps its name");
                await noGhost(page);
                check(Boolean(await seen(t, icon(inner), `${t.names[inner]}'s icon, on the screen`)), `${t.names[inner]} is in sight on the screen`);
            }
        }

        // ---- Escape while an icon is in the air: it goes back ----
        at = await seen(t, icon(now[0]), `${t.names[now[0]]}'s icon`);
        const far = await cellOf(page, now[4]);
        if (at) {
            await page.mouse.move(at.x, at.y);
            await page.mouse.down();
            await page.mouse.move(far.x + far.width * 0.4, far.y, { steps: 12 });
            const lifted = (await until(page, () => Boolean(document.querySelector(".lx-air .ghost")))) && (await restsAt(page, now[1], at.x - far.width / 2));
            await page.keyboard.press("Escape");
            const back = (await noGhost(page)) && (await restsAt(page, now[0], at.x - far.width / 2)) && same(await order(page), now);
            check(lifted && back, "Escape while an icon is in the air puts it back where it was");
            await page.mouse.up();
            check((await mode(page)) === "edit" && !(await t.anyOpen()), "and letting go afterwards moves nothing and opens nothing");
            check(same(await order(page), now), "the order is as it was");
        }

        // ---- an app dropped onto the folder: it is the folder's last ----
        down = await holdDown(t, icon(inner), `${t.names[inner]}'s icon`);
        if (down) {
            const shows = await holdOver(t, folder);
            check(shows.onto, `held over the folder, the folder shows it would take the app in ${shows.onto ? "" : `(${await inTheAir(page, folder, shows)})`}`);
            await page.mouse.up();
            now = now.filter((key) => key !== inner);
            check(same(await order(page), now) && (await page.evaluate(() => document.getElementById("folder").hidden)), "dropped there, the app is no longer an icon of its own, and the folder does not open by itself");
            await noGhost(page);
        }
        // ---- inside the folder, by the keyboard: Space picks up, an arrow moves, Space puts down ----
        if (await pressOn(t, icon(folder), "the folder Money")) {
            check(same(await inFolderOrder(page), [outer, inner]), `the folder holds ${t.names[outer]}, then ${t.names[inner]}`);
            check((await focused(page)) === outer, "the folder's first app has the keyboard");
            await page.keyboard.press("Space");
            check(await page.evaluate((key) => document.querySelector(`#folder-grid .slot[data-key="${key}"]`).classList.contains("held"), outer), "Space picks it up");
            await page.keyboard.press("ArrowRight");
            await page.keyboard.press("Space");
            check(same(await inFolderOrder(page), [inner, outer]), "the right arrow moves it one place on inside the folder, and Space puts it down there");
            check(!(await page.evaluate(() => document.getElementById("folder").hidden)), "put down, the folder is still open");
            await page.keyboard.press("Escape");
            check(await page.evaluate(() => document.getElementById("folder").hidden), "Escape closes the folder");
        }
        // ---- a press on empty space leaves edit mode, and the layout is handed to be kept: once ----
        const space = await emptySpace(page);
        check(space.empty && (await mode(page)) === "edit", "there is empty space on the screen, and edit mode is on");
        await page.mouse.click(space.x, space.y);
        check((await mode(page)) === "normal", "a press on empty space leaves edit mode");
        check((await keeps()) === 2, `all that was arranged since is handed to be kept once (${await keeps()})`);
        await reload(2);
        check(same(await order(page), now) && (await labelOf(page, folder)) === "Money", "after a reload the folder is there, called Money");
        if (await pressOn(t, icon(folder), "the folder Money")) {
            check(same(await inFolderOrder(page), [inner, outer]), "and holds the two in the order they were left in");
            await page.keyboard.press("Escape");
        }
    }

    // ---- held at the screen's edge with an icon in the air: a new page; and the next screen, for the next icon ----
    const [x, y] = now;
    down = await holdDown(t, icon(x), `${t.names[x]}'s icon`);
    if (down) {
        const half = await cellOf(page, now[1]);
        await page.mouse.move(half.x, half.y + half.height, { steps: 6 });
        check(await toNextScreen(t, 1, x), "an icon held at the right edge of the last screen: a new page comes");
        await page.mouse.up();
        await noGhost(page);
        check(same(await screensOf(page), [now.slice(1), [x]]), `dropped there, ${t.names[x]} is the one icon of the second page`);
        check(same(await dotsNow(page), [false, true]), "the dots show two pages, the second in front");
        if (await pressOn(t, "#dots .dot:nth-child(1)", "the first dot")) await onScreen(page, 0);
        down = await holdDown(t, icon(y), `${t.names[y]}'s icon`);
        if (down) {
            check(await toNextScreen(t, 1, y), "the next icon held at the right edge: the second screen comes");
            await page.mouse.up();
            await noGhost(page);
            now = now.slice(2);
            check(same(await screensOf(page), [now, [x, y]]), `dropped there, ${t.names[y]} stands after ${t.names[x]} on the second page`);
        }
        await pressOn(t, "#done", `"Done"`);
        check((await mode(page)) === "normal" && (await keeps()) === 3, `"Done": the two pages are handed to be kept, once (${await keeps()})`);
        await t.picture("page-two");
    }

    // ---- the screens: by the dots, by the arrow keys, by a sideways scroll ----
    if (await pressOn(t, "#dots .dot:nth-child(1)", "the first dot")) {
        check((await onScreen(page, 0)) && Boolean(await seen(t, icon(now[0]), "the first screen's first icon")), "the first dot brings the first screen");
        check(same(await dotsNow(page), [true, false]), "the dots show the first screen");
        await page.keyboard.press("ArrowRight");
        check((await onScreen(page, 1)) && Boolean(await seen(t, icon(x), `${t.names[x]}, on the second screen`)), "the right arrow key brings the second screen");
        await page.keyboard.press("ArrowLeft");
        check(await onScreen(page, 0), "the left arrow key brings the first");
        await page.mouse.move(640, 500);
        await page.mouse.wheel(700, 0);
        check(await onScreen(page, 1), "a sideways scroll (two fingers on a pad) brings the second, and it stops on the screen");
        await page.mouse.wheel(-700, 0);
        check(await onScreen(page, 0), "and back");
    }

    // ---- search: one flat screen of what matches, whatever page or folder it is in ----
    if (await pressOn(t, "#find", "the search field")) {
        const typed = t.names[inner].slice(0, 3).toLowerCase();
        // (The layout's order: the first page with the folder's apps where the folder stands, then the second page.)
        const flat = [...now.flatMap((key) => (key === folder ? [inner, outer] : [key])), x, y];
        const want = flat.filter((key) => t.names[key].toLowerCase().includes(typed));
        await page.keyboard.type(typed);
        const hits = await page.evaluate(() => [...document.querySelectorAll("#found .slot")].map((slot) => slot.dataset.key));
        check(same(hits, want) && want.includes(inner), `"${typed}" finds ${want.map((key) => t.names[key]).join(", ")}: ${t.names[inner]} is inside the folder (${JSON.stringify(hits)})`);
        check(Boolean(await seen(t, `#found .slot[data-key="${inner}"] .launch`, `${t.names[inner]}, found`)), `${t.names[inner]} is in sight`);
        check(await page.evaluate(() => getComputedStyle(document.getElementById("pager")).visibility === "hidden" && getComputedStyle(document.getElementById("dots")).visibility === "hidden"), "the pages and their dots are out of sight while searching");
        await t.picture("search");
        await page.keyboard.press("Enter");
        check(await t.isOpen(want[0]), `Enter opens the first app found (${t.names[want[0]]})`);
        await t.back();
        await pressOn(t, "#find", "the search field");
        for (let n = 0; n < typed.length; n++) await page.keyboard.press("Backspace");
        check((await page.evaluate(() => document.getElementById("found").hidden)) && Boolean(await seen(t, icon(now[0]), "the first icon, back on its page")), "clearing the field brings the pages back");
        await page.keyboard.type(typed);
        const found = await until(page, () => !document.getElementById("found").hidden);
        await page.keyboard.press("Escape");
        check(found && (await page.evaluate(() => document.getElementById("find").value === "" && document.getElementById("found").hidden)) && Boolean(await seen(t, icon(now[0]), "the first icon, back on its page")), "Escape clears what was typed, and the pages are back");
    }

    // ---- the App Store: an icon like any other; "Add" there puts an app at the end of the last page ----
    if ((await toScreenOf(t, t.store)) && (await pressOn(t, icon(t.store), "the App Store's icon"))) {
        check(await t.storeOpen(), "the App Store's icon opens the store's list");
        check(await t.addInStore(t.addable), `"Add" beside ${t.names[t.addable]} is pressed, and it is one of the person's apps`);
        await t.storeBack();
        check(same(await screensOf(page), [now, [x, y, t.addable]]), `${t.names[t.addable]} is at the end of the last page`);
        check((await labelOf(page, t.addable)) === t.names[t.addable], "under its own name");
        await pressOn(t, "#dots .dot:nth-child(2)", "the second dot");
        check((await onScreen(page, 1)) && Boolean(await seen(t, icon(t.addable), `${t.names[t.addable]}, on the last screen`)), "and is in sight there, after the others");
        check((await keeps()) === 3, "an app that came hands nothing to be kept");

        // ---- the badge, then "Remove" ----
        down = await holdDown(t, icon(t.addable), `${t.names[t.addable]}'s icon`);
        if (down) {
            await page.mouse.up();
            await pressOn(t, `#track .slot[data-key="${t.addable}"] .badge`, `${t.names[t.addable]}'s badge`);
            const asked = await page.evaluate(() => [...document.querySelectorAll("#confirm button")].map((button) => button.textContent.trim()));
            check(Boolean(await seen(t, "#confirm-go", `"Remove"`)) && same(asked, ["Remove"]) && (await order(page)).includes(t.addable), `the badge asks at the icon, with one press, "Remove"; nothing is removed yet`);
            await t.picture("remove");
            await pressOn(t, "#confirm-go", `"Remove"`);
            // (Looked at as soon as the press is made: the store has not answered yet, here or on a network.)
            check(await page.evaluate((key) => !document.querySelector(`#track .slot[data-key="${key}"]`), t.addable), `"Remove" takes ${t.names[t.addable]}'s icon away at once: it does not wait for the store's word`);
            check((await until(page, (key) => !document.querySelector(`#track .slot[data-key="${key}"]`), t.addable)) && same(await screensOf(page), [now, [x, y]]), `"Remove" takes ${t.names[t.addable]} off the screens`);
            check(await t.removed(t.addable), "and out of the person's apps");
            await page.keyboard.press("Escape");
            check((await mode(page)) === "normal", "Escape leaves edit mode");
            check((await keeps()) === 3, "the layout is what was kept already: nothing is handed to be kept again");
        }
        // ---- the badge asks; a press elsewhere is "no" ----
        down = await holdDown(t, icon(x), `${t.names[x]}'s icon`);
        if (down) {
            await page.mouse.up();
            await pressOn(t, `#track .slot[data-key="${x}"] .badge`, `${t.names[x]}'s badge`);
            const asked = Boolean(await seen(t, "#confirm-go", `"Remove"`));
            await pressOn(t, icon(y), `${t.names[y]}'s icon, while "Remove" is asked`);
            check(asked && (await page.evaluate(() => document.getElementById("confirm").hidden)) && (await mode(page)) === "edit" && (await order(page)).includes(x) && !(await t.anyOpen()), `a press elsewhere (on another icon) is "no": nothing is removed, nothing opens, and edit mode stays`);
            await pressOn(t, `#track .slot[data-key="${x}"] .badge`, `${t.names[x]}'s badge, again`);
            const space = await emptySpace(page);
            await page.mouse.click(space.x, space.y);
            check((await page.evaluate(() => document.getElementById("confirm").hidden)) && (await mode(page)) === "normal" && (await order(page)).includes(x), `a press on empty space is "no" too, and leaves edit mode: nothing is removed`);
        }
    }

    // ---- the keyboard: Tab to an icon, arrows among them, Enter opens; Space picks up, arrows move, Space puts down ----
    await pressOn(t, "#dots .dot:nth-child(1)", "the first dot");
    await onScreen(page, 0);
    if (await pressOn(t, "#find", "the search field")) {
        // (WebKit, as macOS sets it, gives Tab to fields only and Option-Tab to every control.)
        const tab = t.engine === "webkit" ? "Alt+Tab" : "Tab";
        await page.keyboard.press(tab);
        check((await focused(page)) === now[0], `${tab} from the search field goes to the first icon (${await focused(page)})`);
        await page.keyboard.press(tab);
        check((await focused(page)) === now[1], `${tab} again, to the second`);
        await page.keyboard.press("ArrowRight");
        check((await focused(page)) === now[2], "the right arrow goes to the icon beside");
        if (now.length > 10) {
            await page.keyboard.press("ArrowDown");
            check((await focused(page)) === now[10], `the down arrow to the one below (${await focused(page)})`);
            await page.keyboard.press("ArrowUp");
        }
        check((await focused(page)) === now[2], "and the up arrow back");
        const key = now[2];
        if (!isFolderKey(key) && key !== t.store) {
            await page.keyboard.press("Enter");
            check(await t.isOpen(key), `Enter opens the icon in focus (${t.names[key]})`);
            await t.back();
            await pressOn(t, "#find", "the search field");
            for (let n = 0; n < 3; n++) await page.keyboard.press(tab);
        }
        check((await focused(page)) === key, "the keyboard is on the same icon again");
        await page.keyboard.press("Space");
        check((await mode(page)) === "edit" && (await page.evaluate((key) => document.querySelector(`#track .slot[data-key="${key}"]`).classList.contains("held"), key)), "Space picks the icon up (edit mode, the icon raised)");
        await page.keyboard.press("ArrowRight");
        await page.keyboard.press("Space");
        now = [now[0], now[1], now[3], now[2], ...now.slice(4)];
        check(same(await screensOf(page), [now, [x, y]]), "the right arrow moves it one place on, and Space puts it down there");
        check((await focused(page)) === key, "the keyboard is still on the icon");
        await page.keyboard.press("Escape");
        check((await mode(page)) === "normal" && (await keeps()) === 4, `Escape leaves edit mode, and the layout is handed to be kept (${await keeps()})`);
        // ---- a folder is picked up and put down like an app: the Space bar does not open it ----
        if (folder) {
            const from = now.indexOf(key), to = now.indexOf(folder);
            for (let n = 0; n < Math.abs(to - from); n++) await page.keyboard.press(to > from ? "ArrowRight" : "ArrowLeft");
            const shut = () => page.evaluate(() => document.getElementById("folder").hidden);
            const there = (await focused(page)) === folder;
            await page.keyboard.press("Space");
            check(there && (await mode(page)) === "edit" && (await page.evaluate((key) => document.querySelector(`#track .slot[data-key="${key}"]`).classList.contains("held"), folder)) && (await shut()), "Space on a folder picks it up as it does an app: the folder does not open");
            await page.keyboard.press("Space");
            check((await shut()) && same(await screensOf(page), [now, [x, y]]) && (await focused(page)) === folder, "Space puts it down where it was, and the folder does not open");
            await page.keyboard.press("Escape");
            check((await mode(page)) === "normal" && (await keeps()) === 4, "the folder was put down where it was: nothing is handed to be kept");
        }
    }

    // ---- with no network: the icons stay and can be moved; "Remove" is not offered ----
    if (t.offline) {
        await t.offline(true);
        check(same(await screensOf(page), [now, [x, y]]), "with no network the apps last seen stay where they are");
        down = await holdDown(t, icon(now[0]), `${t.names[now[0]]}'s icon`);
        if (down) {
            const next = await cellOf(page, now[1]);
            check(same(await badgesShown(page), []), "no badge: Remove is not offered");
            await page.mouse.move(next.left + next.width * 0.86, next.y, { steps: 12 });
            await restsAt(page, now[1], down.x - next.width / 2);
            await page.mouse.up();
            now = [now[1], now[0], ...now.slice(2)];
            check(same(await screensOf(page), [now, [x, y]]), "an icon is moved all the same");
            await noGhost(page);
            await pressOn(t, "#done", `"Done"`);
        }
        await t.offline(false);
        check(same(await screensOf(page), [now, [x, y]]), "with the network back the layout is as it was left");
    }
    cut = await nothingCut(page);
    check(cut.length === 0, `at the end nothing is cut ${cut.join("; ")}`);
    check(t.errors.length === 0, `no error in the page ${t.errors.join(" | ")}`);
    return { folder, inner, outer };
}

// ---------------------------------------------------------------------------------------------------------
// THE PHONE'S WALK: 390 wide. A sideways scroll pages and snaps; in Chromium, an injected finger too. It makes its
// own second page and folder where the launcher has none yet.
// ---------------------------------------------------------------------------------------------------------
export async function phone(t) {
    const { page, check } = t;
    const tops = await page.evaluate(() => [...document.querySelectorAll("#track .slot")].slice(0, 5).map((slot) => Math.round(slot.getBoundingClientRect().top)));
    check(tops[0] === tops[3] && tops[4] > tops[0], "four icons across, the fifth starts the second row");
    let cut = await nothingCut(page);
    check(cut.length === 0, `nothing is cut, and nothing scrolls sideways but the screens ${cut.join("; ")}`);
    check(Boolean(await seen(t, "#find", "the search field")), "the search field is in sight");
    const kept = await t.keeps();

    // ---- a second page, where there is none: an icon held at the right edge ----
    if ((await screensOf(page)).length < 2) {
        const [first] = await order(page);
        const down = await holdDown(t, icon(first), `${t.names[first]}'s icon`);
        if (down) {
            check(down.edit && down.took >= 400, `a long-press starts edit mode (${down.took} ms)`);
            const below = await cellOf(page, first);
            await page.mouse.move(below.x + below.width, below.y + below.height, { steps: 6 });
            check(await toNextScreen(t, 1, first), "an icon held at the right edge of the phone's screen: a new page comes");
            await page.mouse.up();
            await noGhost(page);
            check(same((await screensOf(page))[1], [first]), `dropped there, ${t.names[first]} is on the second page`);
            check(Boolean(await seen(t, "#done", `"Done"`)) && Boolean(await seen(t, "#find", "the search field, beside it")), `edit mode at 390: "Done" and the search field are both in sight`);
            await pressOn(t, "#done", `"Done"`);
            check((await mode(page)) === "normal" && (await t.keeps()) === kept + 1, `"Done" leaves it, and the layout is handed to be kept once`);
        }
        await pressOn(t, "#dots .dot:nth-child(1)", "the first dot");
        await onScreen(page, 0);
    }
    const screens = await screensOf(page);
    check(Boolean(await seen(t, "#dots .dot:nth-child(2)", "the second dot")), "the dots are in sight");

    // ---- a sideways scroll: the next screen, and it stops ON the screen ----
    await page.mouse.move(195, 420);
    await page.mouse.wheel(250, 0);
    check((await onScreen(page, 1)) && Boolean(await seen(t, icon(screens[1][0]), "the second screen's first icon")), "a sideways scroll of 250 of the 390 brings the second screen and stops exactly on it");
    check((await dotsNow(page))[1] === true, "the dots show the second screen");
    await page.mouse.wheel(-250, 0);
    check(await onScreen(page, 0), "and back, to the first");
    const moved = movedFrom(page);
    await page.mouse.wheel(120, 0);
    await moved;
    check(await onScreen(page, 0).then(async (ok) => ok || (await onScreen(page, 1))), "a short scroll does not stop between two screens");
    await pressOn(t, "#dots .dot:nth-child(1)", "the first dot");
    await onScreen(page, 0);

    if (t.engine === "chromium") {
        // ---- a finger (injected: Chromium takes one through its own touch path, so `touch-action` is what decides) ----
        const cdp = await page.context().newCDPSession(page);
        const finger = (type, x, y) => cdp.send("Input.dispatchTouchEvent", { type, touchPoints: type === "touchEnd" ? [] : [{ x, y, id: 1 }] });
        const slide = async (x0, x1, y, steps) => {
            for (let n = 1; n <= steps; n++) await finger("touchMove", x0 + ((x1 - x0) * n) / steps, y);
        };
        const [p, q, r, s] = screens[0];
        // (A swipe from right to left, started ON an icon: the browser pages, the icon is not pressed.)
        const from = await seen(t, icon(s), `${t.names[s] ?? s}'s icon`);
        await finger("touchStart", from.x, from.y);
        await slide(from.x, from.x - 195, from.y, 10);
        const half = await screenNow(page);
        check(half.at > 60 && half.at < 330, `a finger's swipe, started on an icon, drags the screens along (half way: ${Math.round(half.at)} of ${half.wide})`);
        await t.picture("mid-swipe");
        await slide(from.x - 195, from.x - 260, from.y, 4);
        await finger("touchEnd");
        check((await onScreen(page, 1)) && (await mode(page)) === "normal" && !(await t.anyOpen()), "let go, it stops on the second screen; nothing was opened, and edit mode is off");
        const back = await seen(t, icon(screens[1][0]), "an icon of the second screen");
        await finger("touchStart", back.x, back.y);
        await slide(back.x, back.x + 260, back.y, 12);
        await finger("touchEnd");
        check(await onScreen(page, 0), "a swipe the other way brings the first screen");

        // (A finger held still: edit mode. The same finger then moves: the icon is dragged, the screen stays.)
        const third = await seen(t, icon(r), `${t.names[r] ?? r}'s icon`);
        const front = await cellOf(page, p);
        const started = Date.now();
        await finger("touchStart", third.x, third.y);
        check((await until(page, () => document.getElementById("launcher").dataset.mode === "edit")) && Date.now() - started >= 400, "a finger held still on an icon starts edit mode after about half a second");
        await slide(third.x, front.left + front.width * 0.14, third.y, 16);
        const moved = (await restsAt(page, p, front.left + front.width)) && (await screenNow(page)).at === 0;
        check(moved, "the same finger moves on: the icon is dragged (the first two make room) and the screen does not scroll");
        await finger("touchEnd");
        check(same((await order(page)).slice(0, 3), [r, p, q]), "let go at the front, it is first");
        await noGhost(page);
        // (In edit mode a finger that starts on an icon moves the icon, never the page. From the icon's own screen,
        // whatever went before: where the page was turned by what should not have turned it, its dot brings it back.)
        await toScreenOf(t, q);
        const again = await seen(t, icon(q), `${t.names[q] ?? q}'s icon`);
        await finger("touchStart", again.x, again.y);
        await slide(again.x, again.x - 170, again.y, 12);
        const held = await screenNow(page);
        await finger("touchEnd");
        check(held.at === 0, `in edit mode a finger's drag from an icon does not turn the page (${held.at})`);
        await noGhost(page);
        const space = await emptySpace(page);
        await finger("touchStart", space.x, space.y);
        await finger("touchEnd");
        check((await mode(page)) === "normal", "a tap on empty space leaves edit mode");
        await cdp.detach();
    } else {
        console.log(`     no finger can be injected into this engine: the long-presses here are a mouse's`);
    }

    // ---- a folder, made here where there is none; it opens whole on the phone's screen ----
    let folder = (await order(page)).find(isFolderKey);
    if (!folder) {
        const plain = (await screensOf(page))[0].filter((key) => !isFolderKey(key) && key !== t.store);
        const down = await holdDown(t, icon(plain[0]), `${t.names[plain[0]]}'s icon`);
        if (down) {
            const shows = await holdOver(t, plain[1]);
            check(shows.onto, `at 390 too: an app held over another would go into it ${shows.onto ? "" : `(${await inTheAir(page, plain[1], shows)})`}`);
            await page.mouse.up();
            folder = (await order(page)).find(isFolderKey);
            check(Boolean(folder) && Boolean(await seen(t, "#folder-panel", "the open folder")) && Boolean(await seen(t, "#folder-name", "its name")) && Boolean(await seen(t, inFolder(plain[0]), "an app in it")), "the new folder opens whole on the phone's screen, its name in sight");
            await page.keyboard.press("Escape");
            check(await page.evaluate(() => document.getElementById("folder").hidden), "Escape closes the folder just made");
            await pressOn(t, "#done", `"Done"`);
        }
    }
    if (folder && (await pressOn(t, icon(folder), "the folder"))) {
        check(Boolean(await seen(t, "#folder-panel", "the open folder")) && Boolean(await seen(t, "#folder-name", "its name")), "a press opens the folder whole on the phone's screen");
        await t.picture("folder");
        await page.keyboard.press("Escape");
        check(await page.evaluate(() => document.getElementById("folder").hidden), "Escape closes it");
    }
    cut = await nothingCut(page);
    check(cut.length === 0, `at the end nothing is cut ${cut.join("; ")}`);
    check(t.errors.length === 0, `no error in the page ${t.errors.join(" | ")}`);
}

// ---------------------------------------------------------------------------------------------------------
// A DEVICE SET TO REDUCE MOTION: the icons stay still, and the badges alone say edit mode.
// ---------------------------------------------------------------------------------------------------------
export async function calm(t) {
    const { page, check } = t;
    const [one] = await order(page);
    const down = await holdDown(t, icon(one), `${t.names[one]}'s icon`);
    if (!down) return;
    await page.mouse.up();
    const quiet = await page.evaluate(async (key) => {
        const wig = document.querySelector(`#track .slot[data-key="${key}"] .wig`);
        const first = getComputedStyle(wig).transform;
        await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(done))));
        return { name: getComputedStyle(wig).animationName, same: first === getComputedStyle(wig).transform };
    }, one);
    check(down.edit && quiet.name === "none" && quiet.same, `in edit mode nothing wiggles (${JSON.stringify(quiet)})`);
    check((await badgesShown(page)).length > 0, "the badges show the mode");
    // (A hand that slips: down just inside the icon's edge, up just past it, over its neighbour. It went less far
    // than a drag does, so it is a press on the icon it went down on, and not a press on the empty space behind.)
    const cell = await cellOf(page, one);
    await page.mouse.move(cell.right - 2, cell.y);
    await page.mouse.down();
    await page.mouse.move(cell.right + 1, cell.y);
    const ends = await page.evaluate(([x, y]) => [document.elementFromPoint(x - 3, y)?.closest(".slot")?.dataset.key, document.elementFromPoint(x, y)?.closest(".slot")?.dataset.key], [cell.right + 1, cell.y]);
    await page.mouse.up();
    check(ends[0] === one && Boolean(ends[1]) && ends[1] !== one && (await mode(page)) === "edit", `a press that slips over an icon's edge is a press on that icon, not on empty space: the icons are still being arranged (down on ${ends[0]}, up on ${ends[1]})`);
    await pressOn(t, "#done", `"Done"`);
    check((await mode(page)) === "normal", `"Done" leaves it`);
}

// ---------------------------------------------------------------------------------------------------------
// THE LOOK, in the scheme the device is set to (`scheme`: the runner has set it): the page's ground is that
// scheme's, the names can be read on it, and the pictures are taken.
// ---------------------------------------------------------------------------------------------------------
export async function look(t, scheme) {
    const { page, check } = t;
    const seenAs = await page.evaluate(() => {
        const rgb = (text) => (text.match(/[\d.]+/g) ?? []).slice(0, 3).map(Number);
        const light = ([r, g, b]) => (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255;
        const ground = getComputedStyle(document.getElementById("stage")).backgroundColor;
        const name = document.querySelector("#track .slot .name");
        return { ground, groundLight: light(rgb(ground)), nameLight: light(rgb(getComputedStyle(name).color)) };
    });
    check(seenAs.ground === (scheme === "dark" ? "rgb(11, 13, 18)" : "rgb(244, 245, 248)"), `the page is the device's scheme, ${scheme} (${seenAs.ground})`);
    check(Math.abs(seenAs.groundLight - seenAs.nameLight) > 0.5, `an icon's name stands out from the ground (${seenAs.groundLight.toFixed(2)} against ${seenAs.nameLight.toFixed(2)})`);
    await t.picture(`normal-${scheme}`);
    const [one] = await order(page);
    const down = await holdDown(t, icon(one), `${t.names[one] ?? one}'s icon`);
    if (down) {
        await page.mouse.up();
        check(down.edit, "a long-press starts edit mode");
        await t.picture(`wiggle-${scheme}`);
        await pressOn(t, "#done", `"Done"`);
    }
    const folder = (await order(page)).find(isFolderKey);
    if (folder && (await pressOn(t, icon(folder), "a folder"))) {
        check(Boolean(await seen(t, "#folder-panel", "the open folder")), "the folder opens over the screen, whole");
        // (The picture is of the folder open, not of it opening.)
        await until(page, () => document.getElementById("folder-panel").getAnimations().length === 0);
        await t.picture(`folder-${scheme}`);
        await page.keyboard.press("Escape");
        check(await page.evaluate(() => document.getElementById("folder").hidden), "Escape closes it");
    }
    if ((await dotsNow(page)).length > 1 && (await pressOn(t, "#dots .dot:nth-child(2)", "the second dot"))) {
        check(await onScreen(page, 1), "the second dot brings the second screen");
        await t.picture(`page-two-${scheme}`);
        await pressOn(t, "#dots .dot:nth-child(1)", "the first dot");
        await onScreen(page, 0);
    }
}
