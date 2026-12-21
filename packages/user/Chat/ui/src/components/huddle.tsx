// A HUDDLE: the small call of a conversation, sound first, at most four
// people (../../../DESIGN.md, "Calls"). It is the call the plugin tells of
// (`call` events) and the carriers' module has the media of
// (../rtc/types.ts), drawn as people know it: ONE control in a
// conversation's head starts it; in a conversation of two it rings the
// other; in a group it is simply on, the conversation says so and who is in
// it, and anybody of the group joins and leaves. The camera is off until a
// person turns theirs on; a person can share their screen.
//
// WHAT IS DRAWN FROM WHAT, and from nothing else:
//   - the call's state, who is in it and whether it is VERIFIED: the
//     plugin's `call` event. "Verified" is said only from the event's
//     `verified`; who is not, from each peer's own flag;
//   - what each person sends (sound, camera, screen, that they speak, that
//     their connection is lost), and what this device may use: the
//     carriers' module. The buttons press the module's callbacks; the
//     module puts each picture into the element a tile hands it;
//   - that a huddle is on in a conversation the person is NOT in, and who
//     is in it: the conversation's own facts (../plugin.ts `HuddleOn`).
//
// A CONTROL THAT WOULD FAIL IS DRAWN DISABLED, WITH ITS REASON BESIDE IT
// (the control names the reason's element: `aria-describedby`).
// HOW A CONNECTION TRAVELS is plumbing: it is said only inside "Details".
import { Headphones, LogOut, Mic, MicOff, MonitorUp, ShieldAlert, ShieldCheck, Video, VideoOff, WifiOff, X } from "lucide-react";
import { type ReactNode, useEffect, useId, useRef, useState } from "react";

import { Account } from "@/components/account";
import { Face } from "@/components/face";
import { useChat, useRtc } from "@/hooks/use-chat";
import { sameAccount } from "@/lib/account";
import { type CallLine, type CallState, type ConvInfo, type Hex, type HuddleOn, why } from "@/plugin";
import type { Access, CallMedia, Devices, PersonMedia } from "@/rtc/types";

// ------------------------------------------------------------------ words

/** What a call's state is called beside the word "Huddle"; "": nothing more is said. */
const SAID: Record<CallState, string> = {
    "ringing-out": "Ringing…",
    "ringing-in": "",
    connecting: "Connecting…",
    active: "",
    ended: "",
};

/**
 * Whether the page has words for a call. The event's `state` is text, and the plugin may come to say a word this
 * page does not know (the event's other fields are typed: a call with no `peers` is not an event at all). Such a
 * call is not drawn.
 */
export const known = (call: CallLine) => Object.prototype.hasOwnProperty.call(SAID, call.state);

/** The person is in it, or rings somebody for it. */
export const inIt = (call: CallLine) => call.state === "ringing-out" || call.state === "connecting" || call.state === "active";

/** What a call is headed with. */
export const headOf = (call: CallLine) => (call.state === "ringing-in" ? "Incoming huddle" : call.state === "ended" ? "Huddle ended" : "Huddle");

/** The id of the small bar of a call (../components/call-bar.tsx): what a control names that is held back because the person is in that call. */
export const miniId = (call: Hex) => `huddle-mini-${call}`;

// ------------------------------------------------------------------ who is in it

export type Seat = {
    account: string;
    me: boolean;
    /** How they are reached: rung and not here yet, being connected, here, or lost for now. */
    state: "ringing" | "connecting" | "on" | "lost";
    /** Whether their binding of the call to their chat key checked; null: not to be said (the call is not on, or the seat is the person's own). */
    verified: boolean | null;
    media: PersonMedia;
};

const QUIET: PersonMedia = { muted: false, camera: false, screen: false, speaking: false, link: "on" };

/**
 * THE PEOPLE OF A CALL, the others first and the person's own seat last: who the plugin names (`from`, `peers`),
 * and in a conversation of two that rings, the account that is rung. Of somebody who is not reached (yet) nothing
 * arrives: no picture and no speaking is drawn for them.
 */
