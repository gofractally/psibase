// SETTINGS, AS A FULL FRAME (owner, on the fuel-limits mock: "Settings should get a full frame and not crammed
// into the user drop down menu"). It opens where an app's page does: the whole area under the dock's bar. Wide:
// the sections down the side, one of them open beside. Narrow (700 px and under): the sections as a list, then a
// section with a row back to the list. The account's drop-down is short again (`menuPanel`) and has one
// "Settings" entry.
//
// WHAT IS IN IT is what Home's Settings holds today, moved, and nothing new but Fuel limits (a mock, fuel.ts):
//   General        appearance, installing, favourite apps, ways to use, forgetting where each app was
//                  (main.ts `mePanel`, view "settings");
//   Apps           the grants, a switch an app: may reach you when closed, may ring you, may use the camera and
//                  microphone (claude/chat main.ts `reachRows`, `ringRows`, `mediaRows`), may contact hosts outside
//                  this network (`hostRows`);
//   Fuel limits    fuel.ts `limitsPanel`;
//   Published keys (claude/app-keys main.ts `keyRowsList`): Remove, and Publish again;
//   Connections    connections.ts (claude/chat `connectionsPanel`), and outside-hosts.ts.
// The words of the rows are those files'. Everything shown comes through src/data.
import { type ActivityKeeping, type Grants, type KeyRow, type Session, data } from "@/data";

import { connectionsPanel } from "./connections";
import { h, put, why } from "./dom";
import { type Colour, type IconName, appTile, empty, failed, icon, tile } from "./icons";
import "./parts.css";
import "./settings.css";
import { appName, limitsPanel } from "./limits";

type Go = (to: string) => void;

/** WHAT OF THE DOCK ITSELF the General section leads to: the dock's own rows and pages, not data. */
export type Shell = {
    /** The rows that install the network on this device, where it is not (src/pwa.ts `rows`). */
    install(): Node[];
    /** Opens the list in which favourite apps are starred. */
    favourites(): void;
    /** "Ways to use <network>": a document of its own. */
    ways: string;
};

const SECTIONS: [string, string, string, IconName, Colour][] = [
    ["general", "General", "Appearance, installing, where apps open", "general", "gray"],
    ["apps", "Apps", "What each app may do while closed, and whom it may contact", "apps", "indigo"],
    ["limits", "Fuel limits", "What each app may use of your fuel without asking", "limits", "green"],
    ["activity", "Activity", "What this device keeps of the transactions it signed", "activity", "pink"],
    ["keys", "Published keys", "The keys others seal messages to you with", "keys", "orange"],
    ["connections", "Connections", "The servers that help two devices reach each other", "connections", "blue"],
];

/**
 * THE ROWS OF A SECTION, GATHERED INTO CARDS, each time they are drawn (dom.ts `put`): a head becomes the title over
 * a card, the rows after it go into the card with hairlines between them, a line of plain words stands outside
 * the card as its note, and a rule only ends a card.
 */
const gather = (pane: HTMLElement) => {
    const out: HTMLElement[] = [];
    let card: HTMLElement | undefined;
    for (const kid of [...pane.children] as HTMLElement[]) {
        if (kid.classList.contains("rule")) card = undefined;
        else if (kid.classList.contains("head") || kid.classList.contains("said") || kid.classList.contains("empty") || kid.classList.contains("gauge")) {
            out.push(kid.classList.contains("head") ? h("h3", { class: "group-title" }, ...kid.childNodes) : kid);
            card = undefined;
        } else {
            if (!card) out.push((card = h("div", { class: "card" })));
            card.append(kid);
        }
    }
    pane.replaceChildren(...out);
};

const row = (name: IconName, colour: Colour, title: string, small: string, press?: () => void, end?: Node | string) =>
    h("button", { class: "item", type: "button", ...(press ? { onclick: press } : {}) }, tile(name, colour, "small"), h("div", {}, title, h("small", {}, small)), end ?? icon("chevron", "icon go"));

const flip = (app: { app: string; name: string }, small: string, on: boolean, press: () => void) =>
    h("button", { class: "item switch-row", type: "button", role: "switch", "aria-checked": String(on), onclick: press }, appTile(app.app, app.name), h("div", {}, appName(app), h("small", {}, small)), h("span", { class: `switch${on ? " on" : ""}`, "aria-hidden": "true" }));

