// A CALL ON THE SCREEN, as the plugin tells it (`call` events) and as the
// carriers' module has its media (../rtc/types.ts).
//
//   - IT RINGS HERE: a sheet over whatever is shown, with who calls and
//     the two answers (and "audio only" for a video call);
//   - THE CALL: its own screen. The other side large, this device's camera
//     small, the name, the time, "verified", and the controls with their
//     words under them. It covers the conversation's pane (a wide frame)
//     or the whole frame (a phone);
//   - LOOKING AT SOMETHING ELSE: the call is a bar above the panes that
//     leads back to it; the sound goes on (it is played by elements that
//     are not part of the screen);
//   - IT ENDED: a line that says how, for a few seconds;
//   - THE MICROPHONE OR THE CAMERA COULD NOT BE HAD: a screen that says
//     which, why, and how to allow it. No call was started.
//
// The state, who is in the call and whether it is VERIFIED are the
// plugin's and nothing else's: "verified" is said only from the event's
// `verified`, and a picture or a sound is only ever one the rtc module
// hands over, which it does only for a connection the plugin verified.
// NOTHING OF A CALL IS PUT IN THE DOCK'S BAR: all of it is in Chat's frame.
import { ChevronDown, Maximize2, Mic, MicOff, Phone, PhoneOff, ShieldCheck, SwitchCamera, Video, VideoOff, Volume2, X } from "lucide-react";
import { type ReactNode, useEffect, useRef, useState, useSyncExternalStore } from "react";
import { createPortal } from "react-dom";
import { useLocation } from "react-router-dom";

import { Account } from "@/components/account";
import { Face, GroupFace } from "@/components/face";
import { useChat, useInfo } from "@/hooks/use-chat";
import { timer } from "@/lib/format";
import { ring } from "@/lib/ring";
import { ALLOWANCE_USED, NO_RELAY, RELAY_ONLY_NO_RELAY, pathSaid } from "@/rtc/ice";
import { type CallLine, type CallPeer, type ConvInfo, ms, why } from "@/plugin";
import type { CallMedia, MediaRefusal, Rtc } from "@/rtc/types";

const isLive = (call: CallLine) => call.state === "ringing-out" || call.state === "connecting" || call.state === "active";

/** The module's media of a call, drawn again whenever it changes. */
const useMedia = (rtc: Rtc, call: string): CallMedia => {
    // (A number that moves is all the store is asked for.)
    const stamp = useRef(0);
    useSyncExternalStore(
        (changed) =>
            rtc.subscribe(() => {
                stamp.current++;
                changed();
            }),
        () => stamp.current,
    );
    return rtc.media(call);
};

/** The seconds since `from`, counted while shown. */
const useSeconds = (from: number): number => {
    const [now, setNow] = useState(() => Date.now());
    useEffect(() => {
        if (!from) return;
        setNow(Date.now());
        const tick = setInterval(() => setNow(Date.now()), 1000);
        return () => clearInterval(tick);
    }, [from]);
    return from ? Math.max(0, Math.floor((now - from) / 1000)) : 0;
};

/** A stream in an element. `sound`: an element that only plays (it stays when the screen is put away). */
const Stream = ({ stream, sound, sink, ...rest }: { stream: MediaStream; sound?: boolean; sink?: string; className?: string; "data-testid"?: string; "data-leg"?: string }) => {
    const at = useRef<HTMLVideoElement & HTMLAudioElement>(null);
    useEffect(() => {
        const el = at.current;
        if (!el) return;
        if (!sound) el.muted = true;
        if (el.srcObject !== stream) el.srcObject = stream;
        void el.play?.()?.catch?.(() => undefined);
    }, [stream, sound]);
    useEffect(() => {
        const el = at.current as (HTMLMediaElement & { setSinkId?: (id: string) => Promise<void> }) | null;
        if (sound && sink !== undefined) void el?.setSinkId?.(sink).catch(() => undefined);
    }, [sound, sink]);
    return sound ? <audio ref={at} autoPlay {...rest} /> : <video ref={at} autoPlay playsInline muted {...rest} />;
};

