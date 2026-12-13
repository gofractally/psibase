// SETTINGS > CONNECTIONS (the dock's own page). The servers that help two devices connect directly: the host's
// own and any the person adds. Each has a switch; they are tried in the order shown; "relay only" hides this
// device's address from the other side; Test contacts one server, on a press; and what each kind of server learns
// is said in plain words. Everything shown comes through src/data.
import { type Connections, type RelayServer, type ServerKind, type TestResult, data } from "@/data";

import { h, put, why } from "./dom";

const KIND: Record<ServerKind, string> = { stun: "finds your address", turn: "relay" };
const LEARNS: Record<ServerKind, string> = {
    stun: "Learns your internet address, and that you are about to connect. Not who with, and nothing you send.",
    turn: "Learns your internet address, the address of who you connect to, when, and how much is sent. It cannot read any of it.",
};

const resultWords = (result: TestResult): HTMLElement =>
    result.ok
        ? h("span", { class: "good" }, `Answered in ${result.ms} ms.`, result.sawAddress ? ` It saw you at ${result.sawAddress}.` : "")
        : h("span", { class: "bad" }, result.words || "It did not answer.");

export const connectionsPage = (stage: HTMLElement, sheet: string | null, go: (to: string) => void) => {
    let now: Connections | undefined;
    const results = new Map<string, TestResult | "testing">();
    let said = "";
    const page = h("section", { class: "page" });
    stage.replaceChildren(page);

    const save = async () => {
        if (!now) return;
        try {
            await data.saveConnections({ order: now.servers.map((s) => s.id), on: Object.fromEntries(now.servers.map((s) => [s.id, s.on])), relayOnly: now.relayOnly });
            said = "";
        } catch (error) {
            said = why(error);
        }
        draw();
    };
    const move = (from: number, to: number) => {
        if (!now || to < 0 || to >= now.servers.length) return;
        now.servers.splice(to, 0, ...now.servers.splice(from, 1));
        draw();
        void save();
    };
    const test = async (server: RelayServer) => {
        results.set(server.id, "testing");
        draw();
        results.set(server.id, await data.testServer(server.id).catch((error): TestResult => ({ ok: false, ms: null, sawAddress: null, words: why(error) })));
        draw();
    };

    const row = (server: RelayServer, i: number, count: number): HTMLElement => {
        const result = results.get(server.id);
        return h(
            "div",
            { class: `server${server.on ? "" : " off"}` },
            h("button", { class: "switch", type: "button", role: "switch", "aria-checked": String(server.on), "aria-label": `Use ${server.address}`, onclick: () => ((server.on = !server.on), draw(), void save()) }),
            h(
                "div",
                { class: "what" },
                h("b", {}, server.source === "host" ? `${server.hostName} · ${KIND[server.kind]}` : server.address),
                h("span", { class: "tag" }, server.source === "host" ? "from your host" : `mine · ${KIND[server.kind]}`),
                h("small", { class: "dimmed" }, server.source === "host" ? `${server.address}${server.price ? ` · billed by ${server.hostName}: ${server.price}` : " · not billed"}` : server.hasLogin ? "signs in with the name and password you gave" : "no sign-in"),
                h("small", { class: "dimmed" }, LEARNS[server.kind]),
            ),
            h(
                "div",
                { class: "acts" },
                h("button", { class: "mini", type: "button", disabled: result === "testing", onclick: () => void test(server) }, result === "testing" ? "Testing…" : "Test"),
                h("button", { class: "mini", type: "button", "aria-label": "Try it earlier", disabled: i === 0, onclick: () => move(i, i - 1) }, "↑"),
                h("button", { class: "mini", type: "button", "aria-label": "Try it later", disabled: i === count - 1, onclick: () => move(i, i + 1) }, "↓"),
                server.source === "mine" &&
                    h("button", { class: "mini", type: "button", "aria-label": `Remove ${server.address}`, onclick: () => void data.removeServer(server.id).then(load) }, "✕"),
            ),
            result && result !== "testing" && h("div", { class: "result" }, resultWords(result)),
        );
    };

    const addSheet = (): HTMLElement[] => {
        let kind: ServerKind = "stun";
        const address = h("input", { type: "text", id: "server-address", placeholder: "stun.example.org:3478", autocomplete: "off", spellcheck: "false" });
        const user = h("input", { type: "text", id: "server-user", autocomplete: "off" });
        const pass = h("input", { type: "password", id: "server-pass", autocomplete: "off" });
        const login = h("div", { hidden: true }, h("label", { for: "server-user" }, "Name"), user, h("label", { for: "server-pass" }, "Password"), pass);
        const fault = h("p", { class: "bad", hidden: true });
        const seg = h("div", { class: "seg", role: "radiogroup", "aria-label": "What it does" });
        const drawSeg = () =>
            seg.replaceChildren(
                ...(["stun", "turn"] as const).map((k) =>
                    h("button", { type: "button", role: "radio", "aria-checked": String(kind === k), onclick: () => ((kind = k), (login.hidden = k !== "turn"), drawSeg()) }, k === "stun" ? "Finds my address (STUN)" : "Relay (TURN)"),
                ),
            );
        drawSeg();
        const add = async () => {
            const at = address.value.trim();
            if (!/^[a-z0-9.-]+(:\d{1,5})?$/i.test(at)) {
                fault.hidden = false;
                fault.textContent = "Give the server's address as name:port, for example stun.example.org:3478.";
                return;
            }
            await data.addServer({ kind, address: at, username: user.value, password: pass.value });
            go("settings/connections");
        };
        return [
            h("div", { id: "sheet-back", onclick: () => go("settings/connections") }),
            h(
                "div",
                { id: "sheet", role: "dialog", "aria-label": "Add a server" },
                h("h2", {}, "Add a server of your own"),
                h("p", { class: "dimmed" }, "Any STUN or TURN server you trust. It is contacted from this device whenever an app connects you to somebody, and it learns what its kind learns (below). Psinet does not check it."),
                seg,
                h("label", { for: "server-address" }, "Address"),
                address,
                login,
                fault,
                h("div", { class: "row" }, h("button", { class: "press", type: "button", onclick: () => void add() }, "Add"), h("button", { class: "press quiet", type: "button", onclick: () => go("settings/connections") }, "Cancel")),
                h("p", { class: "hint" }, "Kept with your settings, sealed, in your own files: the same on all your devices."),
            ),
        ];
    };

    const draw = () => {
        const head = [h("button", { class: "back", type: "button", onclick: () => go("settings") }, "‹ Settings"), h("h1", {}, "Connections")];
        if (!now) return;
        const { servers, host } = now;
        const anyRelay = servers.some((s) => s.kind === "turn" && s.on);
        put(page, 
            ...head,
            h(
                "p",
                { class: "lead" },
                "Chat, calls and Mail between your own devices connect two devices directly when they can. These servers help: one kind tells a device its own address, the other passes everything along when two devices cannot reach each other.",
            ),
            h("h2", { class: "list-head" }, "Tried in this order"),
            servers.length
                ? h("div", { class: "rows-card" }, ...servers.map((server, i) => row(server, i, servers.length)))
                : h("p", { class: "dimmed" }, "No server is set. Two devices on the same network still find each other; otherwise a message waits in your mailbox until the other side fetches it, and calls do not connect."),
            host && !host.offersRelay ? h("p", { class: "hint" }, `${host.name}, your first host, offers no relay. With no relay of your own, two devices that cannot reach each other directly do not connect.`) : false,
            !host ? h("p", { class: "hint" }, "You have chosen no host. A host can offer both kinds of server; hosts are chosen in the Hosts app.") : false,
            h("div", { class: "row" }, h("button", { class: "press quiet", type: "button", onclick: () => go("settings/connections?sheet=add") }, "Add a server of my own")),
            said ? h("p", { class: "bad" }, said) : false,
            h("h2", { class: "list-head", style: "margin-top:28px" }, "Your address"),
            h(
                "div",
                { class: "rows-card" },
                h(
                    "div",
                    { class: "setting" },
                    h(
                        "div",
                        { class: "what" },
                        h("b", {}, "Relay only"),
                        h("small", { class: "dimmed" }, "Connect only through a relay. Whoever you connect to then sees the relay's address and not yours. Connections can be a little slower, and a host bills what it relays."),
                        now.relayOnly && !anyRelay ? h("small", { class: "bad" }, "No relay is switched on: with this on, nothing will connect directly.") : false,
                    ),
                    h("button", { class: "switch", type: "button", role: "switch", "aria-checked": String(now.relayOnly), "aria-label": "Relay only", onclick: () => ((now!.relayOnly = !now!.relayOnly), draw(), void save()) }),
                ),
            ),
            h("h2", { class: "list-head", style: "margin-top:28px" }, "What each kind learns"),
            h(
                "div",
                { class: "rows-card" },
                h(
                    "ul",
                    { class: "learn" },
                    h("li", {}, h("b", {}, "Finds your address (STUN). "), LEARNS.stun),
                    h("li", {}, h("b", {}, "Relay (TURN). "), LEARNS.turn, " What passes through is sealed between the two devices."),
                    h("li", {}, h("b", {}, "The other side. "), "Sees your internet address when you connect directly, unless Relay only is on."),
                    h("li", {}, h("b", {}, "Test. "), "Contacts that one server from this device, when you press it and not before."),
                ),
            ),
            ...(sheet === "add" ? addSheet() : []),
        );
    };

    const load = async () => {
        put(page, h("button", { class: "back", type: "button", onclick: () => go("settings") }, "‹ Settings"), h("h1", {}, "Connections"), h("div", { class: "wait" }), h("div", { class: "wait" }), h("div", { class: "wait" }));
        try {
            const [connections, tests] = await Promise.all([data.connections(), data.tests()]);
            now = connections;
            for (const [id, result] of Object.entries(tests)) results.set(id, result);
            draw();
        } catch (error) {
            put(page, 
                h("button", { class: "back", type: "button", onclick: () => go("settings") }, "‹ Settings"),
                h("h1", {}, "Connections"),
                h("div", { class: "failed", role: "alert" }, h("p", {}, why(error)), h("button", { class: "press quiet", type: "button", onclick: () => void load() }, "Try again")),
            );
        }
    };
    void load();
};