export const seatsOf = (call: CallLine, media: CallMedia, me: (account: string | null) => boolean, user: string, info: ConvInfo | null): Seat[] => {
    const named = [call.from, ...call.peers.map((p) => p.account)];
    if (info && !info.group && call.state === "ringing-out") named.push(...info.members.map((m) => m.account));
    const others = named.filter((a, i, all) => !me(a) && all.findIndex((b) => sameAccount(a, b)) === i);
    const seats = others.map((account): Seat => {
        const sends = media.people[account] ?? QUIET;
        const peer = call.peers.find((p) => p.account === account);
        // (Who rings the person is there, waiting; whom the person rings is not there yet.)
        const state = call.state === "ringing-out" ? "ringing" : call.state === "ringing-in" ? "on" : call.state === "connecting" || sends.link === "connecting" ? "connecting" : media.offline || sends.link === "lost" ? "lost" : "on";
        return { account, me: false, state, verified: call.state === "active" && peer ? peer.verified : null, media: state === "on" ? sends : QUIET };
    });
    if (inIt(call)) seats.push({ account: user, me: true, state: media.offline ? "lost" : "on", verified: null, media: { muted: media.muted, camera: media.camera, screen: media.screen, speaking: media.speaking && !media.muted, link: "on" } });
    return seats;
};

/** How the app shows a person's picture: what the conversation, or the person's own list of people, has of them. */
const useAvatar = (info: ConvInfo | null) => {
    const { person } = useChat();
    return (account: string) => info?.members.find((m) => sameAccount(m.account, account))?.avatar || person(account)?.avatar;
};

/** A person as the app names people: "You"; the words Contacts or Profiles have for them; else the account. */
const Who = ({ account, me, info }: { account: string; me: boolean; info: ConvInfo | null }) => {
    const { person } = useChat();
    if (me) return <>You</>;
    const member = info?.members.find((m) => sameAccount(m.account, account));
    const words = member?.nickname || member?.name || person(account)?.nickname || person(account)?.name;
    return words ? <span className="title-words">{words}</span> : <Account name={account} />;
};

/** The faces of some accounts, small and in a row: who is in a huddle, where there is no room for names. */
export const Faces = ({ accounts, info = null, size = 22 }: { accounts: string[]; info?: ConvInfo | null; size?: number }) => {
    const avatar = useAvatar(info);
    return (
        <span className="huddle-faces" data-testid="huddle-faces">
            {accounts.map((account) => (
                <span key={account} className="huddle-face" data-face={account}>
                    <Face account={account} avatar={avatar(account)} size={size} />
                </span>
            ))}
        </span>
    );
};

// ------------------------------------------------------------------ the people of a huddle, with no picture

const Person = ({ seat, info }: { seat: Seat; info: ConvInfo | null }) => {
    const avatar = useAvatar(info);
    return (
        <li className="huddle-person" data-testid="huddle-person" data-account={seat.account} data-me={seat.me ? "1" : "0"} data-state={seat.state} data-speaking={seat.media.speaking ? "1" : "0"} data-muted={seat.media.muted ? "1" : "0"}>
            <Face account={seat.account} avatar={avatar(seat.account)} size={32} />
            <span className="huddle-name">
                <Who account={seat.account} me={seat.me} info={info} />
            </span>
            {seat.media.muted && <MicOff className="seat-mark" role="img" aria-label="muted" data-testid="seat-muted" />}
            {seat.verified === false && <ShieldAlert className="seat-mark warn-mark" role="img" aria-label="not verified" data-testid="seat-unverified" />}
            {seat.state === "lost" && !seat.me && (
                <span className="seat-lost" data-testid="seat-lost">
                    <WifiOff aria-hidden /> Reconnecting…
                </span>
            )}
        </li>
    );
};

// ------------------------------------------------------------------ the pictures

