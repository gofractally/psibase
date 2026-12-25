// THE CARRIERS' MODULE ON MADE-UP MEDIA (../rtc/types.ts `Rtc`), for the
// page on made-up data (../mock.tsx) and the unit tests, and for nothing
// else: no camera, no microphone, no screen is asked for, no connection is
// made, and the browser is asked no question.
//
// The buttons go to the plugin as the built module passes them
// (../rtc/none.ts `callsOnly`), and each is written down (`pressed`). What
// the person's own device sends is what they pressed. WHAT OTHERS SEND
// (their sound, camera, screen, that they speak, that their connection is
// lost) and what this device may use is SAID FROM OUTSIDE: by a test, or by
// `window.chatMock`.
//
// A PICTURE IS DRAWN, not played: into the element the page hands over for
// a person's camera goes a made-up portrait (a colour of the account's
// own, a head and shoulders, the account's first letter), and for a shared
// screen a made-up window with a chart.
import { hueOf } from "@/lib/identicon";
import type { Hex } from "@/plugin";
import { NO_MEDIA } from "@/rtc/none";
import type { CallMedia, CallRoute, Devices, PersonMedia, Rtc, RtcPlugin, Stream } from "@/rtc/types";

/** What a person of a call sends before anything was said of them: sound, no picture, connected. */
export const HERE: PersonMedia = { muted: false, camera: false, screen: false, speaking: false, link: "on" };

export type FakeRtc = Rtc & {
    /** What was pressed, and what was handed over and given back, in order. */
    pressed: string[];
    /** What this device's own media is, said from outside (its route, that the network is gone, that the person speaks). */
    mine(call: Hex, patch: Partial<Omit<CallMedia, "people">>): void;
    /** What another person of the call sends, said from outside. */
    person(call: Hex, account: string, patch: Partial<PersonMedia>): void;
    /** How the connection to an account travels. */
    routed(account: string, route: Exclude<CallRoute, null>): void;
    /** What this device may use. */
    devices(patch: Partial<Devices>): void;
};

const SVG = "http://www.w3.org/2000/svg";

/** A made-up picture: `shapes` are [tag, attributes] in a box of `width` by `height` that fills its element. */
const picture = (into: HTMLElement, kind: Stream["what"], width: number, height: number, shapes: [string, Record<string, string | number>, string?][]) => {
    const doc = into.ownerDocument;
    const svg = doc.createElementNS(SVG, "svg");
    svg.setAttribute("viewBox", `0 0 ${width} ${height}`);
    svg.setAttribute("preserveAspectRatio", kind === "camera" ? "xMidYMid slice" : "xMidYMid meet");
    svg.setAttribute("aria-hidden", "true");
    svg.setAttribute("data-made-up", kind);
    for (const [tag, attributes, text] of shapes) {
        const shape = doc.createElementNS(SVG, tag);
        for (const [name, value] of Object.entries(attributes)) shape.setAttribute(name, String(value));
        if (text) shape.textContent = text;
        svg.append(shape);
    }
    into.append(svg);
    return svg;
};

