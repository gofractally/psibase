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
//   Connections    connections.ts (claude/chat `connectionsPanel`).
// The words of the rows are those files'. Everything shown comes through src/data.
import { type Grants, type KeyRow, type Session, data } from "@/data";

import { connectionsPanel } from "./connections";
import { h, mark, put, why } from "./dom";
import { appName, limitsPanel } from "./fuel";

type Go = (to: string) => void;

const SECTIONS: [string, string, string][] = [
    ["general", "General", "Appearance, installing, where apps open"],
    ["apps", "Apps", "What each app may do while closed, and whom it may contact"],
    ["limits", "Fuel limits", "What each app may use of your fuel without asking"],
    ["keys", "Published keys", "The keys others seal messages to you with"],
    ["connections", "Connections", "The servers that help two devices reach each other"],
];

/** THE ACCOUNT'S DROP-DOWN, short: who, fuel, the wallet, other accounts, and the four rows it ends with (main.ts `mePanel`). */
export const menuPanel = (panel: HTMLElement, session: Session, go: Go, signOut: () => void) => {
    const who = session.account ?? "";
    put(
        panel,
        h("div", { class: "item" }, mark(who, who, "avatar big"), h("div", {}, h("b", {}, `@${who}`), h("small", {}, "Signed in, for every app here"))),
        h("div", { class: "rule" }),
        h("button", { class: "item fuel-row", type: "button", title: "Opens Resources" }, h("div", { class: "line" }, h("span", {}, "Fuel ", h("span", { class: "dim" }, "72%")), h("span", { class: "dim" }, "Get resources ›")), h("span", { class: "fuel" }, h("i", { style: "width:72%" }))),
        h("button", { class: "item", type: "button" }, h("span", { class: "name" }, "184.20 PSI"), h("span", { class: "grow" }), h("span", { class: "dim" }, "Wallet ›")),
        h("div", { class: "rule" }),
        h("div", { class: "head" }, h("span", {}, "Switch account")),
        h("button", { class: "item", type: "button" }, mark("bob", "bob", "avatar"), "@alice-work"),
        h("button", { class: "item dim", type: "button" }, "＋ Another account"),
        h("button", { class: "item dim", type: "button" }, "＋ Create a new account"),
        h("div", { class: "rule" }),
        h("button", { class: "item", type: "button" }, "Profile"),
        h("button", { class: "item", type: "button" }, "Account & keys"),
        h("button", { class: "item", type: "button", onclick: () => go("settings") }, "Settings"),
        h("button", { class: "item", type: "button", onclick: signOut }, "Sign out"),
    );
};

const flip = (app: { app: string; name: string }, small: string, on: boolean, press: () => void) =>
    h("button", { class: "item switch-row", type: "button", role: "switch", "aria-checked": String(on), onclick: press }, mark(app.app, app.name), h("div", {}, appName(app), h("small", {}, small)), h("span", { class: `switch${on ? " on" : ""}`, "aria-hidden": "true" }));