/** One person's camera, or the screen they share: the module puts the picture into this tile's own element; with the camera off, their face. */
const Tile = ({ call, seat, what, info }: { call: Hex; seat: Seat; what: "camera" | "screen"; info: ConvInfo | null }) => {
    const { rtc } = useChat();
    const avatar = useAvatar(info);
    const into = useRef<HTMLDivElement>(null);
    const pictured = what === "screen" ? seat.media.screen : seat.media.camera;
    useEffect(() => (pictured && into.current ? rtc.attach(call, into.current, { account: seat.account, what }) : undefined), [rtc, call, seat.account, what, pictured]);
    return (
        <figure
            className="tile"
            data-testid={what === "screen" ? "huddle-shared" : "huddle-tile"}
            data-account={seat.account}
            data-me={seat.me ? "1" : "0"}
            data-state={seat.state}
            data-pictured={pictured ? "1" : "0"}
            data-speaking={what === "camera" && seat.media.speaking ? "1" : "0"}
            data-muted={seat.media.muted ? "1" : "0"}
        >
            {pictured ? <div ref={into} className="tile-media" data-call-media={call} /> : <Face account={seat.account} avatar={avatar(seat.account)} size={48} />}
            <figcaption>
                {what === "camera" && seat.media.muted && <MicOff role="img" aria-label="muted" data-testid="seat-muted" />}
                {what === "camera" && seat.verified === false && <ShieldAlert className="warn-mark" role="img" aria-label="not verified" data-testid="seat-unverified" />}
                {what === "camera" && seat.state === "lost" && !seat.me && <WifiOff role="img" aria-label="reconnecting" data-testid="seat-lost" />}
                <span className="tile-who">
                    {what === "camera" ? (
                        <Who account={seat.account} me={seat.me} info={info} />
                    ) : seat.me ? (
                        "Your screen"
                    ) : (
                        <>
                            <Who account={seat.account} me={false} info={info} />
                            {"’s screen"}
                        </>
                    )}
                </span>
            </figcaption>
        </figure>
    );
};

/** THE PICTURES: everybody's tile in a grid; where somebody shares a screen, the screen large and the people small under it. */
const Stage = ({ call, seats, info }: { call: Hex; seats: Seat[]; info: ConvInfo | null }) => {
    const sharer = seats.find((s) => s.media.screen);
    return (
        <div className="huddle-stage" data-testid="huddle-stage" data-layout={sharer ? "screen" : "grid"}>
            {sharer && <Tile call={call} seat={sharer} what="screen" info={info} />}
            <div className="huddle-tiles" data-count={seats.length}>
                {seats.map((seat) => (
                    <Tile key={seat.account} call={call} seat={seat} what="camera" info={info} />
                ))}
            </div>
        </div>
    );
};

// ------------------------------------------------------------------ what this device may not use, and why

type Device = keyof Devices;
export type Reason = { id: string; access: Exclude<Access, "ok">; devices: Device[]; words: string };

const CALLED: Record<Device, string> = { microphone: "microphone", camera: "camera", screen: "screen sharing" };
const listed = (devices: Device[]) => devices.map((d) => CALLED[d]).join(" and ");
const WORDS: Record<Reason["access"], (devices: Device[]) => string> = {
    "not-allowed": (devices) => `${listed(devices).replace(/^./, (c) => c.toUpperCase())} ${devices.length > 1 ? "are" : "is"} off for Chat`,
    refused: (devices) => `This browser blocked the ${listed(devices)}`,
    unsupported: (devices) => `This browser has no ${listed(devices)}`,
};

/** WHY CONTROLS ARE HELD BACK, each reason once: the devices of one kind of refusal are said together. `id`: what the ids of the reasons' elements begin with. */
export const reasonsOf = (access: Devices, id: string): Reason[] =>
    (["not-allowed", "refused", "unsupported"] as const).flatMap((kind) => {
        const devices = (["microphone", "camera", "screen"] as const).filter((d) => access[d] === kind);
        return devices.length ? [{ id: `${id}-${kind}`, access: kind, devices, words: WORDS[kind](devices) }] : [];
    });

const Reasons = ({ reasons }: { reasons: Reason[] }) => {
    const { mediaSettings } = useChat();
    if (!reasons.length) return null;
    return (
        <ul className="huddle-why">
            {reasons.map((reason) => (
                <li key={reason.id} id={reason.id} data-testid="huddle-why" data-access={reason.access} data-devices={reason.devices.join(" ")}>
                    <span>{reason.words}</span>{" "}
                    {/* (Home's setting is the account's own: the way there is offered beside the reason, and only for that reason.) */}
                    {reason.access === "not-allowed" && mediaSettings && (
                        <button type="button" className="text-btn" data-testid="huddle-settings" onClick={mediaSettings}>
                            Settings
                        </button>
                    )}
                </li>
            ))}
        </ul>
    );
};

// ------------------------------------------------------------------ the controls

