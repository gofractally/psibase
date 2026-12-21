// HOW THE DOCK'S PAGE (main.ts) USES THE APPS' BADGES. main.ts is the page itself and is not loaded here: it is read,
// as open-apps-wiring.test.ts reads it. What is followed, shown and raised is held by badges-home.test.ts and the
// tests under it (badge-door, chain-time, badges, notify-core); here, that the page hands the holder what is its
// own, says what it knows at every draw, and draws and takes presses through the holder and nothing else.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const main = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
/** A function of the page's, from its name to the first line that closes it. */
const body = (name: string) => {
    const from = main.indexOf(`const ${name} = (`);
    if (from < 0) throw new Error(`main.ts has no ${name}`);
    return main.slice(from, main.indexOf("\n};", from));
};
/** The page's text from `from` to the next `to`. */
const between = (from: string, to: string) => {
    const at = main.indexOf(from);
    if (at < 0) throw new Error(`main.ts has no ${from}`);
    return main.slice(at, main.indexOf(to, at));
};
/** What the page hands the holder; what it says it knows; all it writes of the badges before its frames; and the one listener of its presses. */
const handed = between("const badgeHome = homeBadges({", "\n});");
const known = between("const followBadges = () =>", "\n    });");
const section = between("// THE APPS' BADGES (badges-home.ts)", "// Frames.");
const presses = between(`document.addEventListener("click", (event) => {`, "\n});");

describe("what the page hands the holder is the page's own", () => {
    it("its hooks, the network's host as the chain, and each app's own address", () => {
        expect(handed).toContain("homeBadges({\n    hooks,\n");
        expect(handed).toContain("chain: NETWORK,");
        expect(handed).toContain("origin: (app) => originOf(app, here),");
    });
    it("this device's store, for what was seen and for the switch", () => {
        expect(handed).toContain("storage: { getItem: (key) => localStorage.getItem(key), setItem: (key, value) => localStorage.setItem(key, value), removeItem: (key) => localStorage.removeItem(key) },");
    });
    it("the browser's own notifications where it has them, and whether the window is out of sight by the document's word", () => {
        expect(handed).toContain('device: (): Device | undefined => (typeof Notification === "undefined" ? undefined : Notification),');
        expect(handed).toContain('hidden: () => document.visibilityState === "hidden",');
        expect(handed).toContain("focus: () => window.focus(),");
    });
    it("an app is called what the dock's list calls it", () => {
        expect(handed).toContain("name: (app) => appOf(app)?.name ?? app,");
    });
    it("a notice's press opens its app as a press on any row of the dock's does: the panel put away, then `show` at the place's own path inside the app", () => {
        expect(handed).toMatch(/show: \(app, place\) => \{\s*const at = new URL\(place\);\s*closePanel\(\);\s*endWelcome\(\);\s*tryAgain\(app\);\s*show\(app, `\$\{at\.pathname\}\$\{at\.search\}\$\{at\.hash\}`, true, undefined, "pressed"\);\s*\},/);
    });
    it("NO APP IS NAMED, and nothing runs on a timer or reads a clock", () => {
        expect(section).not.toMatch(/\b[A-Z][A-Z_]*_APP\b/);
        expect(section).not.toMatch(/setTimeout|setInterval|requestAnimationFrame|Date\.now|performance\.now/);
    });
});