/** Who a call is with, in words and as a face: the group, or the other account. */
const useWho = (call: CallLine) => {
    const { user, person } = useChat();
    const { info } = useInfo(call.conv);
    const other = call.outgoing ? (call.peers[0]?.account ?? info?.members.find((m) => m.account !== user)?.account ?? "") : call.from;
    return { info, other, avatar: (account: string) => info?.members.find((m) => m.account === account)?.avatar ?? person(account)?.avatar };
};

const Who = ({ call, info, other }: { call: CallLine; info: ConvInfo | null; other: string }) => (call.group ? <span className="title-words">{info?.title ?? "Group call"}</span> : <Account name={other} />);

const BigFace = ({ call, info, other, avatar, size }: { call: CallLine; info: ConvInfo | null; other: string; avatar: (account: string) => string | undefined; size: number }) =>
    call.group ? <GroupFace id={call.conv} title={info?.title ?? "#"} size={size} picture={info?.picture} /> : <Face account={other} avatar={avatar(other)} size={size} />;

/** A round control with its word under it. What is pressed is 44 pt at least everywhere (the circle is 56). */
const Control = ({ label, tone, pressed, children, ...rest }: { label: string; tone?: "end" | "accept"; pressed?: boolean; children: ReactNode; onClick: () => void; disabled?: boolean; "data-testid": string }) => (
    <button type="button" className="call-control" data-tone={tone} aria-pressed={pressed} aria-label={label} {...rest}>
        <span className="call-round">{children}</span>
        <span className="call-word">{label}</span>
    </button>
);

// ------------------------------------------------------------ it rings here

const Incoming = ({ call }: { call: CallLine }) => {
    const { rtc, acceptCall } = useChat();
    const { info, other, avatar } = useWho(call);
    const [error, setError] = useState("");
    const [busy, setBusy] = useState(false);
    useEffect(() => ring(true), []);
    const press = (run: () => Promise<unknown>) => () => {
        setError("");
        setBusy(true);
        run()
            .catch((e) => setError(why(e)))
            .finally(() => setBusy(false));
    };
    return (
        <section className="call-incoming" role="alertdialog" aria-label="Incoming call" data-testid="call-incoming" data-call={call.call} data-video={call.video ? "1" : "0"}>
            <div className="call-incoming-who">
                <BigFace call={call} info={info} other={other} avatar={avatar} size={64} />
                <div>
                    <p className="call-incoming-name">
                        <Who call={call} info={info} other={other} />
                    </p>
                    <p className="muted">
                        {call.group ? (
                            <>
                                <Account name={call.from} /> {call.video ? "is video calling the group" : "is calling the group"}
                            </>
                        ) : call.video ? (
                            "Incoming video call"
                        ) : (
                            "Incoming call"
                        )}
                    </p>
                </div>
            </div>
            {error && (
                <p role="alert" className="error">
                    {error}
                </p>
            )}
            <div className="call-controls">
                <Control label="Decline" tone="end" data-testid="call-decline" disabled={busy} onClick={press(() => rtc.decline(call.call))}>
                    <PhoneOff aria-hidden />
                </Control>
                {call.video && (
                    <Control label="Audio only" data-testid="call-accept-audio" disabled={busy} onClick={press(() => acceptCall(call.call, false))}>
                        <Phone aria-hidden />
                    </Control>
                )}
                <Control label="Accept" tone="accept" data-testid="call-accept" disabled={busy} onClick={press(() => acceptCall(call.call, call.video))}>
                    {call.video ? <Video aria-hidden /> : <Phone aria-hidden />}
                </Control>
            </div>
        </section>
    );
};

// ------------------------------------------------------------ the call

const STAGE: Record<CallPeer["state"], string> = { ringing: "Ringing…", connecting: "Connecting…", active: "" };