const LOOKS = [
    ["dark", "Dark"],
    ["auto", "Auto"],
    ["light", "Light"],
] as const;

const general = async (pane: HTMLElement, session: Session, shell: Shell) => {
    let look: "dark" | "auto" | "light";
    let kept: boolean;
    try {
        [look, kept] = await Promise.all([data.appearance(), data.kept()]);
    } catch (error) {
        return put(pane, h("p", { class: "said", role: "alert" }, why(error)));
    }
    let forgot = false;
    const where = h("p", { class: "said", id: "settings-kept" });
    const say = () => (where.textContent = kept ? "Kept in your files, sealed with your passkey: the same wherever you sign in." : `Kept on this device, for @${session.account} only.`);
    // (Where the settings are kept changes a moment after a change: when the file is written, or could not be.)
    const timer = window.setInterval(() => {
        if (!pane.isConnected) return window.clearInterval(timer);
        void data.kept().then((now) => now !== kept && ((kept = now), say()));
    }, 1000);
    const choose = (next: "dark" | "auto" | "light") => {
        look = next;
        draw();
        pane.querySelector<HTMLElement>('[role="radio"][aria-checked="true"]')?.focus();
        void data.setAppearance(next);
    };
    // (The dock's own rows for installing, each with the section's tile in front.)
    const install = () =>
        shell.install().map((node) => {
            if (node instanceof HTMLElement && node.classList.contains("item") && !node.querySelector(".tile")) node.prepend(tile("install", "blue", "small"));
            return node;
        });
    const draw = () => (
        say(),
        put(
            pane,
            h("div", { class: "head" }, h("span", {}, "Appearance")),
            h("div", { class: "choice" }, h("div", { class: "seg", role: "radiogroup", "aria-label": "Appearance" }, ...LOOKS.map(([value, name]) => h("button", { type: "button", role: "radio", "aria-checked": String(value === look), "data-look": value, onclick: () => choose(value) }, name)))),
            h("p", { class: "said" }, look === "auto" ? "As this device is set, in every app." : `${look === "dark" ? "Dark" : "Light"}, in every app.`),
            ...install(),
            row("star", "orange", "Favourite apps", "Which apps the network's button lists first", shell.favourites),
            h("a", { class: "item", href: shell.ways }, tile("ways", "indigo", "small"), h("div", {}, `Ways to use ${session.network}`, h("small", {}, "Web, installed, or the desktop app: what each gives")), icon("chevron", "icon go")),
            h("div", { class: "rule" }),
            row("forget", "red", forgot ? "Forgotten" : "Forget where each app was", "Each app then opens at its first page", () => void data.forgetPlaces().then(() => ((forgot = true), draw())), ""),
            where,
        )
    );
    draw();
};

const apps = async (pane: HTMLElement) => {
    let grants: Grants;
    try {
        grants = await data.grants();
    } catch (error) {
        return put(pane, h("p", { class: "said", role: "alert" }, why(error)));
    }
    const set = (kind: "reach" | "ring" | "media", app: string, on: boolean) => {
        grants = { ...grants, [kind]: grants[kind].map((row) => (row.app === app ? { ...row, on } : row)) };
        draw();
        void data.setGrant(kind, app, on);
    };
    const group = (title: string, kind: "reach" | "ring" | "media", yes: string, no: string) =>
        grants[kind].length ? [h("div", { class: "head" }, icon(kind), h("span", {}, title)), ...grants[kind].map((row) => flip(row, row.on ? yes : no, row.on, () => set(kind, row.app, !row.on))), h("div", { class: "rule" })] : [];
    const draw = () => {
        const rows = [
            ...group("May reach you when closed", "reach", "People can reach you here while it is closed", "Only while you have it open"),
            ...group("May ring you", "ring", "Rings here when somebody calls and it is closed. It may also reach you while closed", "Does not ring while it is closed"),
            ...group("May use the camera and microphone", "media", "For calls. Your browser still asks you first", "Not allowed. Holds from the next time it is opened"),
            ...(grants.hosts.length
                ? [
                      h("div", { class: "head" }, icon("host"), h("span", {}, "May contact hosts outside this network")),
                      ...grants.hosts.map((row) =>
                          h(
                              "button",
                              { class: "item switch-row", type: "button", "aria-label": `Stop ${row.name} contacting ${row.domain}`, onclick: () => void data.removeHost(row.app, row.domain).then(async () => ((grants = await data.grants()), draw())) },
                              appTile(row.app, row.name),
                              h("div", {}, row.domain, h("small", {}, `${appName(row)} keeps files there. They stay there if you remove this`)),
                              h("span", { class: "act danger" }, "Remove"),
                          ),
                      ),
                  ]
                : []),
        ];
        put(pane, ...(rows.length ? rows : [empty("apps", "None of your apps has asked for anything yet. An app that wants to reach you while closed, ring, use the camera or contact a host outside this network asks first, and its switch then stands here.")]));
    };
    draw();
};