describe("what the page knows is said to the holder", () => {
    it("at every draw, before the bar and the panels are drawn", () => {
        const draw = body("draw");
        expect(draw).toContain("followBadges();");
        expect(draw.indexOf("followBadges();")).toBeLessThan(draw.indexOf("drawTop();"));
    });
    it("whose: the account in use, which in a role is the role's; nobody's where nobody is signed in", () => {
        expect(known).toContain("account: who ? inUse(who, rolePath) : null,");
    });
    it("whether this device's supervisor is entered as another account than the dock's", () => {
        expect(known).toContain("parted: apart !== undefined,");
    });
    it("the account's apps, and whether they are the store's own word", () => {
        expect(known).toContain("apps: apps.map((one) => one.app),");
        expect(known).toContain("listed: dockRead,");
    });
    it("the account's switches; and whether its settings are the ones to go by: their file was tried, or in a role there is none", () => {
        expect(known).toContain("switches: settings?.get().badges,");
        expect(known).toContain("settled: !!settings && (rolePath.length > 0 || settingsTried === settings),");
    });
    it("and again at once when the settings' file was read or could not be, for the settings that are still the account's", () => {
        expect(body("syncSettings")).toMatch(/if \(settings !== mine\) return;\s*\/\/[^\n]*\n\s*settingsTried = mine;\s*followBadges\(\);/);
    });
    it("where the two keepers had parted when the file was to be read, it is read once they agree", () => {
        expect(body("onDevice")).toMatch(/apart = undefined;\s*\/\/[^\n]*\n\s*if \(syncedAt === 0\) syncSettings\(\);/);
    });
});

describe("what the supervisor says of each host reaches the hooks", () => {
    it("who it runs as, whether it is another session and whether it is live: the Carrier's word that comes after the old session's questions were ended", () => {
        expect(between("carry ??= startCarrier(", "\n    });")).toContain("hostRuns: (app, user, another, live) => hooks.hostRuns(app, user, another, live),");
    });
});

describe("what is drawn of the badges is the holder's", () => {
    it("the count on each icon of the home screen", () => {
        expect(body("drawLauncher")).toContain("counts: badgeHome.counts(),");
    });
    it("THE BELL: not there for nobody, nor while the holder says there is none; else with the number the holder says, and whether its list is open", () => {
        const top = body("fillTop");
        expect(top).toContain("const unseen = who ? badgeHome.bell() : undefined;");
        expect(top).toContain("bell.hidden = unseen === undefined;");
        expect(top).toContain('bellAs(bell, alertsBell(el, unseen ?? 0, panel === "alerts"));');
    });
    it("the list: the holder's rows under the dock's own mark and name for each app, and the switch at its top only while the person was never asked", () => {
        expect(body("fillPanel")).toContain('alertsPanel(el, mark, badgeHome.rows(), (app) => appOf(app)?.name ?? app, badgeHome.notifyNow() === "ask", ');
    });
    it("NOT LIVE: the list's title carries the sign while the holder says that what is shown is as of a moment, and only then", () => {
        expect(body("fillPanel")).toContain('badgeHome.notifyNow() === "ask", badgeHome.notLive());');
    });
    it("that sign is the fuel bar's own, in the same words: the bar's tip while the page's host is not connected", () => {
        expect(body("fuelLine")).toContain("title: link.down ? NO_NETWORK : `Fuel: ${fuel.percent}%`");
        expect(main).toContain('import { NO_NETWORK, hostLink, placeShows } from "./host-link";');
    });
    it("in Settings, General: the device's switch as the holder says it, and one switch for each of the account's apps by the account's settings", () => {
        expect(body("settingsRows")).toContain("...notifyRows(el, badgeHome.notifyNow(), apps.map((one) => ({ app: one.app, name: one.name, mark: mark(one.app, one.name) })), settings?.get().badges),");
    });
    it("drawn again whenever the holder says what is shown is another: the bar, the panels, the home screen; and the list goes with its bell", () => {
        expect(main).toMatch(/badgeHome\.subscribe\(\(\) => \{\s*if \(panel === "alerts" && badgeHome\.bell\(\) === undefined\) closePanel\(\);\s*drawTop\(\);\s*drawPanels\(\);\s*drawLauncher\(\);\s*\}\);/);
    });
    it("the list gives way to a notice of Home's own that is posted, and to a question of Home's own that comes up", () => {
        expect(main).toMatch(/whenPosted\(\$\("bg-notice-root"\), \(\) => \{\s*if \(panel === "alerts"\) closePanel\(\);\s*\}\);/);
        expect(body("underSheet")).toContain('if (up && panel === "alerts") closePanel();');
    });
    it("what the holder has can be read from the page by whoever looks", () => {
        expect(main).toMatch(/get badges\(\) \{\s*return badgeHome\.reading\(\);\s*\},/);
    });
});