/** One of the others: its picture where it sends one and the connection is verified, its face otherwise. */
const Tile = ({ peer, media, avatar }: { peer: CallPeer; media: CallMedia; avatar: (account: string) => string | undefined }) => {
    const stream = media.remote.find((r) => r.leg === peer.leg)?.stream;
    const picture = !!stream && peer.verified && peer.video;
    return (
        <div className="call-tile" data-testid="call-tile" data-account={peer.account} data-picture={picture ? "1" : "0"} data-verified={peer.verified ? "1" : "0"}>
            {stream && <Stream stream={stream} className={picture ? "call-picture" : "call-picture off"} data-testid="call-remote" data-leg={peer.leg} />}
            {!picture && <Face account={peer.account} avatar={avatar(peer.account)} size={96} />}
            <p className="call-tile-name">
                <Account name={peer.account} />
                {peer.verified && !peer.audio && <MicOff aria-label="muted" />}
                {STAGE[peer.state] && <span> {STAGE[peer.state]}</span>}
            </p>
        </div>
    );
};

const SAID: Record<"ringing-out" | "connecting", string> = { "ringing-out": "Calling…", connecting: "Connecting…" };

const Live = ({ call, over }: { call: CallLine; over: HTMLElement | null }) => {
    const { rtc, callShown, showCall, setCamera } = useChat();
    const { info, other, avatar } = useWho(call);
    const media = useMedia(rtc, call.call);
    const secs = useSeconds(call.state === "active" ? ms(call.active_ms) : 0);
    const [error, setError] = useState("");
    const said = call.state === "active" ? timer(secs) : SAID[call.state as "ringing-out" | "connecting"];
    const press = (run: () => Promise<unknown>) => () => {
        setError("");
        run().catch((e) => setError(why(e)));
    };
    // (The tone a caller hears while it rings.)
    const ringing = call.state === "ringing-out";
    useEffect(() => (ringing ? ring(false) : undefined), [ringing]);

    // LOOKING AT SOMETHING ELSE puts the call away as a bar; going back to its conversation does not bring it up.
    const { pathname } = useLocation();
    const was = useRef(pathname);
    useEffect(() => {
        if (was.current === pathname) return;
        was.current = pathname;
        if (!pathname.startsWith(`/c/${call.conv}`)) showCall(false);
    }, [pathname, call.conv, showCall]);

    const hangup = press(() => rtc.hangup(call.call));
    const nextOutput = () => {
        const at = media.outputs.findIndex((o) => o.id === media.output);
        rtc.setOutput(call.call, media.outputs[(at + 1) % media.outputs.length].id);
    };
    const output = media.outputs.find((o) => o.id === media.output)?.label ?? "Speaker";
    return (
        <>
            {/* THE SOUND: played here whether the screen or the bar is shown. Only of connections the plugin verified. */}
            <div className="call-sound" aria-hidden>
                {media.remote.map((r) => (
                    <Stream key={r.leg} sound stream={r.stream} sink={media.outputs.length ? media.output : undefined} data-testid="call-sound" data-leg={r.leg} />
                ))}
            </div>
            {callShown ? (
                over &&
                createPortal(
                <section className="call-screen" aria-label="Call" data-testid="call" data-call={call.call} data-state={call.state} data-parties={call.peers.length + 1}>
                    <header className="call-top">
                        <button type="button" className="icon-btn" aria-label="Hide the call" data-testid="call-hide" onClick={() => showCall(false)}>
                            <ChevronDown aria-hidden />
                        </button>
                        <div className="call-title">
                            <b>
                                <Who call={call} info={info} other={other} />
                            </b>
                            <span className="call-said" data-testid="call-said" role="status">
                                {said}
                            </span>
                        </div>
                        <span className="call-badges">
                            {call.verified && (
                                <span className="badge ok" data-testid="call-verified" title="The connection is between the keys the accounts in this call signed. Nobody in between can hear or see it.">
                                    <ShieldCheck aria-hidden /> verified
                                </span>
                            )}
                            {media.route && call.state === "active" && (
                                <span className="badge" data-testid="call-route" data-route={media.route}>
                                    {pathSaid(media.route, media.relayFrom)}
                                </span>
                            )}
                        </span>
                    </header>
                    <div className="call-stage" data-count={Math.max(1, call.peers.length)}>
                        {call.peers.length === 0 ? (
                            <div className="call-tile" data-testid="call-tile">
                                <BigFace call={call} info={info} other={other} avatar={avatar} size={96} />
                            </div>
                        ) : (
                            call.peers.map((peer) => <Tile key={peer.leg} peer={peer} media={media} avatar={avatar} />)
                        )}
                        {media.self && media.camera && <Stream stream={media.self} className="call-self" data-testid="call-self" />}
                    </div>
                    {error && (
                        <p role="alert" className="error center">
                            {error}
                        </p>
                    )}
                    {media.allowanceUsed && (
                        <p className="call-note" data-testid="call-allowance-used">
                            {ALLOWANCE_USED}
                        </p>
                    )}
                    {media.relay && (
                        <p className="call-note" data-testid="call-no-relay" data-why={media.relay}>
                            {NO_RELAY}
                        </p>
                    )}
                    {media.outputs.length === 0 && call.state === "active" && (
                        <p className="call-note" data-testid="call-no-output">
                            The sound plays where this device sends it. This browser does not let a page choose between speaker and earpiece: use the device's own controls.
                        </p>
                    )}
                    <footer className="call-controls">
                        <Control label={media.muted ? "Unmute" : "Mute"} pressed={media.muted} data-testid="call-mute" onClick={() => rtc.setMuted(call.call, !media.muted)}>
                            {media.muted ? <MicOff aria-hidden /> : <Mic aria-hidden />}
                        </Control>
                        <Control label={media.camera ? "Camera off" : "Camera on"} pressed={!media.camera} data-testid="call-camera" onClick={press(() => setCamera(call.call, !media.camera))}>
                            {media.camera ? <Video aria-hidden /> : <VideoOff aria-hidden />}
                        </Control>
                        {media.camera && media.cameras > 1 && (
                            <Control label="Flip" data-testid="call-flip" onClick={press(() => rtc.switchCamera(call.call))}>
                                <SwitchCamera aria-hidden />
                            </Control>
                        )}
                        {media.outputs.length > 1 && (
                            <Control label={output} data-testid="call-output" onClick={nextOutput}>
                                <Volume2 aria-hidden />
                            </Control>
                        )}
                        <Control label={call.state === "ringing-out" ? "Cancel" : call.group ? "Leave" : "End"} tone="end" data-testid="call-end" onClick={hangup}>
                            <PhoneOff aria-hidden />
                        </Control>
                    </footer>
                </section>,
                    over,
                )
            ) : (
                <div className="call-mini" data-testid="call-mini" data-call={call.call} data-state={call.state}>
                    <button type="button" className="call-mini-back" data-testid="call-show" aria-label="Back to the call" onClick={() => showCall(true)}>
                        <Maximize2 aria-hidden />
                        <b>
                            <Who call={call} info={info} other={other} />
                        </b>
                        <span data-testid="call-said">{said}</span>
                        {call.verified && <ShieldCheck aria-label="verified" data-testid="call-verified" />}
                    </button>
                    <button type="button" className="icon-btn" aria-pressed={media.muted} aria-label={media.muted ? "Unmute" : "Mute"} data-testid="call-mute" onClick={() => rtc.setMuted(call.call, !media.muted)}>
                        {media.muted ? <MicOff aria-hidden /> : <Mic aria-hidden />}
                    </button>
                    <button type="button" className="icon-btn call-mini-end" aria-label="End the call" data-testid="call-end" onClick={hangup}>
                        <PhoneOff aria-hidden />
                    </button>
                </div>
            )}
        </>
    );
};

