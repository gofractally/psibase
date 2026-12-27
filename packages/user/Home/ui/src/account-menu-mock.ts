// HOME · THE MOCK'S PICTURE OF THE ACCOUNT'S MENU (launcher-mock.tsx): what the bar's account button opens on Home's
// page, drawn with Home's own style sheets on sample rows. The rows are put together here as main.ts `mePanel` puts
// them together, and those that have builders say the builders' words (desk.ts `accountWays`; roles-hooks.ts
// `makeAccountWays`; roles-core.ts `rolesDrawn`, `rowsListed`, `roleRowWords`). The menu is up when the state is
// opened, and the page behind it is dimmed as Home's page dims it. IT TAKES ONE PRESS: the row that is pressed is
// noted on the page (`data-menu-pressed` on the root: what the row does, or what it opens) and the menu goes, as on
// Home's page; a press anywhere else takes it down and notes nothing. Nothing else follows from a press here.
//
// THE STATES (a fragment of the address):
//   #account-menu        one account's ordinary menu: its fuel, the wallet, the ways to another account, and no
//                        shared account
//   #account-menu-long   a person with four more accounts on this device and nine shared accounts
import { FUEL_APP, INVITE_APP, PROFILE_APP, WALLET_APP } from "./asks";
import { deviceLine } from "./device-status";
import { accountWays } from "./desk";
import { dummy } from "./hooks-dummy";
import { roleRowLabel, roleRowWords, rolesDrawn, rowsListed } from "./roles-core";
import { type Role, makeAccountWays } from "./roles-hooks";
import "./roles.css";

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];
type Mark = (account: string, label: string, cls?: string) => Node;

/** The other accounts this device has signed in as, for the long menu. */
const OTHERS = ["alice-shop4", "night-desk7", "family-of-five5", "alice-savings2"];
const role = (account: string, level: Role["level"], more: Partial<Role> = {}): Role => ({ account, authService: "auth-multi", level, public: false, owned: false, deeper: false, waiting: 0, ready: 0, ...more });
/** The shared accounts of the long menu: every kind of row there is (what waits, what is ready, through another, public, owned). */
const SHARED: Role[] = [
    role("bakery5", "approve", { waiting: 2 }),
    role("choir7", "propose"),
    role("street-news3", "view", { public: true }),
    role("larimer-llc1", "approve", { deeper: true, ready: 1 }),
    role("allotment-9", "propose", { via: "larimer-llc1" }),
    role("longshore-local2026", "approve", { waiting: 12, ready: 3 }),
    role("book-club4", "view"),
    role("alice-kids6", "approve", { owned: true }),
    role("alice-travel8", "approve", { owned: true, deeper: true }),
];
const NAMES: Record<string, string> = {
    bakery5: "Corner Bakery",
    choir7: "St Mary's Choir",
    "street-news3": "Street News",
    "larimer-llc1": "Larimer LLC",
    "allotment-9": "Allotment Society",
    "longshore-local2026": "The Amalgamated Union of Longshore Workers, Local 2026",
    "book-club4": "Book Club",
};
const nameOf = (account: string) => NAMES[account] ?? account;

let heard = false;
const down = () => {
    document.getElementById("panel-me")?.remove();
    document.getElementById("scrim")?.style.removeProperty("display");
};