const general = (pane: HTMLElement, session: Session) => {
    let look = "Auto";
    let forgot = false;
    const draw = () =>
        put(
            pane,
            h("div", { class: "choice" }, h("span", {}, "Appearance"), h("div", { class: "seg", role: "radiogroup", "aria-label": "Appearance" }, ...["Dark", "Auto", "Light"].map((name) => h("button", { type: "button", role: "radio", "aria-checked": String(name === look), onclick: () => ((look = name), draw()) }, name))), h("small", {}, "Every app follows this.")),
            h("div", { class: "rule" }),
            h("button", { class: "item", type: "button" }, h("div", {}, `Install ${session.network}`, h("small", {}, "As an app on this device: its own window, and what it keeps stays"))),
            h("button", { class: "item", type: "button" }, h("div", {}, "Favourite apps", h("small", {}, "Which apps the network's button lists first"))),
            h("button", { class: "item", type: "button" }, h("div", {}, `Ways to use ${session.network}`, h("small", {}, "Web, installed, or the desktop app: what each gives"))),
            h("div", { class: "rule" }),
            h("button", { class: "item", type: "button", onclick: () => ((forgot = true), draw()) }, h("div", {}, forgot ? "Forgotten" : "Forget where each app was", h("small", {}, "Each app then opens at its first page"))),
            h("p", { class: "said" }, "Kept in your files, sealed with your passkey: the same wherever you sign in."),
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
        grants[kind].length ? [h("div", { class: "head" }, h("span", {}, title)), ...grants[kind].map((row) => flip(row, row.on ? yes : no, row.on, () => set(kind, row.app, !row.on))), h("div", { class: "rule" })] : [];
    const draw = () => {
        const rows = [
            ...group("May reach you when closed", "reach", "People can reach you here while it is closed", "Only while you have it open"),
            ...group("May ring you", "ring", "Rings here when somebody calls and it is closed. It may also reach you while closed", "Does not ring while it is closed"),
            ...group("May use the camera and microphone", "media", "For calls. Your browser still asks you first", "Not allowed. Holds from the next time it is opened"),
            ...(grants.hosts.length
                ? [
                      h("div", { class: "head" }, h("span", {}, "May contact hosts outside this network")),
                      ...grants.hosts.map((row) =>
                          h(
                              "button",
                              { class: "item switch-row", type: "button", "aria-label": `Stop ${row.name} contacting ${row.domain}`, onclick: () => void data.removeHost(row.app, row.domain).then(async () => ((grants = await data.grants()), draw())) },
                              mark(row.app, row.name),
                              h("div", {}, row.domain, h("small", {}, `${appName(row)} keeps files there. They stay there if you remove this`)),
                              h("span", { class: "dim" }, "Remove"),
                          ),
                      ),
                  ]
                : []),
        ];
        put(pane, ...(rows.length ? rows : [h("p", { class: "said" }, "None of your apps has asked for anything yet. An app that wants to reach you while closed, ring, use the camera or contact a host outside this network asks first, and its switch then stands here.")]));
    };
    draw();
};

const keys = async (pane: HTMLElement) => {
    let rows: KeyRow[];
    let said = "";
    try {
        rows = await data.publishedKeys();
    } catch (error) {
        return put(pane, h("p", { class: "said", role: "alert" }, why(error)));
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
                          h("span", { class: "dim" }, row.state === "removed" ? "Publish again" : "Remove"),
                      ),
                  )
                : [h("p", { class: "said" }, "Your account has published no key in any app yet. An app publishes one with the first thing you do in it that needs one.")]),
            said && h("p", { class: "said", role: "status" }, said),
        );
    draw();
};

/** `/#settings` and `/#settings/<section>`. */
export const settingsFrame = (stage: HTMLElement, session: Session, section: string, asked: URLSearchParams, go: Go) => {
    const narrow = window.innerWidth <= 700;
    const at = SECTIONS.find(([id]) => id === section) ?? (narrow ? undefined : SECTIONS[0]);
    const list = h(
        "nav",
        { class: "settings-list", "aria-label": "Settings" },
        h("h1", {}, "Settings"),
        ...SECTIONS.map(([id, name, small]) => h("button", { class: `item${at?.[0] === id ? " on" : ""}`, type: "button", "aria-current": at?.[0] === id ? "page" : false, onclick: () => go(`settings/${id}`) }, h("span", { class: "grow" }, h("span", { class: "name" }, name), h("small", {}, small)), h("span", { class: "dim", "aria-hidden": "true" }, "›"))),
    );
    if (!at) return stage.replaceChildren(h("section", { class: "settings narrow-list" }, list));
    const pane = h("div", { class: "settings-pane" });
    stage.replaceChildren(h("section", { class: "settings" }, list, h("div", { class: "settings-main" }, h("button", { class: "back settings-back", type: "button", onclick: () => go("settings") }, "‹ Settings"), h("h2", {}, at[1]), pane)));
    if (at[0] === "general") return general(pane, session);
    if (at[0] === "apps") return void apps(pane);
    if (at[0] === "keys") return void keys(pane);
    // (These two draw a head of their own with "Back", for a panel: the frame has the title and the way back.)
    pane.classList.add("own-head");
    if (at[0] === "limits") return void limitsPanel(pane, asked.get("app"), go);
    return void connectionsPanel(pane, go);
};
