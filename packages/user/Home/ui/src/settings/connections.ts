// "CONNECTIONS", A SECTION OF HOME'S SETTINGS, drawn as the dock has it on claude/chat (Home ui src/main.ts
// `connectionsPanel`, src/relays.ts): inside the account's panel, which drops from under the bar, with "Back" to
// Settings. Not a page of its own. What it holds: what the person's host offers, the person's own STUN and TURN
// servers (empty until they type one; each with its switch, Test and Remove), a form to add one, which is tried
// first, and "Relay only". Nothing here contacts a server but the press on "Test".
// The words are that panel's. What is new here is the host's line, said by what the host answered (the built
// panel has one line for it until the host's door is read). Everything shown comes through src/data.
import { type HostRelay, type Relays, type TestVerdict, data } from "@/data";

import { h, notYet, put, why } from "./dom";
import { later } from "./icons";
import { outsideHosts } from "./outside-hosts";

type Go = (to: string) => void;

const WHAT_IT_MEANS = "A STUN server learns the address your device is seen at. A TURN relay sees the addresses of the people you call and how much is sent, never what is said: that stays sealed between the two devices.";

/** What the person's host offers, in a line. */
const hostWords = (host: HostRelay): string =>
    host.failure === "no-allowance"
        ? `${host.name} has stopped its relay for you: you have used more there than you paid ahead plus what it lets you run up. Nothing is deleted. Pay ahead in Resources and it goes on.`
        : host.failure === "host-unreachable"
          ? `${host.name} did not answer, so its relay is not used now. Your own servers are.`
          : host.offered
            ? `${host.name} relays for you where two devices cannot reach each other. What it carries is counted as transfer, at ${host.name}'s price. Its pass lasts an hour and is renewed by itself.`
            : "Your host offers no relay yet.";

