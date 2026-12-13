// THE ACCOUNT'S DROP-DOWN AS THE REVIEW DRAWS IT (the dock's own is src/main.ts `mePanel`): made-up figures, for the pictures only.
import { type Session, data } from "@/data";

import { h, mark, put } from "../settings/dom";

type Go = (to: string) => void;

/** THE ACCOUNT'S DROP-DOWN, short: who, fuel, the wallet, other accounts, and the four rows it ends with (main.ts `mePanel`). */
export const menuPanel = (panel: HTMLElement, session: Session, go: Go, signOut: () => void) => {
    const who = session.account ?? "";
    const waits = h("span", { class: "dim" });
    void data.staged().then((all) => {
        const mine = all.filter((one) => one.state === "open" && !one.accepted.includes(who) && !one.rejected.includes(who)).length;
        if (mine) waits.replaceChildren(h("span", { class: "waits-count" }, String(mine)));
    });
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
        h("button", { class: "item", type: "button", onclick: () => go("activity") }, h("span", { class: "grow" }, "Activity"), waits),
        h("button", { class: "item", type: "button" }, "Profile"),
        h("button", { class: "item", type: "button" }, "Account & keys"),
        h("button", { class: "item", type: "button", onclick: () => go("settings") }, "Settings"),
        h("button", { class: "item", type: "button", onclick: signOut }, "Sign out"),
    );
};