// ------------------------------------------------------------ it ended

/** How a call ended, in words. */
export const endedSaid = (call: Pick<CallLine, "reason" | "outgoing" | "from" | "group">): string => {
    switch (call.reason) {
        case "":
            return "Call ended";
        case "declined":
            return "Declined";
        case "busy":
            return "Busy: they are in another call";
        case "no-answer":
            return "No answer";
        case "missed":
            return `Missed call from @${call.from}`;
        case "cancelled":
            return "Call cancelled";
        case "answered-elsewhere":
            return "Answered on another device";
        case "declined-elsewhere":
            return "Declined on another device";
        case "unverified":
            return "Call ended: the connection was not between the keys the accounts signed. Nothing was sent or played.";
        case "failed":
            return "The call could not be connected";
        case "over":
            return "The call is over";
        case "unreachable":
            return "They cannot be reached: Chat is not open on any of their devices";
        default:
            return `Call ended: ${call.reason}`;
    }
};

const Ended = ({ call }: { call: CallLine }) => {
    const { dismissCall } = useChat();
    return (
        <div className="call-ended" role="status" data-testid="call-ended" data-call={call.call} data-reason={call.reason}>
            <PhoneOff aria-hidden />
            <span>{endedSaid(call)}</span>
            <span className="grow" />
            <button type="button" className="icon-btn" aria-label="Dismiss" onClick={() => dismissCall(call.call)}>
                <X aria-hidden />
            </button>
        </div>
    );
};

