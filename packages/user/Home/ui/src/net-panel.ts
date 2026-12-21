// THE NETWORK'S PANEL: what the network's button in the bar opens (main.ts `fillPanel`; the mock: launcher-mock.tsx).
//
// THE OPEN APPS (open-apps.ts), the one most recently in front first: each is the app's mark and its name as the dock
// draws them everywhere, and AT THE ROW'S END A CLOSE that is always drawn (a phone has no hover). A press on the row
// brings the app to the front; a press on the close takes its frame away. The one in front is marked. WITH NO APP
// OPEN THAT PART IS NOT THERE: no list, no rule, no sentence.
// THEN, always: Home (the home screen, where the person's apps are and are arranged), "Get more apps" (the store),
// and the network's website (website.ts). Before all of it, where there are any, the rows of pwa.ts.
//
// WIDE: a list. A PHONE: the same apps as a grid with Home first, and each cell carries its close in its corner; the
// close is a control of 44 x 44 there, as every control of a phone's is (dock.css).
//
// Built with the dock's own `el` and `mark`, handed in: this file touches no page, and is tested without one.

type El = <K extends keyof HTMLElementTagNameMap>(tag: K, attrs?: Record<string, string>, ...kids: (Node | string)[]) => HTMLElementTagNameMap[K];

/** An app as the dock names it: its account, the name a person reads, and its one line. */
export type PanelApp = { app: string; name: string; about: string };

export type NetPanel = {
    /** A phone (desk.ts `widthClass`). */
    narrow: boolean;
    /** The rows that stand first (pwa.ts). */
    first: readonly (Node | string)[];
    /** The open apps, the one most recently in front first. */
    open: readonly PanelApp[];
    /** The app in front; undefined: the dock's own page. */
    front: string | undefined;
    /** The network's website: its row's words and its address. */
    website: { label: string; href: string };
};

/** What a close is pressed by: this attribute names the app. A row and a cell are pressed by `data-open`, as every row of the dock's that opens an app. */
export const NET_CLOSE = "data-close";
/** The words of a close, for an app called `name`. */
export const closeLabel = (name: string): string => `Close ${name}`;

export const netPanel = (el: El, mark: (app: string, name: string) => Node, panel: NetPanel): (Node | string)[] => {
    const inFront = (app: PanelApp) => app.app === panel.front;
    const close = (app: PanelApp) => el("button", { class: "close", type: "button", [NET_CLOSE]: app.app, "aria-label": closeLabel(app.name), title: closeLabel(app.name) }, el("span", { "aria-hidden": "true" }, "×"));
    const opens = (app: PanelApp, cls: string, name: Node) =>
        el("button", { class: `${cls}${inFront(app) ? " on" : ""}`, type: "button", "data-open": app.app, title: app.about, ...(inFront(app) ? { "aria-current": "true" } : {}) }, mark(app.app, app.name), name);
    const home = (cls: string, name: Node) => el("button", { class: `${cls}${panel.front === undefined ? " on" : ""}`, type: "button", "data-do": "desktop", title: "All your apps" }, el("span", { class: "mark plain", "aria-hidden": "true" }, "⌂"), name);
    const homeRow = () => home("item", el("span", { class: "name" }, "Home"));
    const apps = !panel.open.length
        ? [homeRow()]
        : panel.narrow
          ? [el("div", { class: "grid", id: "net-open" }, home("cell", el("span", {}, "Home")), ...panel.open.map((app) => el("div", { class: "open-cell" }, opens(app, "cell", el("span", {}, app.name)), close(app))))]
          : [el("div", { class: "rows", id: "net-open" }, ...panel.open.map((app) => el("div", { class: "open-row" }, opens(app, "item", el("span", { class: "name" }, app.name)), close(app)))), el("div", { class: "rule" }), homeRow()];
    return [
        ...panel.first,
        ...apps,
        // (More apps are in the store: its own page, like any app's. While that page is open it is one of the rows above, and marked there.)
        el("button", { class: "item", type: "button", id: "net-store", "data-do": "net-store", title: "Find apps and add them" }, el("span", { class: "mark plain", "aria-hidden": "true" }, "＋"), el("span", { class: "name" }, "Get more apps")),
        el("div", { class: "rule" }),
        // (A link, in this tab: the network's front page takes Home's place, and Back returns here.)
        el("a", { class: "item dim", id: "net-website", href: panel.website.href, target: "_top" }, panel.website.label),
    ];
};
