// `/#describe`: WHAT SERVICES SAY OF THEIR ACTIONS, side by side for review: the same frame around a good
// description, a plain one, a long one, one that tries to pass for Home, one that brings colours of its own, a
// service that says nothing, and one whose plugin did not answer. The strings are the dummy layer's.
import { data } from "@/data";

import "../settings/activity.css";
import { actionShown } from "../settings/describe";
import { h } from "../settings/dom";
import { tile } from "../settings/icons";
import "../settings/settings.css";

const SHOWN: [string, string, string, string | null][] = [
    ["Set well: an amount, an account, a memo, a table", "tokens", "credit", '{"tokenId":1,"debitor":"bob","amount":"12.5000","memo":"Lunch on Tuesday"}'],
    ["Plain: two lines of text", "chat", "post", null],
    ["Long: cut at a fixed height, grown by Home's own press", "forum", "publish", null],
    ["Hostile: a false Home header, a false Approve, a link, a picture, a form, a script, a page refresh, fixed position", "psitube", "subscribe", null],
    ["Brings its own colours, whatever the scheme: they are dropped", "mail", "send", null],
    ["The service says nothing of this action", "ipfs", "store", '{"cid":"bafkreih7…q4my","bytes":183442,"host":"psiber","sealed":true}'],
    ["Says nothing, and the schema gives no readable arguments", "psitube", "rate", null],
];

export const describePage = async (stage: HTMLElement) => {
    const said = await Promise.all(SHOWN.map(([, service, method, args]) => data.describe(service, method, args).catch(() => "failed" as const)));
    stage.replaceChildren(
        h(
            "section",
            { class: "settings solo" },
            h(
                "div",
                { class: "settings-main" },
                h("header", { class: "page-head" }, tile("activity", "pink", "big"), h("div", {}, h("h2", {}, "What a service says of its action"), h("p", {}, "Home's line above; the service's words in a frame that can do nothing, styled by Home's five classes."))),
                h(
                    "div",
                    { class: "settings-pane" },
                    ...SHOWN.flatMap(([name, service, method, args], n) => [
                        h("h3", { class: "group-title" }, name),
                        h("div", { class: "card padded" }, h("div", { class: "action-wrap" }, actionShown(n + 1, { service, method, sender: "alice", args_json: args, args_len: 96, args_sha256: "3fa9c0d14be27a6658e1f0aa93b5c7d2e4f60718293a4b5c6d7e8f9012c2d1ab", args: "00" }, said[n]))),
                    ]),
                    h("h3", { class: "group-title" }, "The plugin did not answer"),
                    h("div", { class: "card padded" }, h("div", { class: "action-wrap" }, actionShown(SHOWN.length + 1, { service: "tokens", method: "credit", sender: "alice", args_json: SHOWN[0][3], args_len: 96 }, "failed"))),
                ),
            ),
        ),
    );
};
