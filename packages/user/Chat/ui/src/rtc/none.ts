// THE RTC MODULE THAT HAS NO CARRIER (./types.ts): what `main.tsx` wires
// until the real one is written. It makes no connection, asks for no
// camera or microphone and reaches no introducer. It tells the plugin so
// once (`intro_state { up: false }`), so that the plugin sends by the
// mailbox, and it passes the call buttons to the plugin, whose `call`
// events the call bar draws. The plugin's `rtc_offer` / `rtc_answer` are
// answered `rtc_failed`: no channel can be made here, and saying so at once
// is better than letting the plugin wait.
import type { Hex } from "@/plugin";

import type { CallMedia, Rtc, RtcPlugin } from "./types";

export const noRtc = (): Rtc => {
    let plugin: RtcPlugin | undefined;
    const media = new Map<Hex, CallMedia>();
    const listeners = new Set<() => void>();
    const of = (call: Hex): CallMedia => media.get(call) ?? { muted: false, camera: false, route: null };
    const set = (call: Hex, patch: Partial<CallMedia>) => {
        media.set(call, { ...of(call), ...patch });
        for (const listener of [...listeners]) listener();
    };
    const need = () => {
        if (!plugin) throw new Error("Chat is still starting.");
        return plugin;
    };
    return {
        start(to) {
            plugin = to;
            void to.call("intro_state", { up: false }).catch(() => undefined);
            const failed = ({ cid }: { cid: string }) => void to.call("rtc_failed", { cid }).catch(() => undefined);
            const stops = [to.on("rtc_offer", failed), to.on("rtc_answer", failed)];
            return () => {
                stops.forEach((stop) => stop());
                if (plugin === to) plugin = undefined;
                media.clear();
            };
        },
        startCall: async (conv, video) => need().call("call_start", { conv, video }),
        accept: async (call) => void (await need().call("call_accept", { call })),
        decline: async (call) => void (await need().call("call_decline", { call })),
        hangup: async (call) => void (await need().call("call_hangup", { call })),
        setMuted: (call, muted) => set(call, { muted }),
        setCamera: (call, camera) => set(call, { camera }),
        media: of,
        subscribe(listener) {
            listeners.add(listener);
            return () => void listeners.delete(listener);
        },
        attach: () => () => undefined,
    };
};