// ------------------------------------------------------------ the microphone or the camera could not be had

/** How the person lets Chat have the microphone and camera: theirs to turn on, in the dock's Settings; it holds from Chat's next opening. */
export const BLOCKED_HOW = "In Settings, turn Chat on under “May use the camera and microphone”. Then load this page again and call: the change holds from the next time Chat is opened.";

/** What is said, and how to allow it. */
export const refusedSaid = (kind: MediaRefusal, video: boolean): { title: string; how: string } => {
    const what = video ? "the microphone and the camera" : "the microphone";
    switch (kind) {
        case "blocked":
            return {
                title: `Chat may not use ${what} here`,
                how: `No app may use them until you allow it. ${BLOCKED_HOW}`,
            };
        case "denied":
            return {
                title: `The browser did not let Chat use ${what}`,
                how: "Allow the microphone and camera for this site in the browser's site settings (the icon beside the address), or in the device's privacy settings for this browser. Then call again.",
            };
        case "none":
            return { title: video ? "No microphone or no camera was found" : "No microphone was found", how: video ? "Connect one, or make a voice call instead." : "Connect one, then call again." };
        case "in-use":
            return { title: `Chat could not read ${what}`, how: "Another app may be using it. Close that app, then call again." };
        case "no-relay":
            return { title: "This call cannot connect", how: `${RELAY_ONLY_NO_RELAY} Add a relay server in Home's Settings, or turn “relay only” off, then call again.` };
        case "unsupported":
            return { title: "This browser cannot make calls here", how: "Calls need a browser with WebRTC and a secure (https) page. Messages work as before." };
    }
};

const Refused = ({ kind, video }: { kind: MediaRefusal; video: boolean }) => {
    const { dismissRefused, dockPort } = useChat();
    const { title, how } = refusedSaid(kind, video);
    return (
        <section className="call-refused" role="alertdialog" aria-label={title} data-testid="media-refused" data-kind={kind}>
            {kind === "no-relay" ? <PhoneOff aria-hidden /> : <MicOff aria-hidden />}
            <h2>{title}</h2>
            <p>{how}</p>
            <p className="muted">No call was started, and nothing was sent.</p>
            {kind === "blocked" && dockPort && (
                <button
                    type="button"
                    className="btn primary"
                    data-testid="media-refused-settings"
                    onClick={() => {
                        dismissRefused();
                        dockPort.settings();
                    }}
                >
                    Open Settings
                </button>
            )}
            <button type="button" className={kind === "blocked" && dockPort ? "btn" : "btn primary"} data-testid="media-refused-ok" onClick={dismissRefused}>
                {kind === "blocked" && dockPort ? "Not now" : "OK"}
            </button>
        </section>
    );
};

// ------------------------------------------------------------ all of it

/**
 * Everything of the calls: the bar and the lines above the panes, the sheets over them, and the call's own screen
 * in `over` (the element the shell keeps over the conversation's pane).
 */
export const Calls = ({ over }: { over: HTMLElement | null }) => {
    const { calls, refused } = useChat();
    if (!calls.length && !refused) return null;
    return (
        <div className="calls" data-testid="calls">
            {calls.map((call) => (call.state === "ended" ? <Ended key={call.call} call={call} /> : isLive(call) ? <Live key={call.call} call={call} over={over} /> : <Incoming key={call.call} call={call} />))}
            {refused && <Refused kind={refused.kind} video={refused.video} />}
        </div>
    );
};
