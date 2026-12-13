// "MAY CONTACT THESE HOSTS", A GROUP OF SETTINGS > CONNECTIONS: THE MOUNT POINT for the list of hosts outside the network
// that the person let an app contact, as the SUPERVISOR keeps it (Supervisor ui src/host/outside-dock.ts: its dock
// actions `outside-list`, `outside-add`, `outside-remove`). One row a line: the host, which app may contact it (and
// through which app's plugin, where that is another), when it was allowed, and "Remove". Nothing is added here: an
// app asks, and the supervisor's own question is where the person allows it.
// Everything shown comes through src/data (`outsideList`, `outsideRemove`).
import { type OutsideLine, data } from "@/data";

import { h, notYet, why } from "./dom";
import { appTile } from "./icons";

export const OUTSIDE_HOSTS_ID = "connections-outside-hosts";

const day = (ms: number) => new Date(ms).toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });

/** The group's rows, for the pane that holds them; `changed` is called when they are to be drawn again. */
export const outsideHosts = (changed: () => void) => {
    let lines: OutsideLine[] | undefined;
    let said: { words: string; alert: boolean } | undefined;
    const read = () =>
        data.outsideList().then(
            (now) => ((lines = now), (said = undefined), changed()),
            (error) => ((lines = undefined), (said = notYet(error) ? { words: "Not available yet: this Home cannot read the list the supervisor keeps. An app still asks you before it contacts a host outside this network.", alert: false } : { words: why(error), alert: true }), changed()),
        );
    void read();
    const remove = (line: OutsideLine) => void data.outsideRemove({ app: line.app, via: line.via, host: line.host }).then(read, (error) => ((said = { words: why(error), alert: true }), changed()));
    return {
        rows: (): Node[] =>
            [
            h("div", { class: "head", id: OUTSIDE_HOSTS_ID }, h("span", {}, "May contact these hosts")),
            ...(lines ?? []).map((line) =>
                h(
                    "button",
                    { class: "item switch-row outside-host", type: "button", "aria-label": `Stop @${line.app} contacting ${line.host}`, onclick: () => remove(line) },
                    appTile(line.app, line.app),
                    h("div", {}, line.host, h("small", {}, `@${line.app}${line.via !== line.app ? `, through @${line.via}` : ""} may contact it. Allowed ${day(line.at)}`)),
                    h("span", { class: "act danger" }, "Remove"),
                ),
            ),
            lines?.length === 0 && h("p", { class: "said" }, "None. An app asks you before it contacts a host outside this network."),
            !!said && h("p", { class: "said", ...(said.alert ? { role: "alert" } : {}) }, said.words),
            !!lines?.length && h("p", { class: "said" }, "Hosts outside this network that you let an app contact. Removing one stops the app from the next request on; what it keeps there stays there."),
        ].filter((node) => node !== false),
    };
};