const Control = ({ id, label, pressed, held, danger, children, onPress }: { id: string; label: string; pressed?: boolean; held?: string; danger?: boolean; children: ReactNode; onPress: () => void }) => (
    <button type="button" className={danger ? "btn ctl danger" : "btn ctl"} data-testid={`huddle-${id}`} aria-label={label} title={label} aria-pressed={pressed} disabled={!!held} aria-describedby={held} onClick={onPress}>
        {children}
        <span className="ctl-word">{label}</span>
    </button>
);

/** Mute, Camera, Share screen, Leave. `small`: Mute and Leave only (the small bar), and no reasons drawn here: `held` then names where the reason is. */
export const Controls = ({ call, small, held, onError }: { call: Hex; small?: boolean; held?: string; onError: (text: string) => void }) => {
    const rtc = useRtc();
    const { endCall } = useChat();
    const id = useId();
    const media = rtc.media(call);
    const access = rtc.access();
    const reasons = reasonsOf(access, id);
    const whyNot = (device: Device) => (access[device] === "ok" ? undefined : (held ?? reasons.find((r) => r.devices.includes(device))?.id));
    return (
        <>
            <div className="huddle-controls" data-testid="huddle-controls">
                {/* (A microphone that cannot be used is not heard: the control is drawn as muted.) */}
                <Control id="mute" label="Mute" pressed={media.muted || access.microphone !== "ok"} held={whyNot("microphone")} onPress={() => rtc.setMuted(call, !media.muted)}>
                    {media.muted || access.microphone !== "ok" ? <MicOff aria-hidden /> : <Mic aria-hidden />}
                </Control>
                {!small && (
                    <>
                        <Control id="camera" label="Camera" pressed={media.camera} held={whyNot("camera")} onPress={() => rtc.setCamera(call, !media.camera)}>
                            {media.camera ? <Video aria-hidden /> : <VideoOff aria-hidden />}
                        </Control>
                        <Control id="screen" label="Share screen" pressed={media.screen} held={whyNot("screen")} onPress={() => rtc.setScreen(call, !media.screen)}>
                            <MonitorUp aria-hidden />
                        </Control>
                    </>
                )}
                <Control id="leave" label="Leave" danger onPress={() => void endCall(call, "leave").catch((e) => onError(why(e)))}>
                    <LogOut aria-hidden />
                </Control>
            </div>
            {!small && <Reasons reasons={reasons} />}
        </>
    );
};

// ------------------------------------------------------------------ a huddle the person is in, or is rung for: in its conversation

/** How each other person's connection stands: said here and nowhere else on the page. */
const Details = ({ seats, info }: { seats: Seat[]; info: ConvInfo | null }) => {
    const rtc = useRtc();
    return (
        <details className="huddle-details" data-testid="huddle-details">
            <summary>Details</summary>
            <ul>
                {seats
                    .filter((seat) => !seat.me)
                    .map((seat) => {
                        const route = rtc.route(seat.account);
                        return (
                            <li key={seat.account} data-account={seat.account}>
                                <Who account={seat.account} me={false} info={info} />
                                <span data-testid="details-verified">{seat.verified ? "Verified" : "Not verified"}</span>
                                {route && <span data-testid="details-route">{route === "relayed" ? "Relayed" : "Direct"}</span>}
                            </li>
                        );
                    })}
            </ul>
        </details>
    );
};

