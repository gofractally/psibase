// A host that is NOT in this frame: the messages between the supervisor's
// frame of a tab and the one host its user's tabs share, and both ends.
//
// PLAN A (built): the host runs in a SharedWorker of the supervisor's
// origin, named for the user and the chain, so that every tab of that user
// has one set of plugins and ONE event socket. PLAN B (the same messages
// over a BroadcastChannel to an elected tab) is not built; in a browser
// without SharedWorker a GUEST gets a host in each tab's frame, and an
// ACCOUNT gets none: it is told so (./one-host.ts; gofractally/psibase#3352).
//
// ON SAFARI (checked on Safari itself, 26.3.1: gofractally/psibase#2376) a SharedWorker of one name
// is ANOTHER worker under another app's page: there this is one host per
// user AND app (tabs of one app share it). So nothing may depend on there
// being one host for a user: not one event socket (there is one per app the
// user has open), not one floor in memory, not the order of two apps'
// transactions, not "the other app's plugin is loaded because its tab is
// open". A run on the WebKit build Playwright ships is not evidence here.
//
// What only a document has stays with the frames, and the host asks for it:
//   - who is signed in and their token: said by a frame when it connects
//     (`hello`); the worker is named for that user and takes no other;
//   - the key store: a transaction is sent back to a frame of the app whose
//     page started it (`submit`), which has it signed and says what became
//     of it (`submitted`). With no such frame open, nobody is asking.
// A frame's port has no "closed" event: a frame holds a Web Lock for as long
// as it lives and tells the host its name; the host is granted that lock
// when the frame is gone, and forgets its pages then.
//
// A FREED LOCK DOES NOT SAY THE FRAME'S DOCUMENT IS GONE (gofractally/psibase#3205). Safari KEEPS a page that is left
// for another (the back/forward cache): the kept document's locks are freed, and it still holds the shared worker
// under its name. A worker that ended itself then was handed, ended, to the next page's frame, which was never
// welcomed. So the lock alone only makes the host forget the frame; the host's runner ENDS ITSELF ONLY AT A FRAME'S
// OWN WORD (`bye`), and never while a frame went from it without one (`lastGone`).
import { type Beside, transferOfBeside } from "./beside";
import { type KeyNeeded, type NotEntered, asKeyNeeded, asNotEntered, failure, keyNeededOf, markKeyNeeded, markNotEntered, markSent, notEnteredOf, wasSent } from "./failure";
import { statedBlock } from "./floor-record";
import { hostNumberOf, tellSessionEnded } from "./host-number";
import { appOf } from "./origin";
import { isShell } from "./shell";
import { ticketOf } from "../../../../../shared-ui/lib/show-record.ts";
import type { OutsideRequest, OutsideResponse } from "./outside";
import type { OutsideDoor } from "./outside-client";
import type { AppKeyDoor, AppKeyRequest, AppKeySaid } from "./app-keys";
import { makeOneMemory } from "./room";
import type { Channel, ClientHost, HostErrorCode, Payload, SubmitRequest, Submitted } from "./host";

export type ToHost =
    /**
     * `token`: the user's, if this frame has it at hand (a guest's always);
     * none: the host says whether it needs one (`welcome`).
     * `floor`: the block of this user's transaction of a moment ago, where
     * the frame's origin has a young record of one (floor-record.ts): the
     * host reads nothing below it. A block number; absent: none.
     */
    | {
          t: "hello";
          user: string;
          /** WHILE A ROLE IS IN USE (./acting.ts): the account the plugins and pages of this host are told. A name: the token, the keys and every check stay `user`'s. Absent: `user`. */
          told?: string;
          token: string | undefined;
          chain: string;
          siblingTemplate: string;
          lock: string;
          floor?: number;
      }
    /** `shell`: the frame made this channel as the dock's (./shell.ts), the view of `app`. Said by a frame, which read the page's origin. Any other mark, or a member `terminal` (no frame of this tree says one): no channel is made. */
    /** `page`: the channel is a page of `app` that the person has open (host.ts `Channel.page`), by the frame's word. */
    /** `ticket`: the channel is one that shows a stored action of `app` (host.ts `Channel.ticket`), by the frame's word: the ticket's number in digits. Taken only with the dock's mark, only as a ticket's number (shared-ui/lib/show-record.ts `ticketOf`) and never beside `page`; said any other way, no channel is made. */
    /** `session`: beside a `ticket`, the number of the host the ticket was said on (host.ts `Channel.session`), by the frame's word, which is the dock's. A ticket with none, or with what is no host's number (./host-number.ts `hostNumberOf`): no channel is made. */
    | { t: "attach"; ch: string; app: string; shell?: string; page?: boolean; ticket?: string; session?: number }
    | { t: "detach"; ch: string }
    /**
     * `beside`: the call's byte values, as the page gave them (bytes; host.ts `call`).
     * `reads`: THE CALL ONLY READS (host.ts `ClientHost.call`), by the word of the frame that made the channel (frame.ts
     * `onlyReads`). A frame is this origin's own code, as the host is: its word for the channel's app is taken the
     * same way. Anything but `true` is no word.
     */
    | { t: "call"; ch: string; id: number; method: string; args: string; beside?: Beside; reads?: true }
    /** The page `ch` opens a live query on its app's plugin (`query`: bytes, as the page gave them), and lets go of one (host.ts `live`, `liveStop`). `reads`: as a call's. */
    | { t: "live"; ch: string; id: number; query: Uint8Array; reads?: true }
    | { t: "live-stop"; ch: string; id: number }
    /** The network's name, for the page `ch` (answered as a payload). */
    | { t: "network-name"; ch: string; id: number }
    /**
     * The page `ch` was sent an event (or an answer) of `block` by this frame itself (the legacy relay of a
     * page's own service's events, ../own-events.ts): that page view's floor rises to it (floor.ts), so that
     * what the page reads through its plugin because of the event is not of the block before.
     */
    | { t: "saw"; ch: string; block: number }
    /** The window of the page `ch` came to the front (host.ts `pageFront`): said by its frame, once for a host. Nothing else is in it. */
    | { t: "front"; ch: string }
    /** The dock: the page it showed for `app`'s `request` was closed with nothing decided (host.ts `undecided`). */
    | { t: "undecided"; ch: string; app: string; request: string }
    /** The page asks to go where its refusal pointed (host.ts `proceed`). */
    | { t: "proceed"; ch: string; hop: string }
    /** The dock's answer to the question `ask` that was put to it on the page `ch` (host.ts `backgroundAnswered`). */
    | { t: "background-answer"; ch: string; ask: number; answer: string }
    /** `answers`: what every action of the pushed transaction answered, as the frame that signed read it from the node's reply (host.ts `Submitted.answers`); absent: not said. */
    /** `id`: the transaction's id, 32 bytes as they are, where the frame that signed says it (host.ts `Submitted.id`); absent: not said. */
    | { t: "submitted"; n: number; ok: true; id?: Uint8Array; block?: number; floor?: number; answers?: Uint8Array[] }
    /**
     * `sent`: the signed transaction left for the node before it failed (./failure.ts `wasSent`); absent: it did not, or it is not known.
     * `keyNeeded`: the vault would not sign for the account on this device (./failure.ts `keyNeededOf`); absent: that is not why.
     * `notEntered`: the check the frame that signs made again (or the key store's side after it) refused because an
     * app is not entered as the account in this browser (./failure.ts `notEnteredOf`); absent: that is not why. IN A
     * BROWSER THIS IS THE ONLY WAY THE HOST LEARNS IT: no host a browser makes is handed a reader of the key store
     * (host.ts `stores`), so its own check never refuses so there. It changes nothing of what is signed or sent: the
     * same two names were already in `error`, as a sentence.
     */
    | { t: "submitted"; n: number; ok: false; error: string; sent?: true; keyNeeded?: KeyNeeded; notEntered?: NotEntered }
    /** What became of `outside` number `n`: the outside host's answer, or why there is none. */
    | { t: "outside-answer"; n: number; ok: true; answer: OutsideResponse }
    | { t: "outside-answer"; n: number; ok: false; error: string }
    /** What the vault's frame said of `app-keys` number `n` (app-keys.ts), as it came. */
    | { t: "app-keys-answer"; n: number; said: AppKeySaid }
    /** This frame has made room, as `make-room` number `n` asked. */
    | { t: "room-made"; n: number }
    /**
     * THIS FRAME LEAVES THE HOST AND ITS DOCUMENT STAYS IN USE (no page of it is on this account any more: a role was
     * left, its page was closed). Said before the frame gives its lock up, and never once its own document was left
     * (`pagehide`: frame.ts). It only PERMITS whoever runs the host to end (`lastGone`): a frame whose lock is freed
     * with no such word has VANISHED, and nothing is wrong if the word is lost. Nothing else is in it.
     */
    | { t: "bye" }
    /** The user's token, read from the key store (the answer to `welcome` and `renew`); none: there is none for this user. */
    | { t: "token"; token: string | undefined };