describe("a node that tells the page of no block", () => {
    const carrier = between("carry ??= startCarrier(", "\n    });");
    it("the state of each host reaches the hooks as the supervisor says it, after the page's own judgment of it (the fuel bar's)", () => {
        expect(carrier).toMatch(/hostState: \(app, status, session\) => \{\s*onHostState\(app, status, session\);\s*hooks\.hostState\(app, status, session\);\s*\},/);
    });
    it("AN APP OPENED OR BROUGHT FORWARD IS A MOMENT: said to the holder where `show` puts the app in front, whether or not its page is loaded then", () => {
        const show = body("show");
        // (A statement of its own, under no condition: an app whose page is loaded already comes forward by the same lines.)
        expect(show.split("\n    badgeHome.moment();\n").length - 1).toBe(1);
        // (And only where an app does come forward: after every way out of `show` that puts none in front.)
        expect(show.indexOf("badgeHome.moment();")).toBeGreaterThan(show.indexOf("\n    active = app;"));
    });
    it("and it is the page's only one: the others are the holder's own (the page's start, another account, the list opened), and none is on a timer", () => {
        expect(main.split("badgeHome.moment()").length - 1).toBe(1);
        expect(main).not.toMatch(/set(Timeout|Interval)\([^)]*badgeHome/);
    });
});

describe("presses", () => {
    it("the bell opens its list, and closes it", () => {
        expect(presses).toContain('if (target.closest(`#${ALERTS_BELL}`)) return panel === "alerts" ? closePanel() : openPanel("alerts");');
    });
    it("OPENING THE LIST IS SEEING, said to the holder once as it opens; put away by its close or by another panel, said too", () => {
        const open = body("openPanel");
        expect(open).toContain('if (which === "alerts" && moved) badgeHome.opened();');
        expect(open).toContain('if (panel === "alerts" && moved) badgeHome.closed();');
        // (The list of before is put away while it is still the panel that is open, and the new one is seen once it is.)
        const turned = open.indexOf("\n    panel = which;");
        expect(turned).toBeGreaterThan(open.indexOf("badgeHome.closed();"));
        expect(turned).toBeLessThan(open.indexOf("badgeHome.opened();"));
        expect(body("closePanel")).toContain('if (was === "alerts") badgeHome.closed();');
    });
    it("a row's press is the holder's to open, by the row's app and notice, and does nothing else", () => {
        expect(presses).toContain("const alert = target.closest<HTMLElement>(`#${ALERTS_PANEL} [${ALERT_APP}]`);");
        expect(presses).toContain('if (alert) return void badgeHome.open(alert.getAttribute(ALERT_APP) ?? "", alert.getAttribute(ALERT_ID) ?? "");');
    });
    it('the switch "Notifications": the holder\'s press, in the press\'s own turn, and what shows it is drawn again when the browser has answered', () => {
        expect(presses).toMatch(/case NOTIFY_DO:\s*(\/\/[^\n]*\n\s*)*return void badgeHome\.notifyPress\(\)\.then\(\(\) => drawPanels\(\)\);/);
    });
    it("an app's switch: turned from what the account's settings say, written there, and the page says what it knows again", () => {
        const turned = presses.slice(presses.indexOf("case BADGE_DO: {"), presses.indexOf('case "close-panel":'));
        expect(turned).toContain("if (!who || !settings || !app || !isApp(app)) return;");
        expect(turned).toMatch(/const now = settings\.get\(\)\.badges;\s*putSettings\(\{ badges: badgeTurned\(now, app, !followsBadge\(now, app\)\) \}\);\s*draw\(\);/);
    });
});
