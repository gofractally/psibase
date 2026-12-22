// THE PLACES OF HOME'S PAGE, as a walk of the address rule reads them (address-views.mjs on the made-up network,
// address-node.mjs on a chain): each is `{ address, what, shown }` for round-trip.mjs. What is "in front" is read from
// what Home's page DRAWS (its bar, its stage) and from the app's own page in its frame, never from the dock's memory.
//
//   const { home, app, settings, seen, frameOf } = places(page, { names, draws });
//
// `names`: what the bar calls each app the walk goes to ({ tokens: "Wallet" }). `draws(frame, app)`, where the walk knows
// the app's page: the place THE PAGE DRAWS that it is at (a page whose address moved and whose view did not is not
// there); nothing (undefined) for a page the walk does not know: its own address is then all that is read.

/** What Home's page draws now, as a person would read it: the bar's word for where they are, and what the stage shows. */
export const seen = (page) =>
    page.evaluate(() => {
        const drawn = (el) => !!el && !el.hidden && el.getClientRects().length > 0 && getComputedStyle(el).visibility !== "hidden";
        const settings = document.getElementById("settings");
        return {
            bar: (document.getElementById("here")?.innerText ?? "").replace(/\s+/g, " ").trim(),
            home: drawn(document.getElementById("launcher-root")) && !!document.querySelector("#track .slot"),
            settings: drawn(settings),
            // (The section of Settings that is drawn, and whether its list of sections is.)
            section: drawn(settings) ? ([...settings.querySelectorAll(".st-pane")].find(drawn)?.dataset.section ?? "") : "",
            list: drawn(settings) && [...settings.querySelectorAll("[data-settings-go]:not(.st-back)")].some(drawn),
            cover: drawn(document.getElementById("cover")),
            frames: [...document.querySelectorAll("#stage > iframe")].filter(drawn).map((frame) => frame.dataset.app),
            entries: history.length,
        };
    });

export const places = (page, { names, draws }) => {
    /** The frame Home draws for `app`, if it draws one and shows its page (not one that waits for its page's first word). */
    const frameOf = async (app) => {
        const element = await page.$(`#stage > iframe.on[data-app="${app}"]:not([data-waiting])`);
        return (await element?.contentFrame()) ?? undefined;
    };
    /** THE HOME SCREEN: the person's icons on the stage, the bar says Home, and no app's page, no settings, no cover. */
    const home = {
        address: "/",
        what: "the home screen",
        shown: async () => {
            const now = await seen(page);
            return now.home && !now.frames.length && !now.settings && !now.cover && now.bar.endsWith("Home");
        },
    };
    /** AN APP'S PAGE AT `place` OF ITS OWN: the one frame drawn is that app's, its page is at `place` (and draws that it is), and the bar names the app. */
    const app = (name, place = "/") => ({
        address: `/@${name}${place}`,
        what: `${names[name]}'s page at ${place}`,
        shown: async () => {
            const now = await seen(page);
            if (now.home || now.settings || now.cover || now.frames.length !== 1 || now.frames[0] !== name || !now.bar.endsWith(names[name])) return false;
            const frame = await frameOf(name);
            if (!frame || (await frame.evaluate(() => `${location.pathname}${location.search}${location.hash}`)) !== place) return false;
            if (!draws) return true;
            const drawn = await draws(frame, name);
            return drawn === undefined || drawn === place;
        },
    });
    /**
     * SETTINGS, the dock's own page: at its bare address `shows` is what a window of this width shows there (the first
     * section beside the list where it is wide; the list alone on a phone, `shows: ""`); at a section's address, that
     * section.
     */
    const settings = (section, shows = section) => ({
        address: `/#settings${section ? `/${section}` : ""}`,
        what: shows ? `Settings, its section "${shows}"` : "Settings, the list of its sections",
        shown: async () => {
            const now = await seen(page);
            return now.settings && !now.home && !now.frames.length && !now.cover && now.section === shows && (shows !== "" || now.list);
        },
    });
    return { home, app, settings, seen: () => seen(page), frameOf };
};