const portrait = (into: HTMLElement, account: string) => {
    const hue = hueOf(account);
    return picture(into, "camera", 160, 120, [
        ["rect", { width: 160, height: 120, fill: `hsl(${hue} 38% 30%)` }],
        ["rect", { y: 84, width: 160, height: 36, fill: `hsl(${hue} 30% 22%)` }],
        ["circle", { cx: 80, cy: 50, r: 22, fill: `hsl(${(hue + 30) % 360} 45% 78%)` }],
        ["path", { d: "M36 120 C36 88 56 78 80 78 C104 78 124 88 124 120 Z", fill: `hsl(${(hue + 180) % 360} 40% 55%)` }],
        ["text", { x: 80, y: 57, "text-anchor": "middle", "font-size": 20, "font-weight": 700, "font-family": "system-ui, sans-serif", fill: `hsl(${hue} 38% 30%)` }, (Array.from(account.replace(/^#/, ""))[0] ?? "?").toUpperCase()],
    ]);
};

const screen = (into: HTMLElement) =>
    picture(into, "screen", 320, 200, [
        ["rect", { width: 320, height: 200, fill: "#f4f4f5" }],
        ["rect", { width: 320, height: 22, fill: "#d4d4d8" }],
        ["circle", { cx: 12, cy: 11, r: 4, fill: "#ef4444" }],
        ["circle", { cx: 26, cy: 11, r: 4, fill: "#f59e0b" }],
        ["circle", { cx: 40, cy: 11, r: 4, fill: "#22c55e" }],
        ["rect", { x: 0, y: 22, width: 70, height: 178, fill: "#e4e4e7" }],
        ...[0, 1, 2, 3, 4].map((i): [string, Record<string, string | number>] => ["rect", { x: 10, y: 36 + i * 16, width: 50 - (i % 2) * 12, height: 6, rx: 3, fill: "#a1a1aa" }]),
        ["rect", { x: 86, y: 36, width: 120, height: 9, rx: 4, fill: "#52525b" }],
        ...[38, 70, 52, 96, 64, 84].map((h, i): [string, Record<string, string | number>] => ["rect", { x: 92 + i * 34, y: 170 - h, width: 22, height: h, rx: 3, fill: i === 3 ? "#0d9488" : "#5eead4" }]),
        ["rect", { x: 86, y: 172, width: 214, height: 2, fill: "#a1a1aa" }],
    ]);

export const fakeRtc = (plugin: RtcPlugin): FakeRtc => {
    const pressed: string[] = [];
    const media = new Map<Hex, CallMedia>();
    const routes = new Map<string, Exclude<CallRoute, null>>();
    let access: Devices = { microphone: "ok", camera: "ok", screen: "ok" };
    const listeners = new Set<() => void>();
    const told = () => {
        for (const listener of [...listeners]) listener();
    };
    const of = (call: Hex): CallMedia => media.get(call) ?? NO_MEDIA;
    const set = (call: Hex, patch: Partial<CallMedia>) => {
        media.set(call, { ...of(call), ...patch });
        told();
    };
    return {
        pressed,
        start: () => () => undefined,
        startCall: (conv, video) => (pressed.push(`start ${video ? "video" : "audio"}`), plugin.call("call_start", { conv, video })),
        accept: async (call) => (pressed.push(`accept ${call}`), void (await plugin.call("call_accept", { call }))),
        decline: async (call) => (pressed.push(`decline ${call}`), void (await plugin.call("call_decline", { call }))),
        hangup: async (call) => (pressed.push(`hangup ${call}`), void (await plugin.call("call_hangup", { call }))),
        setMuted: (call, muted) => (pressed.push(`muted ${muted}`), set(call, { muted })),
        setCamera: (call, camera) => (pressed.push(`camera ${camera}`), set(call, { camera })),
        setScreen: (call, on) => (pressed.push(`screen ${on}`), set(call, { screen: on })),
        access: () => access,
        media: of,
        route: (account) => routes.get(account) ?? null,
        subscribe: (listener) => (listeners.add(listener), () => void listeners.delete(listener)),
        attach(call, into, stream) {
            const what = stream ? ` ${stream.what} ${stream.account}` : "";
            pressed.push(`attach ${call}${what}`);
            const drawn = stream ? (stream.what === "camera" ? portrait(into, stream.account) : screen(into)) : null;
            return () => {
                pressed.push(`detach ${call}${what}`);
                drawn?.remove();
            };
        },
        mine: (call, patch) => set(call, patch),
        person: (call, account, patch) => set(call, { people: { ...of(call).people, [account]: { ...(of(call).people[account] ?? HERE), ...patch } } }),
        routed(account, route) {
            routes.set(account, route);
            told();
        },
        devices(patch) {
            access = { ...access, ...patch };
            told();
        },
    };
};