const keys = async (pane: HTMLElement) => {
    let rows: KeyRow[];
    let said = "";
    try {
        rows = await data.publishedKeys();
    } catch (error) {
        return put(pane, failed(error, "keys", "The keys your account has published in each app will stand here, each with the way to remove it."));
    }
    const act = (row: KeyRow) =>
        void (row.state === "removed" ? data.publishAgain(row.app) : data.removeKey(row.app)).then(
            async () => {
                said = row.state === "removed" ? `${row.app} may publish your key again: it goes with the next thing you do there. Nothing was sent now.` : `Removed in ${row.app}. One transaction of your account's, paid from your fuel.`;
                rows = await data.publishedKeys();
                draw();
            },
            (error) => ((said = why(error)), draw()),
        );
    const draw = () =>
        put(
            pane,
            ...(rows.length
                ? rows.map((row) =>
                      h(
                          "button",
                          { class: "item", type: "button", onclick: () => act(row) },
                          appTile(row.app, row.app),
                          h(
                              "div",
                              {},
                              row.state === "removed" ? `${row.app}: Removed — Publish again` : row.state === "other" ? `${row.app}: not this device's key — Remove` : row.app,
                              h(
                                  "small",
                                  {},
                                  row.state === "removed"
                                      ? `You removed your key in ${row.app}, and ${row.app} is not let publish it again from this device. Press to allow it: the key then goes with the next thing you do in ${row.app}, and nothing is sent now. (Another device of yours may still publish it.)`
                                      : row.state === "other"
                                        ? `The key published for you in ${row.app} is not one this device made. If no other device of yours did, press to remove it.`
                                        : `Others seal messages to you in ${row.app} with this key. Press to remove it: until ${row.app} publishes it again, people who have not written to you there before reach you by your first-contact key.`,
                              ),
                          ),
                          h("span", { class: `act${row.state === "removed" ? "" : " danger"}` }, row.state === "removed" ? "Publish again" : "Remove"),
                      ),
                  )
                : [empty("keys", "Your account has published no key in any app yet. An app publishes one with the first thing you do in it that needs one.")]),
            said && h("p", { class: "said", role: "status" }, said),
        );
    draw();
};