export type FromHost =
    | { t: "payload"; ch: string; payload: Payload }
    /** `needToken`: the host has no token for its user: read it from the key store and say it (`token`). */
    | { t: "welcome"; needToken: boolean }
    /** `ch`: the page of this frame the transaction is for. */
    | { t: "submit"; n: number; ch: string; request: Omit<SubmitRequest, "channel"> }
    /**
     * A request to a host outside the network (outside.ts), for the page `ch` of this frame, asked by the
     * plugin of `via`: the frame has its child `/outside.html` make it (outside-client.ts). The host has
     * checked the user's list; that page checks it again.
     */
    | { t: "outside"; n: number; ch: string; via: string; request: OutsideRequest }
    /** The user's key in an app is to be used by the vault's frame beside this one (app-keys.ts): for the frame's own user, and the app the host names. */
    | { t: "app-keys"; n: number; request: AppKeyRequest }
    /**
     * The host was refused a Wasm memory (./room.ts): the frame makes one of no page and drops it, which collects
     * the frame's own context if the tab is full, and says `room-made`.
     */
    | { t: "make-room"; n: number }
    /** The node no longer takes the token: read it again and say it (`token`). */
    | { t: "renew" }
    | { t: "refused"; reason: string };

/** What of a message to a frame is handed over and not copied: the bytes of a live query's answer, and the byte values of a call's reply. */
export const transferOf = (message: FromHost): Transferable[] =>
    message.t !== "payload" ? [] : message.payload.kind === "live" ? [message.payload.answer.buffer as ArrayBuffer] : message.payload.kind === "reply" && message.payload.ok ? transferOfBeside(message.payload.beside) : [];

/** Either end's port: a MessagePort, or anything that carries these messages. */
export type Port<In, Out> = {
    post(message: Out): void;
    onMessage(handler: (message: In) => void): void;
};

export const APP_PLACEHOLDER = "x-app-placeholder";

// ------------------------------------------------------------ the host's end

type Connected = { port: Port<ToHost, FromHost>; channels: Map<string, Channel> };

/**
 * Serves every frame that connects with ONE host, made at the first `hello`.
 * `make` is given who it is for and how to have a transaction signed.
 */
/** How long the frames are given to state a token the node will take. */
const TOKEN_WAIT_MS = 3000;
/** The frames are asked for the token again at most this often. */
const ASK_AGAIN_MS = 5000;
/** The token a host holds is checked with the node, when a frame joins it, at most this often. */
const CHECK_AGAIN_MS = 5000;
const SIGNED_OUT = "signed-out: the network no longer takes this sign-in; sign in again";