/** The mock's state for the fragment `hash`: the account's menu, up; a fragment that names neither state: a menu that was drawn is taken away. */
export const accountMenuState = (hash: string, el: El, mark: Mark): void => {
    down();
    delete document.documentElement.dataset.menuPressed;
    const state = /^#account-menu(-long)?$/.exec(hash);
    if (!state) return;
    const long = Boolean(state[1]);
    const who = dummy.data.account;
    const acct = (name: string) => el("span", { class: "acct" }, `@${name}`);
    const percent = Math.round((Number(dummy.data.fuel.balance) / Number(dummy.data.fuel.capacity)) * 100);
    const filled = el("i");
    filled.style.width = `${percent}%`;
    const held = dummy.data.money[dummy.data.fuel.token];
    const drawn = rolesDrawn<Role>({ answer: long ? SHARED : [] });
    const listed = drawn.draw === "rows" ? rowsListed(drawn.rows, nameOf) : undefined;
    const menu = el(
        "section",
        { id: "panel-me", class: "panel open", "aria-label": "Your account" },
        el("div", { class: "item", id: "me-who" }, mark(who, who, "avatar big"), el("div", {}, el("b", {}, acct(who)), el("small", {}, "Signed in, for every app here"))),
        deviceLine({ user: who, phase: "synced", peers: 1 }),
        el("div", { class: "rule" }),
        el(
            "button",
            { class: "item fuel-row", type: "button", id: "me-fuel", "data-open": FUEL_APP, title: "Opens Resources" },
            el("div", { class: "line" }, el("span", {}, "Fuel ", el("span", { class: "dim", id: "fuel-percent" }, `${percent}%`)), el("span", { class: "dim" }, "Get resources ›")),
            el("span", { class: "fuel", title: `Fuel: ${percent}%` }, filled),
        ),
        el("button", { class: "item", type: "button", id: "me-money", "data-open": WALLET_APP }, el("span", { class: "name" }, held ? `${held.amount} ${held.label}` : " "), el("span", { class: "grow" }), el("span", { class: "dim" }, "Tokens ›")),
        el("div", { class: "rule" }),
        ...(long ? [el("div", { class: "head" }, el("span", {}, "Switch account")), ...OTHERS.map((name) => el("button", { class: "item", type: "button", "data-switch": name }, mark(name, name, "avatar"), acct(name)))] : []),
        ...accountWays(true, makeAccountWays()).map((row) =>
            row.way === "rule"
                ? el("div", { class: "rule" })
                : row.way === "make"
                  ? el("button", { class: "item make", type: "button", id: row.id, "data-do": "make-account", "data-make": row.id }, row.label)
                  : row.way === "log-in"
                    ? el("button", { class: "item dim", type: "button", "data-do": "switch" }, row.label)
                    : el("button", { class: "item dim", type: "button", id: "me-new-account", "data-open": INVITE_APP, "data-path": "/" }, row.label),
        ),
        el("div", { class: "rule" }),
        el("div", { class: "head" }, el("span", {}, "Roles")),
        ...(drawn.draw === "none" ? [el("p", { class: "said", id: "roles-none" }, drawn.words)] : []),
        ...(listed?.rows ?? []).map((r) => {
            const words = roleRowWords({ ...r, name: nameOf(r.account) }, r.via ? nameOf(r.via) : "", r.waiting, r.ready);
            return el(
                "button",
                { class: "item role-row", type: "button", "data-role-enter": r.account, "aria-label": roleRowLabel(words) },
                mark(r.account, nameOf(r.account), "mark role"),
                el("div", {}, el("span", { class: "name" }, words.name), el("small", {}, words.small)),
                ...(words.waits ? [el("span", { class: "waits" }, words.waits)] : []),
                ...(words.level ? [el("span", { class: `lvl ${r.level}` }, words.level)] : []),
                ...(r.deeper || r.owned ? [el("span", { class: "chev", "aria-hidden": "true" }, "›")] : []),
            );
        }),
        el("div", { class: "rule" }),
        el("button", { class: "item", type: "button", "data-open": PROFILE_APP }, "Profile"),
        el("button", { class: "item", type: "button", id: "me-account", "data-do": "account-settings" }, "Account settings"),
        el("button", { class: "item", type: "button", id: "me-security", "data-do": "role-page" }, "Sign-in & security"),
        el("button", { class: "item", type: "button", "data-do": "manage" }, "Account & keys"),
        el("button", { class: "item", type: "button", "data-do": "me-settings" }, "Settings"),
        el("button", { class: "item", type: "button", "data-do": "sign-out" }, "Sign out"),
    );
    // (Home's page puts it before the stage; where it stands in the page changes nothing of how it is drawn.)
    document.body.insertBefore(menu, document.getElementById("stage"));
    // (The page behind is dimmed while a panel of the bar is up. Home's page says so on its body; this page's own
    // panel takes that mark down whenever it draws, so the dimming is put on by hand while this menu is up.)
    document.getElementById("scrim")?.style.setProperty("display", "block");
    if (heard) return;
    heard = true;
    document.addEventListener("click", (event) => {
        const menu = document.getElementById("panel-me");
        if (!menu) return;
        const row = (event.target as Element).closest<HTMLElement>("#panel-me button.item");
        if (row) document.documentElement.dataset.menuPressed = row.dataset.do ?? row.dataset.open ?? row.dataset.switch ?? row.dataset.roleEnter ?? "";
        if (row || !menu.contains(event.target as Node)) down();
    });
};
