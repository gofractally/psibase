// THE RTC MODULE THAT HAS NO CARRIER (./types.ts), and the part of every
// rtc module that is not built: a call's media.
//
// `callsOnly` passes the call buttons to the plugin, whose `call` events
// the call bar draws; it asks for no camera or microphone and makes no
// connection. `noRtc` is that and nothing more: what `main.tsx` wires where
// the browser has no RTCPeerConnection. It tells the plugin once that there
// is no introducer (`intro_state { up: false }`), and answers the plugin's
// `rtc_offer` / `rtc_answer` with `rtc_failed`: no channel can be made
// here, and saying so at once is better than letting the plugin wait.
import type { Hex } from "@/plugin";

import type { CallMedia, Devices, Rtc, RtcPlugin } from "./types";

/** What a module has of the calls, and how it is given the plugin (`bind`; undefined: the page goes). */
export type CallsOnly = Pick<Rtc, "startCall" | "accept" | "decline" | "hangup" | "setMuted" | "setCamera" | "setScreen" | "access" | "media" | "subscribe" | "attach"> & {
    bind(plugin: RtcPlugin | undefined): void;
    /** Tells the listeners: something they draw changed. */
    told(): void;
};

/** A call's media before anything of it is known. */
export const NO_MEDIA: CallMedia = { muted: false, camera: false, route: null, screen: false, speaking: false, offline: false, people: {} };
/** (No device is looked at where no media is built: nothing is known against any.) */
const DEVICES: Devices = { microphone: "ok", camera: "ok", screen: "ok" };

export const callsOnly = (): CallsOnly => {
    let plugin: RtcPlugin | undefined;
    const media = new Map<Hex, CallMedia>();
    const listeners = new Set<() => void>();
    const of = (call: Hex): CallMedia => media.get(call) ?? NO_MEDIA;
    const told = () => {
        for (const listener of [...listeners]) listener();
    };
    const set = (call: Hex, patch: Partial<CallMedia>) => {
        media.set(call, { ...of(call), ...patch });
        told();
    };
    const need = () => {
        if (!plugin) throw new Error("Chat is still starting.");
        return plugin;
    };
    return {
        bind(to) {
            plugin = to;
            if (!to) media.clear();
        },
        told,
        startCall: async (conv, video) => need().call("call_start", { conv, video }),
        accept: async (call) => void (await need().call("call_accept", { call })),
        decline: async (call) => void (await need().call("call_decline", { call })),
        hangup: async (call) => void (await need().call("call_hangup", { call })),
        setMuted: (call, muted) => set(call, { muted }),
        setCamera: (call, camera) => set(call, { camera }),
        setScreen: (call, screen) => set(call, { screen }),
        access: () => DEVICES,
        media: of,
        subscribe(listener) {
            listeners.add(listener);
            return () => void listeners.delete(listener);
        },
        attach: () => () => undefined,
    };
};

export const noRtc = (): Rtc => {
    const calls = callsOnly();
    return {
        ...calls,
        start(to) {
            calls.bind(to);
            void to.call("intro_state", { up: false }).catch(() => undefined);
            const failed = ({ cid }: { cid: string }) => void to.call("rtc_failed", { cid }).catch(() => undefined);
            const stops = [to.on("rtc_offer", failed), to.on("rtc_answer", failed)];
            return () => {
                stops.forEach((stop) => stop());
                calls.bind(undefined);
            };
        },
        route: () => null,
    };
};
