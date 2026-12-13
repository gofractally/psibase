// THE RTC MODULE THAT HAS NO CARRIER (./types.ts): what `main.tsx` wires
// where the browser has no RTCPeerConnection. It tells the plugin once that
// there is no introducer (`intro_state { up: false }`), and answers the
// plugin's `rtc_offer` / `rtc_answer` with `rtc_failed`: no channel can be
// made here, and saying so at once is better than letting the plugin wait.
// A CALL cannot be made here either: the buttons reject with the typed
// `MediaRefused("unsupported")`, which the screen says in plain words; a
// call that somehow rings can be declined.
import { NO_MEDIA } from "./media";
import { MediaRefused, type Rtc, type RtcPlugin } from "./types";

export const noRtc = (): Rtc => {
    let plugin: RtcPlugin | undefined;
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
                plugin = undefined;
            };
        },
        startCall: async (_conv, video) => Promise.reject(new MediaRefused("unsupported", video)),
        accept: async (_call, video) => Promise.reject(new MediaRefused("unsupported", video)),
        decline: async (call) => void (await need().call("call_decline", { call })),
        hangup: async (call) => void (await need().call("call_hangup", { call })),
        setMuted: () => undefined,
        setCamera: async () => undefined,
        switchCamera: async () => undefined,
        setOutput: () => undefined,
        media: () => NO_MEDIA,
        subscribe: () => () => undefined,
        route: () => null,
    };
};