export const HuddlePanel = ({ call, info }: { call: CallLine; info: ConvInfo | null }) => {
    const rtc = useRtc();
    const { me, user, endCall, dismissCall } = useChat();
    const [error, setError] = useState("");
    const sends = rtc.media(call.call);
    // (A microphone that cannot be used is not heard: the person's own seat is drawn as muted, as their control is.)
    const media = rtc.access().microphone === "ok" ? sends : { ...sends, muted: true };
    const seats = seatsOf(call, media, me, user, info);
    const live = inIt(call);
    const others = seats.filter((seat) => !seat.me);
    const pictured = live && seats.some((seat) => seat.media.camera || seat.media.screen);
    const press = (run: () => Promise<unknown>) => () => {
        setError("");
        run().catch((e) => setError(why(e)));
    };
    const said = call.state === "ended" ? call.reason : live && media.offline ? "No connection" : call.state === "active" && !others.length ? "Waiting for others…" : SAID[call.state];
    return (
        <section className="huddle" data-testid="huddle" data-call={call.call} data-state={call.state} data-offline={live && media.offline ? "1" : "0"} aria-label="Huddle">
            <div className="huddle-line">
                <span className="huddle-head">
                    <Headphones aria-hidden />
                    <b>{headOf(call)}</b>
                </span>
                {said && (
                    <span className="muted huddle-said" data-testid="huddle-said">
                        {live && media.offline && <WifiOff aria-hidden />}
                        {said}
                    </span>
                )}
                {call.state === "active" &&
                    others.length > 0 &&
                    (call.verified ? (
                        <span className="badge ok" data-testid="huddle-verified">
                            <ShieldCheck aria-hidden /> Verified
                        </span>
                    ) : (
                        <span className="badge warn" data-testid="huddle-unverified">
                            <ShieldAlert aria-hidden /> Not verified
                        </span>
                    ))}
                <span className="grow" />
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
                {call.state === "ended" && (
                    <button type="button" className="icon-btn" aria-label="Dismiss" data-testid="huddle-dismiss" onClick={() => dismissCall(call.call)}>
                        <X aria-hidden />
                    </button>
                )}
            </div>
            {pictured && <Stage call={call.call} seats={seats} info={info} />}
            {call.state !== "ended" && (
                <div className="huddle-row">
                    {!pictured && (
                        <ul className="huddle-people" data-testid="huddle-people">
                            {seats.map((seat) => (
                                <Person key={seat.account} seat={seat} info={info} />
                            ))}
                        </ul>
                    )}
                    {live && <Controls call={call.call} onError={setError} />}
                    {call.state === "active" && others.length > 0 && <Details seats={seats} info={info} />}
                </div>
            )}
            {error && (
                <p role="alert" className="error" data-testid="huddle-error">
                    {error}
                </p>
            )}
        </section>
    );
};

// ------------------------------------------------------------------ a huddle that is on, and the person is not in it

/**
 * THE CONVERSATION'S HEAD SAYS THAT A HUDDLE IS ON: who is in it, how many, and Join. Join is held back where the
 * huddle is full (the reason beside it) and while the person is in another call (the reason is that call's own bar).
 */
export const HuddleOnLine = ({ conv, huddle, info, onError }: { conv: Hex; huddle: HuddleOn; info: ConvInfo | null; onError: (text: string) => void }) => {
    const { rtc, inCall } = useChat();
    const [busy, setBusy] = useState(false);
    const id = useId();
    const elsewhere = inCall && inCall.conv !== conv ? inCall : undefined;
    const held = huddle.full ? `${id}-full` : elsewhere ? miniId(elsewhere.call) : undefined;
    const join = () => {
        setBusy(true);
        onError("");
        rtc.accept(huddle.call)
            .catch((e) => onError(`The huddle could not be joined: ${why(e)}`))
            .finally(() => setBusy(false));
    };
    return (
        <div className="huddle-on" data-testid="huddle-on" data-call={huddle.call} data-full={huddle.full ? "1" : "0"}>
            <Headphones aria-hidden />
            <Faces accounts={huddle.people} info={info} />
            <span data-testid="huddle-count">{huddle.people.length} in a huddle</span>
            {huddle.full && (
                <span className="badge" id={`${id}-full`} data-testid="huddle-full">
                    Full
                </span>
            )}
            <span className="grow" />
            <button type="button" className="btn ok" data-testid="huddle-join" disabled={busy || !!held} aria-describedby={held} onClick={join}>
                <Headphones aria-hidden /> Join
            </button>
        </div>
    );
};

/** A ROW OF THE LIST SAYS THAT A HUDDLE IS ON THERE: the mark, who is in it, how many. (The row leads to the conversation, whose head has Join.) */
export const HuddleMark = ({ huddle }: { huddle: HuddleOn }) => (
    <span className="row-huddle" data-testid="row-huddle" title={`Huddle: ${huddle.people.length} ${huddle.people.length === 1 ? "person" : "people"}`}>
        <Headphones aria-hidden />
        <Faces accounts={huddle.people} size={16} />
        <span data-testid="row-huddle-count">{huddle.people.length}</span>
    </span>
);