/**
 * Serves every frame that connects with ONE host for their user.
 *
 * THE TOKEN is asked of the key store only when the host has none: the
 * first frame of a user is told so (`welcome`), reads it and states it; a
 * later tab or page of the same user is served with what the host holds
 * and loads nothing to learn who it is. When the node refuses the token
 * the frames are asked for it again, once in a while. A token that differs
 * is taken (the host's socket is made again as it says). If none does in
 * `TOKEN_WAIT_MS`, the session is OVER: the pages are told (their state's
 * user is nobody and the reason says to sign in again), the socket is
 * closed, the refused token is forgotten and not accepted again. A frame
 * that later states another token (somebody signed in again, in any tab)
 * starts a new host, and every page still attached is served by it without
 * a reload.
 *
 * A TOKEN GIVEN UP ELSEWHERE IS NOT REFUSED BY THE NODE: a request that
 * carries it is answered AS NOBODY (a query of the user's own then reads
 * "permission denied: '<user>' must authorize your app to make this
 * query"), so the host never hears `refused`. That is every switch of
 * account on this device: the account switched away from gives its token up
 * (`host:auth`), and its host lives on while any frame of that user does
 * (the dock's tab stays; a second tab). Switched back to, the key store has
 * a new token and this host the old one. So A FRAME THAT JOINS A HOST
 * WHICH ALREADY HOLDS A TOKEN, AND A PAGE ATTACHED TO ONE, HAS IT CHECKED (`stillTaken`: the node is
 * asked whose the token is; one small request, at most once in
 * `CHECK_AGAIN_MS`): if the node no longer takes it for the user the frames
 * are asked for the token as after a refusal, and what pages call
 * meanwhile waits for the answer (a new token, or the session's end).
 * Where the node could not be asked nothing changes.
 *
 * THE FLOOR A FRAME STATES (`hello.floor`: the block of the user's
 * transaction of a moment ago, written down by the frame that had it signed)
 * is given to the host BEFORE it serves anything, and to a live host when a
 * frame that joins states a higher one: the host that held the floor in its
 * memory may have ended with its last tab (a reload) and this one would
 * otherwise answer its first read below the user's own write.
 */
