// A CALL, as the plugin tells it (`call` events) and as the carriers'
// module has its media (../rtc/types.ts). The state, who is in it and
// whether it is VERIFIED are the plugin's and nothing else's: "verified" is
// said only from the event's `verified`. "direct" / "relayed" is said only
// from what the rtc module read of the connection, and nothing is said
// where it has not. The buttons press the module's callbacks; the module
// puts the pictures and the sound into the element handed to `attach`.
import { Mic, MicOff, Phone, PhoneOff, ShieldCheck, Video, VideoOff, X } from "lucide-react";
import { useEffect, useRef, useState, useSyncExternalStore } from "react";

import { Account } from "@/components/account";
import { Drawn } from "@/components/drawn";
import { useChat } from "@/hooks/use-chat";
import { type CallLine, why } from "@/plugin";

const SAID: Record<CallLine["state"], (video: boolean) => string> = {
    "ringing-out": (video) => (video ? "Video calling…" : "Calling…"),
    "ringing-in": (video) => (video ? "Incoming video call" : "Incoming call"),
    connecting: () => "Connecting…",
    active: (video) => (video ? "Video call" : "Call"),
    ended: () => "Call ended",
};

/**
 * Whether the page has words for a call. The event's `state` is text, and the plugin may come to say a word this
 * page does not know (the event's other fields are typed: a call with no `peers` is not an event at all). Such a
 * call is not drawn.
 */
const known = (call: CallLine) => Object.prototype.hasOwnProperty.call(SAID, call.state);

const Call = ({ call }: { call: CallLine }) => {
    const { rtc, me, dismissCall } = useChat();
    // (A change of any call's media draws this one again: a number that moves is all the store is asked for.)
    const stamp = useRef(0);
    useSyncExternalStore(
        (changed) =>
            rtc.subscribe(() => {
                stamp.current++;
                changed();
            }),
        () => stamp.current,
    );
    const media = rtc.media(call.call);
    const [error, setError] = useState("");
    const stage = useRef<HTMLDivElement>(null);
    useEffect(() => (stage.current ? rtc.attach(call.call, stage.current) : undefined), [rtc, call.call]);
    const press = (run: () => Promise<unknown>) => () => {
        setError("");
        run().catch((e) => setError(why(e)));
    };
    // (Who else is in it: the person's own account is known by its number, however the plugin words it.)
    const others = [call.from, ...call.peers.map((p) => p.account)].filter((a, i, all) => !me(a) && all.indexOf(a) === i);
    const live = call.state === "ringing-out" || call.state === "connecting" || call.state === "active";
    return (
        <section className="call" data-testid="call" data-call={call.call} data-state={call.state} aria-label="Call">
            <div className="call-line">
                <span className="call-who">
                    <b>{SAID[call.state](call.video)}</b>
                    {others.map((account) => (
                        <Account key={account} name={account} />
                    ))}
                    {call.state === "ended" && call.reason && <span className="muted">{call.reason}</span>}
                </span>
                {call.verified && call.state !== "ended" && (
                    <span className="badge ok" data-testid="call-verified">
                        <ShieldCheck aria-hidden /> verified
                    </span>
                )}
                {media.route && call.state === "active" && (
                    <span className="badge" data-testid="call-route">
                        {media.route}
                    </span>
                )}
                <span className="grow" />
                {call.state === "ringing-in" && (
                    <>
                        <button type="button" className="btn ok" onClick={press(() => rtc.accept(call.call))}>
                            <Phone aria-hidden /> Accept
                        </button>
                        <button type="button" className="btn danger" onClick={press(() => rtc.decline(call.call))}>
                            <PhoneOff aria-hidden /> Decline
                        </button>
                    </>
                )}
                {live && (
                    <>
                        <button type="button" className="btn" aria-pressed={media.muted} onClick={() => rtc.setMuted(call.call, !media.muted)}>
                            {media.muted ? <MicOff aria-hidden /> : <Mic aria-hidden />} {media.muted ? "Unmute" : "Mute"}
                        </button>
                        {call.video && (
                            <button type="button" className="btn" aria-pressed={media.camera} onClick={() => rtc.setCamera(call.call, !media.camera)}>
                                {media.camera ? <Video aria-hidden /> : <VideoOff aria-hidden />} {media.camera ? "Camera off" : "Camera on"}
                            </button>
                        )}
                        <button type="button" className="btn danger" onClick={press(() => rtc.hangup(call.call))}>
                            <PhoneOff aria-hidden /> Hang up
                        </button>
                    </>
                )}
                {call.state === "ended" && (
                    <button type="button" className="icon-btn" aria-label="Dismiss" onClick={() => dismissCall(call.call)}>
                        <X aria-hidden />
                    </button>
                )}
            </div>
            {error && (
                <p role="alert" className="error">
                    {error}
                </p>
            )}
            {/* The module's own elements go here. */}
            <div ref={stage} className="call-stage" data-call-media={call.call} />
        </section>
    );
};

export const CallBar = () => {
    const { calls } = useChat();
    const drawn = calls.filter(known);
    if (!drawn.length) return null;
    return (
        <div className="calls">
            {drawn.map((call) => (
                <Drawn
                    key={call.call}
                    of={call}
                    instead={
                        <section className="call" data-testid="unshown" aria-label="Call">
                            <span className="muted">This call cannot be shown.</span>
                        </section>
                    }
                >
                    <Call call={call} />
                </Drawn>
            ))}
        </div>
    );
};