export const connectionsPanel = async (panel: HTMLElement, go: Go) => {
    const head = h("div", { class: "head" }, h("span", {}, "Connections"), h("button", { class: "link", type: "button", onclick: () => go("settings") }, "Back"));
    put(panel, head, h("p", { class: "said" }, "…"));
    let now: { relays: Relays; host: HostRelay; synced: boolean };
    let tests: Record<string, TestVerdict | "testing">;
    // "MAY CONTACT THESE HOSTS" (outside-hosts.ts): its rows stand at the end of this section, drawn again when its list changes.
    const outside = outsideHosts(() => draw());
    let draw = () => put(panel, head, later("connections", "Your own STUN and TURN servers, your host's relay and \"Relay only\" will be set here. Calls and direct connections are not part of this Home yet."), ...outside.rows());
    try {
        [now, tests] = await Promise.all([data.relays(), data.tests()]);
    } catch (error) {
        if (notYet(error)) return draw();
        return put(panel, head, h("p", { class: "said", role: "alert" }, why(error)), h("button", { class: "item", type: "button", onclick: () => void connectionsPanel(panel, go) }, "Try again"));
    }
    let fault = "";
    const set = (relays: Relays) => {
        now = { ...now, relays };
        draw();
        void data.setRelays(relays).catch((error) => ((fault = why(error)), draw()));
    };
    const field = (id: string, label: string, cls = "") => h("input", { id, type: "text", class: cls, "aria-label": label, placeholder: label, autocomplete: "off", autocapitalize: "none", spellcheck: "false" });
    draw = () => {
        const { relays, host, synced } = now;
        const flip = (label: string, small: string, on: boolean, press: () => void) =>
            h("button", { class: "item switch-row", type: "button", role: "switch", "aria-checked": String(on), onclick: press }, h("div", {}, label, h("small", {}, small)), h("span", { class: `switch${on ? " on" : ""}`, "aria-hidden": "true" }));
        put(
            panel,
            head,
            h("p", { class: "said" }, "Calls and direct messages go straight between two devices. Where the devices cannot reach each other, a server helps: a STUN server tells a device its address, a TURN relay passes the sealed data on."),
            h("div", { class: "head" }, h("span", {}, "Your host")),
            h("div", { class: "item words", id: "relay-host" }, hostWords(host)),
            h("div", { class: "head" }, h("span", {}, "Your own servers")),
            ...(relays.servers.length
                ? relays.servers.map((server) => {
                      const test = tests[server.url];
                      const what = server.url.startsWith("stun:") ? "STUN" : `Relay, as ${server.username}`;
                      const result = test === "testing" ? "Testing…" : test ? test.words : server.on ? "On" : "Off: used by nothing";
                      const urlLine = h("span", { class: "relay-url" }, server.url);
                      const row = flip("", `${what}. ${result}`, server.on, () => set({ ...relays, servers: relays.servers.map((s) => (s.url === server.url ? { ...s, on: !s.on } : s)) }));
                      row.firstElementChild!.prepend(urlLine);
                      const small = row.querySelector("small")!;
                      if (test && test !== "testing" && test.ok !== null) small.className = test.ok ? "relay-ok" : "relay-bad";
                      const run = async () => {
                          tests = { ...tests, [server.url]: "testing" };
                          draw();
                          tests = { ...tests, [server.url]: await data.testRelay(server.url) };
                          draw();
                      };
                      return h(
                          "div",
                          { class: "relay-row" },
                          row,
                          h("div", { class: "relay-acts" }, h("button", { class: "link", type: "button", disabled: test === "testing", onclick: () => void run() }, "Test"), h("button", { class: "link", type: "button", "aria-label": `Remove ${server.url}`, onclick: () => set({ ...relays, servers: relays.servers.filter((s) => s.url !== server.url) }) }, "Remove")),
                      );
                  })
                : [h("p", { class: "said" }, "None. Nothing is preset: add a server only if you or someone you trust runs one, or you have an account with one.")]),
            h("div", { class: "head" }, h("span", {}, "Add a server")),
            h(
                "form",
                {
                    class: "relay-form",
                    autocomplete: "off",
                    onsubmit: (event) => {
                        event.preventDefault();
                        const value = (id: string) => (panel.querySelector(`#${id}`) as HTMLInputElement).value;
                        void data.addRelay({ url: value("relay-url"), username: value("relay-user"), credential: value("relay-pass") }).then(async (added) => {
                            if (!added.ok) return void ((fault = added.why), draw());
                            fault = "";
                            now = await data.relays();
                            draw();
                        });
                    },
                },
                field("relay-url", "turn:relay.example.com:3478"),
                field("relay-user", "Username (for a relay)"),
                field("relay-pass", "Password (for a relay)", "secret"),
                h("p", { class: "relay-error", role: "alert" }, fault),
                h("button", { class: "relay-add", type: "submit" }, "Add server"),
            ),
            h("p", { class: "said" }, WHAT_IT_MEANS, " Adding a server sends it nothing; it is used when a call or a direct connection is made, and when you press Test."),
            relays.servers.length > 0 &&
                h(
                    "div",
                    { class: "choice" },
                    h("span", {}, "Try first"),
                    h(
                        "div",
                        { class: "seg", role: "radiogroup", "aria-label": "Try first" },
                        h("button", { type: "button", role: "radio", "aria-checked": String(relays.first === "host"), onclick: () => set({ ...relays, first: "host" }) }, "My host's relay"),
                        h("button", { type: "button", role: "radio", "aria-checked": String(relays.first === "own"), onclick: () => set({ ...relays, first: "own" }) }, "My own servers"),
                    ),
                ),
            h("div", { class: "rule" }),
            flip(
                "Relay only",
                relays.relayOnly ? "Your address is never shown to the other side. Where no relay answers, calls and direct connections are not made" : "Off: devices connect directly where they can, and each side then sees the other's address",
                relays.relayOnly,
                () => set({ ...relays, relayOnly: !relays.relayOnly }),
            ),
            h("p", { class: "said" }, synced ? "Kept in your files, sealed with your passkey: the same wherever you sign in." : "Not in your files yet: they could not be written now. Your servers are never kept on a device, so until then they last only while this page is open."),
            ...outside.rows(),
        );
    };
    draw();
};