export const serveHost = (
    make: (
        hello: Extract<ToHost, { t: "hello" }>,
        services: {
            /** The user's token as it is now. */
            token(): string | undefined;
            submit(request: SubmitRequest): Promise<Submitted>;
            /**
             * The node refused the token. Whether the frames were asked for it NOW, with a wait of that asking's
             * own (`ask`): false, and the host's event socket, closed for the token, connects again after its
             * ordinary pause (events.ts).
             */
            refused(): boolean;
            /** A request to an outside host for the plugin of `via`, made through the frame that has the page `channel`. */
            outside(request: OutsideRequest, channel: Channel, via: string): Promise<OutsideResponse>;
            /** Has the vault's frame of one of the user's frames use their key in an app (app-keys.ts): of the frame that has the page `channel`, where one is named. */
            appKeys(request: AppKeyRequest, channel?: Channel): Promise<AppKeySaid>;
            /** Has every frame that is on this host make room for a Wasm memory (./room.ts): resolves when each has, or is gone. */
            makeRoom(): Promise<void>;
        },
    ) => Promise<ClientHost>,
    whenGone: (lock: string, run: () => void) => void,
    clock: { now(): number; setTimeout(run: () => void, ms: number): unknown } = {
        now: Date.now,
        setTimeout: (run, ms) => setTimeout(run, ms),
    },
    /**
     * Whether the node still takes `token` as `hello.user`'s: false, it is somebody else's or nobody's now (given
     * up); undefined, the node could not be asked. Not given: never checked.
     */
    stillTaken?: (hello: Extract<ToHost, { t: "hello" }>, token: string) => Promise<boolean | undefined>,
    /** The last frame that was on this host is gone and the host has been ended: see `lastGone`. */
    whenEmpty?: () => void,
) => {
    /** Frames that have connected and not yet said who they are. */
    let arriving = 0;
    let host: Promise<ClientHost> | undefined;
    let first: Extract<ToHost, { t: "hello" }> | undefined;
    let token: string | undefined;
    /** The token the node refused last: never taken again. */
    let retired: string | undefined;
    let signedOut = false;
    /** The highest block a frame has stated as the user's last write (0: none): no host of this user reads below it. */
    let floor = 0;
    let askedAt = -Infinity;
    let waitingForToken = false;
    let checkedAt = -Infinity;
    /** While the token a joining frame found here is in doubt: ends with the node's word, a new token, or the session. */
    let doubt: Promise<void> | undefined;
    let endDoubt: (() => void) | undefined;
    const frames = new Set<Connected>();
    /** The frames that went with no word of their own (their lock was freed and they had not said `bye`): see `lastGone`. */
    const vanished = new Set<Connected>();
    /** Which of this host's lives it is: one more each time everything it knew of its user is forgotten (`forget`). A wait begun in an earlier life is void. */
    let life = 0;
    /** What pages asked before there was a host. */
    let held: (() => void)[] = [];
    let lastSubmit = 0;
    const waiting = new Map<number, { resolve(v: Submitted): void; reject(e: Error): void; frame: Connected }>();

    // The frame that signs is the one that owns the page the host found to
    // have asked (`request.channel`): never another frame, though it may
    // have a page of the same app. If that frame is gone, nobody signs.
    const submit = (request: SubmitRequest) =>
        new Promise<Submitted>((resolve, reject) => {
            let found: { frame: Connected; ch: string } | undefined;
            for (const frame of frames)
                for (const [ch, channel] of frame.channels) if (channel === request.channel) found = { frame, ch };
            if (!found) return reject(new Error(failure("host", `the page of ${request.origin} that asked for this is gone`)));
            const n = ++lastSubmit;
            waiting.set(n, { resolve, reject, frame: found.frame });
            const { channel: _page, ...rest } = request;
            void _page;
            found.frame.port.post({ t: "submit", n, ch: found.ch, request: rest });
        });

    // The frame that makes an outside request is the one that owns the page
    // that asked, as for `submit`: its policy is the one that allows it.
    const waitingOutside = new Map<number, { resolve(v: OutsideResponse): void; reject(e: Error): void; frame: Connected }>();
    const outside = (request: OutsideRequest, page: Channel, via: string) =>
        new Promise<OutsideResponse>((resolve, reject) => {
            let found: { frame: Connected; ch: string } | undefined;
            for (const frame of frames) for (const [ch, channel] of frame.channels) if (channel === page) found = { frame, ch };
            if (!found) return reject(new Error(failure("host", "the page that asked for this is gone")));
            const n = ++lastSubmit;
            waitingOutside.set(n, { resolve, reject, frame: found.frame });
            found.frame.port.post({ t: "outside", n, ch: found.ch, via, request });
        });

    // Any frame of the user can ask its vault's frame: all are this origin's, for the same user. A frame that goes
    // before it answered is an answer too ("could not be asked"): the plugin asks again.
    const waitingKeys = new Map<number, { resolve(v: AppKeySaid): void; frame: Connected }>();
    // WITH A PAGE NAMED (the check of a publication, host.ts `stores`): the frame that has that page, as for `submit`,
    // and no other; if it is gone the answer is "could not be asked", and so is the page's transaction.
    const appKeys = (request: AppKeyRequest, page?: Channel) =>
        new Promise<AppKeySaid>((resolve) => {
            const frame = page ? [...frames].find((one) => [...one.channels.values()].includes(page)) : [...frames][0];
            if (!frame) return resolve({ ok: false, code: "unavailable" });
            const n = ++lastSubmit;
            waitingKeys.set(n, { resolve, frame });
            frame.port.post({ t: "app-keys", n, request });
        });

    // ROOM FOR A WASM MEMORY (./room.ts). EVERY frame on this host is asked: the memories in the way are those of
    // the page the host shares its tab with, and which frame that is the host cannot see (they are all this
    // origin's own code, and a making where there is room costs nothing). The start that asked waits for each of
    // them, as a signature waits for its frame: a frame that goes meanwhile has answered. No frame: nobody to ask.
    const waitingRoom = new Map<number, { left: Set<Connected>; resolve(): void }>();
    const makeRoom = () =>
        new Promise<void>((resolve) => {
            if (frames.size === 0) return resolve();
            const n = ++lastSubmit;
            waitingRoom.set(n, { left: new Set(frames), resolve });
            for (const frame of frames) frame.port.post({ t: "make-room", n });
        });
    const roomMade = (n: number, frame: Connected) => {
        const asked = waitingRoom.get(n);
        if (!asked || !asked.left.delete(frame) || asked.left.size > 0) return;
        waitingRoom.delete(n);
        asked.resolve();
    };

    const needToken = () => !!first && first.user !== "" && token === undefined;

    const tellSignedOut = (channel: Channel) =>
        channel.send({ kind: "state", state: { status: "stale", reason: SIGNED_OUT, user: "", service: channel.app, session: 0 } });

    /** The session is over: see above. */
    const signOut = () => {
        const ending = host;
        host = undefined;
        retired = token ?? retired;
        token = undefined;
        signedOut = true;
        endDoubt?.();
        const drop = held;
        held = [];
        const tell = () => {
            for (const frame of frames) frame.channels.forEach(tellSignedOut);
            drop.forEach((run) => run());
        };
        // What was open is answered as ended first, then every page is told who it is now: nobody.
        if (ending) void ending.then((h) => h.end()).then(tell, tell);
        else tell();
    };

    /**
     * Asks every frame for the token, and ends the session if none states one the node may take.
     *
     * THE ANSWER: whether the frames were asked NOW, WITH A WAIT OF THIS ASKING'S OWN. Who is answered true is owed
     * one of two things within `TOKEN_WAIT_MS`: another token (`stated`: the host is told `renewed`), or the
     * session's end. False: inside `ASK_AGAIN_MS` of the last asking nobody is asked; and while an earlier wait is
     * under way (it began with the token of then, and ends nothing for this one) nothing is owed. The host's event
     * socket, closed by the node for the token, rests on that: answered true it schedules nothing (events.ts).
     */
    const ask = (): boolean => {
        if (clock.now() - askedAt < ASK_AGAIN_MS) return false;
        askedAt = clock.now();
        for (const frame of frames) frame.port.post({ t: "renew" });
        return awaitToken();
    };
    /** Whether a wait began (false: one is under way). */
    const awaitToken = (): boolean => {
        if (waitingForToken) return false;
        waitingForToken = true;
        const before = token;
        const mine = life;
        clock.setTimeout(() => {
            // (Everything was forgotten meanwhile: this wait was for frames that are gone, and ends nobody's session.)
            if (life !== mine) return;
            waitingForToken = false;
            if (token === before && (needToken() || host)) signOut();
        }, TOKEN_WAIT_MS);
        return true;
    };

    /** A frame joined a host that holds a token already: the node is asked whether it still takes it (see the top). */
    const check = () => {
        const asked = token;
        if (!stillTaken || !first || first.user === "" || asked === undefined || doubt || clock.now() - checkedAt < CHECK_AGAIN_MS) return;
        checkedAt = clock.now();
        doubt = new Promise<void>((resolve) => {
            endDoubt = () => {
                doubt = undefined;
                endDoubt = undefined;
                resolve();
            };
        });
        const mine = endDoubt!;
        const settled = () => void (endDoubt === mine && mine());
        const began = life;
        stillTaken(first, asked).then(
            (taken) => {
                // (Forgotten meanwhile, `forget`: the doubt is over, and the node's word was of a token no longer held.)
                if (taken !== false || token !== asked || life !== began) return settled();
                // Given up: the frames are asked as after a refusal, with a wait of this check's own. What is
                // called meanwhile waits for a new token (`stated`) or, if none comes, the session's end.
                askedAt = clock.now();
                const again = () => {
                    if (token === asked && life === began) for (const frame of frames) frame.port.post({ t: "renew" });
                };
                again();
                // (Once more half-way: the switch that gave the old token up may be a moment from storing the new one.)
                clock.setTimeout(again, TOKEN_WAIT_MS / 2);
                clock.setTimeout(() => {
                    if (token === asked && life === began && (needToken() || host)) signOut();
                    settled();
                }, TOKEN_WAIT_MS);
            },
            () => settled(),
        );
    };

    /**
     * A page is attached AFTER THE SESSION ENDED HERE (the node refused the token and the key store had no other:
     * the account was switched away from, on a network that gates). The account may have been switched back to
     * since, by a frame that never left this host and so says no hello: the frames are asked for the token once
     * more (at most once in `CHECK_AGAIN_MS`), and what is attached or called meanwhile waits for the answer. A new
     * token starts a new host (`stated`); none, and the page is told the session is over, as before.
     */
    const revive = (): boolean => {
        if (!signedOut || !first || first.user === "") return false;
        if (doubt) return true;
        if (clock.now() - checkedAt < CHECK_AGAIN_MS) return false;
        checkedAt = clock.now();
        doubt = new Promise<void>((resolve) => {
            endDoubt = () => {
                doubt = undefined;
                endDoubt = undefined;
                resolve();
            };
        });
        const mine = endDoubt!;
        for (const frame of frames) frame.port.post({ t: "renew" });
        clock.setTimeout(() => void (endDoubt === mine && mine()), TOKEN_WAIT_MS);
        return true;
    };

    /** The pages the host of now has been given: each once. */
    let attached = new WeakSet<Channel>();
    /** The channels that show a stored action and were here when a host began to be made (`start`): given to no host. */
    const over = new WeakSet<Channel>();
    const attach = (h: ClientHost, channel: Channel) => {
        if (attached.has(channel) || over.has(channel)) return;
        attached.add(channel);
        h.attach(channel);
    };

    /** A host for what is known now, serving every page attached. */
    const start = () => {
        if (host || !first || needToken()) return;
        signedOut = false;
        attached = new WeakSet();
        // A CHANNEL THAT SHOWS A STORED ACTION AND IS HERE ALREADY IS NOT GIVEN TO THE HOST MADE NOW, nor to a later
        // one: its ticket was said on a host before this one, and each host numbers its tickets from 1. That is
        // held here by what the channel is, and does not rest on the two hosts' numbers being apart (host.ts
        // `attach`). It is told that its session ended. ITS FRAME POSTS THAT TO ITS WINDOW ONCE, and after it nothing
        // but the answer to an ask (frame.ts `showDoor`): this side keeps no list of whom it told, and what it sends
        // such a channel later (this again at the next host, `signed-out` when the session is over) is dropped there.
        // What the channel asks after that its frame answers itself, and no ask reaches this side; one that was on
        // its way is refused by the host made now, which never attached the channel (host.ts `call`, `live`,
        // `networkName`). WHERE THAT HOST CANNOT BE MADE such an ask is answered as any ask is then: by this side
        // while the making that failed is still the host it has, and once that is cleared it is held, until the
        // next host is made (which refuses it) or the session is over (this side answers it).
        for (const frame of frames)
            frame.channels.forEach((c) => {
                if (c.ticket === undefined) return;
                over.add(c);
                tellSessionEnded(c);
            });
        // (Told its floor before anybody is given the host: its first read is already held to it.)
        const made = make(first, { token: () => token, submit, refused: ask, outside, appKeys, makeRoom }).then((h) => {
            if (floor) h.notBelow(floor);
            return h;
        });
        host = made;
        // A host that could not be made is made again at the next hello.
        made.catch(() => {
            if (host === made) host = undefined;
        });
        void made.then((h) => {
            if (host !== made) return;
            for (const frame of frames) frame.channels.forEach((c) => attach(h, c));
            const run = held;
            held = [];
            run.forEach((r) => r());
        }, () => undefined);
    };

    /** A token a frame states: taken if it is new and not the one the node refused. */
    const stated = (value: string | undefined) => {
        if (!value || value === retired || value === token) return;
        token = value;
        endDoubt?.();
        if (host) void host.then((h) => h.renewed());
        else start();
    };

    /**
     * NO FRAME IS ON THIS HOST ANY MORE (the account in front changed in the last frame that was on it, or that frame
     * is gone): the host ENDS, with every plugin instance it started. Not while a frame has connected and not yet
     * said who it is. What the plugins saved is in their store; a frame that enters this account again starts them
     * anew.
     *
     * WHAT IS KNOWN OF THE USER IS FORGOTTEN THEN (`forget`), as if this were a new runner of the host: the next
     * frame that says who it is is asked for the token and gets a new host.
     *
     * `whenEmpty` IS TOLD (a worker closes itself: worker.ts) ONLY IF EVERY FRAME LEFT BY ITS OWN WORD (`bye`), and
     * when the last word comes if it comes after its frame's lock (the two come by different ways, in no order).
     * NEVER WHILE A FRAME VANISHED FROM IT (its lock was freed and it said no `bye`: its document was kept by the
     * browser, or unloaded, or it crashed): such a document may still hold this runner under its name, and a runner
     * that ended itself is then handed, ended, to the next frame that asks for the name (see the top). A runner
     * nobody holds is ended by the browser.
     *
     * NOT IN THE MIDDLE OF A CALL: a call a plugin was given before its page went is not stopped by the page going
     * (host.ts `underWay`), and what it has left to do by itself (keeping what the node answered in its tables,
     * `table_apply`; a read it makes after its write) is done first: the host ends when the last such call is
     * answered and the last such write is kept (`settled`), AND NO LATER THAN `LAST_CALLS_MS` AFTER THE LAST FRAME
     * WENT. AT THE BOUND it ends as it is: a call still under way is given up where it stands, as every call was
     * before there was this wait (its page is gone; nobody was to be answered). Until it has ended it is the host:
     * A FRAME THAT COMES MEANWHILE IS SERVED BY IT, and it does not end.
     * (What needs the page cannot be finished here whatever is waited: a transaction is signed and sent by the frame
     * of the page that asked, `submit`; with the frame gone it is refused, "the page … that asked for this is gone".)
     */
    let emptying: object | undefined;
    /**
     * Everything this host's runner knew of its user, forgotten: who it is for (`first`), the token, the token the
     * node refused, that the session ended, the doubt that was open, what was asked before there was a host; and
     * every wait for a token that was begun is void (`life`). Only the floor stays: it is a block number of the chain
     * and only rises. Called with no frame on the host and the host ended (`lastGone`).
     */
    const forget = () => {
        life++;
        first = undefined;
        token = undefined;
        retired = undefined;
        signedOut = false;
        endDoubt?.();
        held = [];
        waitingForToken = false;
        askedAt = -Infinity;
        checkedAt = -Infinity;
    };
    const lastGone = () => {
        if (frames.size > 0 || arriving > 0 || emptying) return;
        const ending = host;
        const mine = (emptying = {});
        const end = () => {
            if (emptying !== mine) return;
            emptying = undefined;
            // (A frame has connected meanwhile and not yet said who it is: kept. One that has said so made this
            // wait void already, at its hello. When it goes, this is asked anew.)
            if (arriving > 0) return;
            if (host === ending) {
                host = undefined;
                if (ending) void ending.then((h) => h.end(), () => undefined);
            }
            forget();
            if (vanished.size === 0) whenEmpty?.();
        };
        if (!ending) return end();
        // (A host that could not be made has nothing under way.)
        void ending.then((h) => h.settled()).then(end, end);
        clock.setTimeout(end, LAST_CALLS_MS);
    };

    /** `byItsWord`: the frame said `bye`; false: its lock was freed. */
    const gone = (frame: Connected, byItsWord: boolean) => {
        if (!frames.delete(frame)) {
            // (Its word, after its lock: it did not vanish, it left. If it was the last such, the runner may end.)
            if (byItsWord && vanished.delete(frame)) lastGone();
            return;
        }
        if (!byItsWord) vanished.add(frame);
        // ITS PAGES ARE FORGOTTEN HERE, not only detached from the host of now: what one of them asked and is still
        // waiting (for a host, for the node's word of the token) is asked by nobody, and is never run on a host that
        // starts later for another frame.
        const pages = [...frame.channels.values()];
        frame.channels.clear();
        void host?.then((h) => pages.forEach((c) => h.detach(c)));
        lastGone();
        for (const [n, w] of waiting)
            if (w.frame === frame) {
                waiting.delete(n);
                // The frame that was signing is gone: nothing is known of it.
                w.reject(new Error(failure("unknown-outcome", "the page that was signing this closed")));
            }
        for (const [n, w] of waitingOutside)
            if (w.frame === frame) {
                waitingOutside.delete(n);
                w.reject(new Error(failure("host", "the page that asked for this is gone")));
            }
        for (const [n, w] of waitingKeys)
            if (w.frame === frame) {
                waitingKeys.delete(n);
                w.resolve({ ok: false, code: "unavailable" });
            }
        for (const n of [...waitingRoom.keys()]) roomMade(n, frame);
    };

    return (port: Port<ToHost, FromHost>) => {
        const frame: Connected = { port, channels: new Map() };
        let greeted = false;
        let arrived = false;
        arriving++;
        port.onMessage((message) => {
            if (message.t === "hello") {
                if (!arrived) {
                    arrived = true;
                    arriving--;
                }
                if (first && (message.user !== first.user || message.chain !== first.chain))
                    return port.post({ t: "refused", reason: "this host is another account's" });
                first ??= message;
                greeted = true;
                frames.add(frame);
                vanished.delete(frame);
                // (A host that was about to end for want of a frame has one: when this one goes, it is asked anew.)
                emptying = undefined;
                whenGone(message.lock, () => gone(frame, false));
                // Only a block number is taken, and only upwards (a frame that joins a live host too).
                const says = statedBlock(message.floor);
                if (says > floor) {
                    floor = says;
                    void host?.then(
                        (h) => h.notBelow(says),
                        () => undefined,
                    );
                }
                const had = token !== undefined;
                stated(message.token);
                // (A token this hello itself brought is the frame's own word of now: nothing to doubt.)
                if (had && message.token === undefined) check();
                port.post({ t: "welcome", needToken: needToken() });
                if (needToken()) awaitToken();
                start();
                return;
            }
            if (!greeted) return;
            if (message.t === "bye") return gone(frame, true);
            // A FRAME THIS HOST HAS FORGOTTEN (it left, or its lock was freed) says nothing more to it: a kept document
            // that is shown again still has its port, and what it posts then (a token of before, a call) is nobody's.
            if (!frames.has(frame)) return;
            if (message.t === "token") return stated(message.token);
            if (message.t === "submitted") {
                const asked = waiting.get(message.n);
                if (!asked || asked.frame !== frame) return;
                waiting.delete(message.n);
                if (message.ok) asked.resolve({ id: message.id, block: message.block, floor: message.floor, answers: message.answers });
                else {
                    // (The failure's marks, as they came over the port: its text says neither. A mark that is not one is none.)
                    const failed = message.sent === true ? markSent(new Error(message.error)) : new Error(message.error);
                    const key = asKeyNeeded(message.keyNeeded);
                    // (Made again only in the form of one: two account names and one of the three words. Anything else is no mark.)
                    const notEntered = asNotEntered(message.notEntered);
                    if (notEntered) markNotEntered(failed, notEntered);
                    asked.reject(key ? markKeyNeeded(failed, key.why, key.enter) : failed);
                }
                return;
            }
            if (message.t === "outside-answer") {
                const asked = waitingOutside.get(message.n);
                if (!asked || asked.frame !== frame) return;
                waitingOutside.delete(message.n);
                if (message.ok) asked.resolve(message.answer);
                else asked.reject(new Error(message.error));
                return;
            }
            if (message.t === "room-made") return roomMade(message.n, frame);
            if (message.t === "app-keys-answer") {
                const asked = waitingKeys.get(message.n);
                if (!asked || asked.frame !== frame) return;
                waitingKeys.delete(message.n);
                // (Only the members a vault's answer has: the rest of the message is not carried on.)
                const { ok, value, code, detail } = (message.said ?? {}) as AppKeySaid;
                return asked.resolve({ ok: ok === true, value, code, ...(detail && typeof detail === "object" ? { detail } : {}) });
            }
            if (message.t === "attach") {
                if (frame.channels.has(message.ch)) return;
                // ONLY THE DOCK'S MARK IS TAKEN, AND NO CHANNEL IS MARKED A TERMINAL'S (./shell.ts): an `attach` that
                // says another mark, or says `terminal` (whatever it says), makes NO CHANNEL. It is not made without
                // the mark either: that would be a page's own channel of the app the frame named.
                if ((message.shell !== undefined && !isShell(message.shell)) || "terminal" in message) return;
                // THE CHANNEL'S APP WITH ITS NUMBER, made HERE, where the worker reads the frame's word for it
                // (./origin.ts `appOf`). A text that is no account's name has no number: no channel is made for it.
                const app = appOf(message.app);
                if (!app) return;
                // A CHANNEL THAT SHOWS A STORED ACTION is the dock's to name, by a ticket's number, and is no page: an
                // `attach` that says a ticket without the dock's mark, one that is no ticket's number, or a ticket
                // beside a page's mark, makes NO CHANNEL (not one that shows, and not a page's either).
                const ticket = message.shell !== undefined ? ticketOf(message.ticket) : undefined;
                if (message.ticket !== undefined && (ticket === undefined || message.page === true)) return;
                // (And it says THE HOST ITS TICKET WAS SAID ON, by that host's number: with none, NO CHANNEL either.)
                const session = ticket !== undefined ? hostNumberOf(message.session) : undefined;
                if (ticket !== undefined && session === undefined) return;
                const ch = message.ch;
                const channel: Channel = {
                    app: app.name,
                    number: app.number,
                    ...(message.shell !== undefined ? { shell: message.shell } : {}),
                    ...(message.page === true ? { page: true } : {}),
                    ...(ticket !== undefined ? { ticket, session } : {}),
                    send: (payload) => port.post({ t: "payload", ch, payload }),
                };
                frame.channels.set(ch, channel);
                if (signedOut) {
                    if (!revive()) return tellSignedOut(channel);
                    // (A host started meanwhile has the page already: `start` attaches every page there is.)
                    return void doubt?.then(() => signedOut && frame.channels.get(ch) === channel && tellSignedOut(channel));
                }
                // (A frame that never left this host, the dock's in a tab that stayed, says no hello when its
                // account is switched back to: its pages are attached anew, and the token is checked for that.)
                check();
                // With no host yet it is attached when there is one (`start`).
                const now = host;
                void now?.then(
                    (h) => host === now && frames.has(frame) && frame.channels.get(ch) === channel && attach(h, channel),
                    () => undefined,
                );
            } else if (message.t === "detach") {
                const channel = frame.channels.get(message.ch);
                frame.channels.delete(message.ch);
                if (channel) void host?.then((h) => h.detach(channel));
            } else if (message.t === "call") {
                const channel = frame.channels.get(message.ch);
                if (!channel) return;
                const fail = (text: string) =>
                    channel.send({ kind: "reply", id: message.id, ok: false, source: "host", code: "unavailable" as HostErrorCode, message: text });
                const run = () => {
                    if (signedOut || !host) return fail(signedOut ? SIGNED_OUT : "the host could not start");
                    host.then(
                        (h) => frame.channels.get(message.ch) === channel && h.call(channel, message.id, message.method, message.args, message.beside, message.reads === true ? true : undefined),
                        (e) => fail(`the host could not start: ${(e as Error)?.message ?? e}`),
                    );
                };
                // Before the token is known the call waits for the host, or for the session's end; and while the
                // token is in doubt, for the node's word of it.
                const go = () => (!host && !signedOut ? void held.push(run) : run());
                if (doubt) void doubt.then(go);
                else go();
            } else if (message.t === "live" || message.t === "live-stop") {
                const channel = frame.channels.get(message.ch);
                if (!channel || typeof message.id !== "number") return;
                const m = message;
                const fail = (text: string) => void (m.t === "live" && channel.send({ kind: "live-end", id: m.id, message: text }));
                const run = () => {
                    if (signedOut || !host) return fail(signedOut ? SIGNED_OUT : "the host could not start");
                    host.then(
                        (h) => frame.channels.get(m.ch) === channel && (m.t === "live" ? h.live(channel, m.id, m.query, m.reads === true ? true : undefined) : h.liveStop(channel, m.id)),
                        (e) => fail(`the host could not start: ${(e as Error)?.message ?? e}`),
                    );
                };
                // (As a call: it waits for the host, or for the session's end; a stop waits its turn behind the query it stops.)
                const go = () => (!host && !signedOut ? void held.push(run) : run());
                if (doubt) void doubt.then(go);
                else go();
            } else if (message.t === "saw") {
                const channel = frame.channels.get(message.ch);
                // Only a block number is taken, for a page of this frame, and it only raises that page's floor.
                const block = statedBlock(message.block);
                if (channel && block) void host?.then((h) => h.pageSaw(channel, block), () => undefined);
            } else if (message.t === "front") {
                const channel = frame.channels.get(message.ch);
                if (channel) void host?.then((h) => h.pageFront(channel), () => undefined);
            } else if (message.t === "proceed") {
                const channel = frame.channels.get(message.ch);
                if (channel && typeof message.hop === "string") void host?.then((h) => h.proceed(channel, message.hop), () => undefined);
            } else if (message.t === "undecided") {
                const channel = frame.channels.get(message.ch);
                if (channel && typeof message.app === "string" && typeof message.request === "string")
                    void host?.then((h) => h.undecided(channel, message.app, message.request), () => undefined);
            } else if (message.t === "background-answer") {
                const channel = frame.channels.get(message.ch);
                const answer = message.answer;
                if (channel && typeof message.ask === "number" && (answer === "allow" || answer === "not-now" || answer === "undecided"))
                    void host?.then((h) => h.backgroundAnswered(channel, message.ask, answer), () => undefined);
            } else if (message.t === "network-name") {
                const channel = frame.channels.get(message.ch);
                if (!channel) return;
                const fail = (text: string) => channel.send({ kind: "network-name", id: message.id, ok: false, message: text });
                const run = () => {
                    if (signedOut || !host) return fail(signedOut ? SIGNED_OUT : "the host could not start");
                    host.then(
                        (h) => frame.channels.get(message.ch) === channel && h.networkName(channel, message.id),
                        (e) => fail(`the host could not start: ${(e as Error)?.message ?? e}`),
                    );
                };
                if (!host && !signedOut) held.push(run);
                else run();
            }
        });
    };
};

