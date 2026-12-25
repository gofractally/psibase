// THE SMALL BAR OF A HUDDLE, at the top of every screen but one: a call
// the person is in (or that rings here) is drawn in full in its own
// conversation (./huddle.tsx `HuddlePanel`), and while they look at
// anything else it stays here, small: whose conversation it is, who is in
// it, Mute and Leave, and a press on it leads back. A huddle goes on while
// the person reads another conversation.
//
// The call's state and who is in it are the plugin's `call` event; what is
// muted is the carriers' module's (../rtc/types.ts). THE SOUND of every
// call is the module's too, and it is handed its element HERE, where it
// stays whichever screen is shown.
import { Headphones, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { Link, useLocation } from "react-router-dom";

import { Drawn } from "@/components/drawn";
import { Controls, Faces, headOf, inIt, known, miniId, reasonsOf, seatsOf } from "@/components/huddle";
import { useChat, useRtc } from "@/hooks/use-chat";
import { Title } from "@/pages/list";
import type { CallLine, ConvLine, Hex } from "@/plugin";

/** Where the module puts a call's sound (its own elements), for as long as the call is told of. */
const Sound = ({ call }: { call: Hex }) => {
    const { rtc } = useChat();
    const into = useRef<HTMLDivElement>(null);
    useEffect(() => (into.current ? rtc.attach(call, into.current) : undefined), [rtc, call]);
    return <div ref={into} className="call-sound" data-call-media={call} hidden />;
};

const Mini = ({ call, line }: { call: CallLine; line: ConvLine | undefined }) => {
    const rtc = useRtc();
    const { me, user, endCall, dismissCall } = useChat();
    const [error, setError] = useState("");
    const media = rtc.media(call.call);
    const live = inIt(call);
    const seats = seatsOf(call, media, me, user, null);
    // (The one control here that a device can hold back is Mute: why is said in this bar, in place of the call's state.)
    const held = live ? reasonsOf(rtc.access(), miniId(call.call)).find((reason) => reason.devices.includes("microphone")) : undefined;
    const said = held?.words ?? (call.state === "ended" ? call.reason : live && media.offline ? "No connection" : call.state === "ringing-out" ? "Ringing…" : call.state === "connecting" ? "Connecting…" : "");
    const press = (run: () => Promise<unknown>) => () => {
        setError("");
        run().catch((e) => setError(e instanceof Error ? e.message : String(e)));
    };
    return (
        <section className="huddle-mini" id={miniId(call.call)} data-testid="huddle-mini" data-call={call.call} data-state={call.state} aria-label="Huddle">
            <Link to={`/c/${call.conv}`} className="huddle-back" data-testid="huddle-back">
                <Headphones aria-hidden />
                <Faces accounts={seats.filter((seat) => !seat.me).map((seat) => seat.account)} />
                <span className="huddle-mini-words">
                    {/* (A huddle the person is in is known by its mark and its conversation: no word more.) */}
                    {(!live || !line) && <b>{headOf(call)}</b>}{" "}
                    {line && (
                        <span className="huddle-mini-title">
                            <Title line={line} />
                        </span>
                    )}
                </span>
            </Link>
            {said && (
                <span className="muted huddle-mini-said" id={held?.id} data-testid="huddle-mini-said">
                    {said}
                </span>
            )}
            {call.state === "ringing-in" && (
                <span className="huddle-answer">
                    <button type="button" className="btn ok" data-testid="huddle-join" onClick={press(() => rtc.accept(call.call))}>
                        <Headphones aria-hidden /> Join
                    </button>
                    <button type="button" className="btn danger" data-testid="huddle-decline" onClick={press(() => endCall(call.call, "decline"))}>
                        Decline
                    </button>
                </span>
            )}
            {live && <Controls call={call.call} small held={held?.id} onError={setError} />}
            {call.state === "ended" && (
                <button type="button" className="icon-btn" aria-label="Dismiss" data-testid="huddle-dismiss" onClick={() => dismissCall(call.call)}>
                    <X aria-hidden />
                </button>
            )}
            {error && (
                <p role="alert" className="error" data-testid="huddle-error">
                    {error}
                </p>
            )}
        </section>
    );
};

/** `lines`: the conversations the list shows, for the name of the one a call is in. */
export const CallBar = ({ lines }: { lines: ConvLine[] }) => {
    const { calls } = useChat();
    const { pathname } = useLocation();
    const drawn = calls.filter(known);
    if (!drawn.length) return null;
    // (A call whose conversation is the screen shown is drawn there, in full.)
    const small = drawn.filter((call) => pathname !== `/c/${call.conv}`);
    return (
        <div className="calls" data-testid="calls">
            {drawn.map((call) => (
                <Sound key={call.call} call={call.call} />
            ))}
            {small.map((call) => (
                <Drawn
                    key={call.call}
                    of={call}
                    instead={
                        <section className="huddle-mini" data-testid="unshown" aria-label="Huddle">
                            <span className="muted">This huddle cannot be shown.</span>
                        </section>
                    }
                >
                    <Mini call={call} line={lines.find((line) => line.conv === call.conv)} />
                </Drawn>
            ))}
        </div>
    );
};