const activity = async (pane: HTMLElement, go: Go) => {
    let keeping: ActivityKeeping;
    let first: boolean;
    try {
        [keeping, first] = await Promise.all([data.activityKeeping(), data.describeFirst()]);
    } catch (error) {
        return put(pane, h("p", { class: "said", role: "alert" }, why(error)));
    }
    let asking = new URLSearchParams(location.search).get("scenario") === "clearing";
    let said = "";
    const DAYS = [30, 90, 365];
    const COUNTS = [1000, 5000, 20000];
    const days = h("select", { "aria-label": "Keep entries for" }, ...DAYS.map((n) => h("option", { value: String(n), selected: n === keeping.days }, `${n} days`)));
    const entries = h("select", { "aria-label": "Keep at most" }, ...COUNTS.map((n) => h("option", { value: String(n), selected: n === keeping.entries }, `${n.toLocaleString()} entries`)));
    for (const field of [days, entries]) field.addEventListener("change", () => void data.setActivityKeeping(Number(days.value), Number(entries.value)));
    const draw = () =>
        put(
            pane,
            row("activity", "pink", "See activity", keeping.held === null ? "Not kept yet" : keeping.held ? `${keeping.held.toLocaleString()} entries` : "Nothing signed on this device yet", () => go("activity")),
            h("div", { class: "head" }, h("span", {}, "Before you approve")),
            h(
                "button",
                { class: "item switch-row", type: "button", role: "switch", "aria-checked": String(first), onclick: () => ((first = !first), draw(), void data.setDescribeFirst(first)) },
                h("div", {}, "Show apps' descriptions before I approve", h("small", {}, first ? "On a sheet, what each service says of its action stands open" : "Off: a sheet shows Home's own facts, and you may open what a service says")),
                h("span", { class: `switch${first ? " on" : ""}`, "aria-hidden": "true" }),
            ),
            h("p", { class: "said" }, "Most transactions never show a sheet: within an app's budget they are sent, and appear in Activity with what their service says of them."),
            h("div", { class: "head" }, h("span", {}, "How long it is kept")),
            h("div", { class: "limit-fields" }, h("label", {}, h("span", {}, "Keep entries for"), days), h("label", {}, h("span", {}, "Keep at most"), entries)),
            h("p", { class: "said" }, "Whichever comes first. ", keeping.shared ? "Shared between your devices — limits then count across all of them." : "Kept on this device."),
            h("div", { class: "rule" }),
            asking && keeping.held
                ? h(
                      "div",
                      { class: "item words confirm", role: "alertdialog", "aria-label": "Clear history" },
                      h("b", {}, `Clear all ${keeping.held.toLocaleString()} entries from this device?`),
                      h("small", {}, "The list cannot be brought back. Nothing on the network changes: what was sent stays sent. This does not change what each app has spent of its budget."),
                      h(
                          "div",
                          { class: "relay-acts" },
                          h("button", { class: "link", type: "button", onclick: () => ((asking = false), draw()) }, "Cancel"),
                          h("button", { class: "link strong danger", type: "button", onclick: () => void data.clearActivity().then(async () => ((keeping = await data.activityKeeping()), (asking = false), (said = "Cleared."), draw())) }, "Clear history"),
                      ),
                  )
                : h("button", { class: "item", type: "button", disabled: !keeping.held, onclick: () => ((asking = true), draw()) }, tile("clear", "red", "small"), h("div", { class: "danger-words" }, "Clear history")),
            keeping.held === null && h("p", { class: "said" }, "Not available yet: this device does not keep the list of what it signed yet. What you choose here is kept for when it does."),
            !!said && h("p", { class: "said", role: "status" }, said),
        );
    draw();
};

/** `/#settings` and `/#settings/<section>`. */
export const settingsFrame = (stage: HTMLElement, session: Session, section: string, asked: URLSearchParams, go: Go, shell: Shell) => {
    const narrow = window.innerWidth <= 700;
    const at = SECTIONS.find(([id]) => id === section) ?? (narrow ? undefined : SECTIONS[0]);
    const list = h(
        "nav",
        { class: "settings-list", "aria-label": "Settings" },
        h("h1", {}, "Settings"),
        // (Beside an open section: a plain list, the open one on a tinted pill. On a phone: a card of rows that lead on.)
        h(
            "div",
            { class: narrow ? "card" : "side" },
            ...SECTIONS.map(([id, name, , glyph, colour]) =>
                h("button", { class: `item${at?.[0] === id ? " on" : ""}`, type: "button", "aria-current": at?.[0] === id ? "page" : false, onclick: () => go(`settings/${id}`) }, tile(glyph, colour), h("span", { class: "grow" }, name), narrow && icon("chevron", "icon go")),
            ),
        ),
    );
    if (!at) return stage.replaceChildren(h("section", { class: "settings narrow-list" }, list));
    const pane = h("div", { class: "settings-pane" });
    pane.addEventListener("put", () => gather(pane));
    stage.replaceChildren(
        h(
            "section",
            { class: "settings" },
            list,
            h("div", { class: "settings-main" }, h("button", { class: "settings-back", type: "button", onclick: () => go("settings") }, icon("back"), "Settings"), h("header", { class: "settings-head" }, tile(at[3], at[4], "big"), h("h2", {}, at[1]), h("p", {}, `${at[2]}.`)), pane),
        ),
    );
    if (at[0] === "general") return void general(pane, session, shell);
    if (at[0] === "apps") return void apps(pane);
    if (at[0] === "keys") return void keys(pane);
    if (at[0] === "activity") return void activity(pane, go);
    // (These two draw a head of their own with "Back", for a panel: the frame has the title and the way back.)
    pane.classList.add("own-head");
    if (at[0] === "limits") return void limitsPanel(pane, asked.get("app"), go);
    return void connectionsPanel(pane, go);
};