/**
 * How long a host no frame is on is given to finish the calls under way (remote.ts `lastGone`). A call that needs
 * nothing but the node answers in a second or two; ten covers a slow node, and is short enough that an account left
 * (a role switched away from) does not keep its plugins for long.
 */
export const LAST_CALLS_MS = 10_000;

/** Two ends in one context: what one posts the other receives, a turn later, in order. */
export const memoryPorts = (): { host: Port<ToHost, FromHost>; frame: Port<FromHost, ToHost> } => {
    let toHost: ((m: ToHost) => void) | undefined;
    let toFrame: ((m: FromHost) => void) | undefined;
    return {
        host: { post: (m) => void Promise.resolve().then(() => toFrame?.(m)), onMessage: (h) => (toHost = h) },
        frame: { post: (m) => void Promise.resolve().then(() => toHost?.(m)), onMessage: (h) => (toFrame = h) },
    };
};

// ----------------------------------------------------------- a frame's end

/** What a frame uses of a host, wherever the host is. */
export type HostLike = Pick<ClientHost, "attach" | "detach" | "call" | "live" | "liveStop" | "networkName" | "pageSaw" | "pageFront" | "undecided" | "proceed" | "backgroundAnswered" | "end">;

/** The host behind `port`, for this frame. `sign` has a transaction signed here. */
export const remoteHost = (
    port: Port<FromHost, ToHost>,
    hello: Extract<ToHost, { t: "hello" }>,
    /** Has a transaction signed here, for `channel`: a page of this frame. */
    sign: (request: SubmitRequest) => Promise<Submitted>,
    /** The user's token, read again from the key store. */
    renew: () => Promise<string | undefined>,
    refused: (reason: string) => void,
    /** Has a request to an outside host made, for a page of this frame (outside-client.ts). None: this frame makes none. */
    outside: OutsideDoor = () => Promise.reject(new Error(failure("host", "this client makes no outside requests"))),
    /** Has the vault's frame beside this one use the user's key in an app (app-keys.ts). None: this frame has no vault to ask. */
    appKeys: AppKeyDoor = () => Promise.resolve({ ok: false, code: "unavailable" }),
    /** Makes room for a Wasm memory in this frame's own context, when the host asks (./room.ts). */
    room: () => void = makeOneMemory,
): HostLike => {
    const channels = new Map<string, Channel>();
    const names = new Map<Channel, string>();
    let last = 0;
    port.onMessage((message) => {
        if (message.t === "payload") channels.get(message.ch)?.send(message.payload);
        else if (message.t === "refused") refused(message.reason);
        else if (message.t === "renew" || (message.t === "welcome" && message.needToken))
            renew().then(
                (token) => port.post({ t: "token", token }),
                () => port.post({ t: "token", token: undefined }),
            );
        else if (message.t === "make-room") {
            room();
            port.post({ t: "room-made", n: message.n });
        } else if (message.t === "app-keys")
            // For THIS frame's user: the account is not the host's to say.
            appKeys(hello.user, message.request).then(
                (said) => port.post({ t: "app-keys-answer", n: message.n, said }),
                () => port.post({ t: "app-keys-answer", n: message.n, said: { ok: false, code: "unavailable" } }),
            );
        else if (message.t === "outside") {
            // Made only for a page this frame still has; its app is the frame's own knowledge of the channel.
            const page = channels.get(message.ch);
            (page ? outside(message.request, { chain: hello.chain, user: hello.user, app: page.app, via: message.via }) : Promise.reject(new Error(failure("host", "the page that asked for this is gone")))).then(
                (answer) => port.post({ t: "outside-answer", n: message.n, ok: true, answer }),
                (e) => port.post({ t: "outside-answer", n: message.n, ok: false, error: String((e as Error)?.message ?? e) }),
            );
        } else if (message.t === "submit") {
            const answer = (work: Promise<Submitted>) =>
                work.then(
                    ({ id, block, floor, answers }) => port.post({ t: "submitted", n: message.n, ok: true, id, block, floor, answers }),
                    (e) => {
                        const key = keyNeededOf(e);
                        // (The check's mark, where the failure carries one in form: its text is posted as it always was.)
                        const notEntered = notEnteredOf(e);
                        port.post({
                            t: "submitted",
                            n: message.n,
                            ok: false,
                            error: String((e as Error)?.message ?? e),
                            ...(wasSent(e) ? { sent: true as const } : {}),
                            ...(key ? { keyNeeded: key } : {}),
                            ...(notEntered ? { notEntered } : {}),
                        });
                    },
                );
            // Signed only for a page this frame still has.
            const channel = channels.get(message.ch);
            answer(
                channel
                    ? sign({ ...message.request, channel })
                    : Promise.reject(new Error(failure("host", "the page that asked for this is gone"))),
            );
        }
    });
    port.post(hello);
    return {
        attach(channel) {
            const ch = `${++last}`;
            channels.set(ch, channel);
            names.set(channel, ch);
            port.post({
                t: "attach",
                ch,
                app: channel.app,
                ...(channel.shell ? { shell: channel.shell } : {}),
                ...(channel.page ? { page: true } : {}),
                ...(channel.ticket !== undefined ? { ticket: channel.ticket.toString(), session: channel.session } : {}),
            });
        },
        detach(channel) {
            const ch = names.get(channel);
            if (ch === undefined) return;
            channels.delete(ch);
            names.delete(channel);
            port.post({ t: "detach", ch });
        },
        call(channel, id, method, args, beside, reads) {
            const ch = names.get(channel);
            if (ch === undefined) return;
            port.post({ t: "call", ch, id, method, args, ...(beside ? { beside } : {}), ...(reads === true ? { reads } : {}) });
        },
        live(channel, id, query, reads) {
            const ch = names.get(channel);
            if (ch === undefined) return;
            port.post({ t: "live", ch, id, query, ...(reads === true ? { reads } : {}) });
        },
        liveStop(channel, id) {
            const ch = names.get(channel);
            if (ch !== undefined) port.post({ t: "live-stop", ch, id });
        },
        networkName(channel, id) {
            const ch = names.get(channel);
            if (ch === undefined) return;
            port.post({ t: "network-name", ch, id });
        },
        pageSaw(channel, block) {
            const ch = names.get(channel);
            if (ch === undefined) return;
            port.post({ t: "saw", ch, block });
        },
        pageFront(channel) {
            const ch = names.get(channel);
            if (ch !== undefined) port.post({ t: "front", ch });
        },
        proceed(channel, hop) {
            const ch = names.get(channel);
            if (ch !== undefined) port.post({ t: "proceed", ch, hop });
        },
        undecided(channel, app, request) {
            const ch = names.get(channel);
            if (ch !== undefined) port.post({ t: "undecided", ch, app, request });
        },
        backgroundAnswered(channel, ask, answer) {
            const ch = names.get(channel);
            if (ch !== undefined) port.post({ t: "background-answer", ch, ask, answer });
        },
        end() {
            for (const ch of channels.keys()) port.post({ t: "detach", ch });
            channels.clear();
            names.clear();
        },
    };
};
