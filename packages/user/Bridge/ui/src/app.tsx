// The bridge's page: one screen, the sections of ../MOCK.md in the order a
// person needs them. It has NO LOGIC OF ITS OWN: every button is one
// method of the client plugin, every refusal is shown in the plugin's (or
// the service's) own words, and everything listed is read again when the
// plugin says something changed.
import { type FormEvent, type ReactNode, useCallback, useEffect, useRef, useState } from "react";

import { ChainName } from "@/components/chain-name";

import { type Bridge, type Pressed, useBridge } from "@/hooks/use-bridge";
import { type NeedsUser, dock, needsUser } from "@psibase/common-lib";

import { backToSend, backToTake, handedOver as handedOverForm, keepDraft, keepTake, linkDoes, takeDraft, takeKeptTake } from "@/lib/ask";
import * as P from "@/lib/portal-words";
import { TO_WORDS, leaveField, quietProps } from "@/lib/quiet";
import { HISTORY as HISTORY_PATH, SEND as SEND_PATH, leaving, leftFor } from "@/lib/routes";
import { type Other, type Windows, browserWindows, dockWindows, otherWindow } from "@/lib/other";
import { type BridgePlugin, type Network, OWN_BALANCE, fromPlugin, type PaidFrom, type Progress, STATE, type UsedProvider, type Waiting, sameTag } from "@/lib/plugin";
import { type Ask, type Post, type Posted, newId, readMessage, receiverAt } from "@/lib/talk";
import {
    CANNOT_ASK_YET,
    APPROVED_NOT_SIGNED,
    DECIDE_IN_WALLET,
    DEFAULT_DAYS,
    CANCEL_TRANSFER,
    DETAILS,
    FORGOTTEN,
    FROM,
    HOW_IT_COMES_BACK,
    HOW_IT_GOES,
    KEEP_THE_LINK,
    LET_IT_SEE,
    type LinkParts,
    NOTHING_LOCKED,
    NOTHING_SENT,
    NOTHING_TO_SEND,
    NOTHING_WAITING,
    NOT_A_LINK,
    NAME_PROVEN,
    NOT_LET,
    ASK_AGAIN,
    OPEN_WALLET_SETTINGS,
    SAID_NO,
    WALLET_SETTINGS_PATH,
    NOT_SIGNED,
    NO_OTHER_CHAINS,
    NO_WRAPPED,
    OPEN_IT_THERE,
    PROVE_ITS_NAME,
    FILLED_BY_LINK,
    KEEP_TRANSFER,
    LINK_BROUGHT,
    PRESS_SEND_AGAIN,
    SEND_KEPT_TOO_LONG,
    PROVIDER_WHY,
    SEND_HINTS,
    SHOWN_NOT_KEPT,
    SHOW_MORE,
    LOADING_MORE,
    NONE_SO_FAR_FIRST,
    couldNotLoadMore,
    noRowCame,
    SIGN_IN,
    TRYING_AGAIN,
    VOIDED,
    allowCommand,
    asReported,
    hostCannotConfirm,
    hostsToAllow,
    linkParts,
    notAllowed,
    openedBy,
    providerKept,
    sentState,
    steps,
    takeBackAfter,
    untilWhen,
    waitingAbout,
    waitingNote,
    waitingWhat,
    why,
    youHave,
    NO_PROVIDER_KEPT,
    SEND,
    NO_WINDOW,
    OTHER_NETWORK,
    NOT_READABLE,
    SEND_TO_IT,
    WINDOW_GONE_SECONDS,
    SHOWING,
    TITLES,
    TO_FORM,
    VALID_DAYS,
    VALIDATE,
    WHERE_TITLE,
    cannotShowYet,
    earlierWindow,
    finishOn,
    firstTime,
    handedOver,
    namedChain,
    needAccount,
    noAccount,
    notItsHome,
    otherChainNow,
    postedSaid,
    openInBar,
    windowGone,
    saysNo,
    sending,
    sentTo,
    sourceWords,
    waitingAnswer,
    whatOpens,
    windowClosed,
    youComeBack,
} from "@/lib/words";

import { AccountMenu } from "@shared/components/account-menu";
import { useConnectAccount } from "@shared/hooks/use-connect-account";
import { Button } from "@shared/shadcn/ui/button";
import { Input } from "@shared/shadcn/ui/input";
import { Label } from "@shared/shadcn/ui/label";

/** What is said under a row or a form after a press. */
type Said = {
    text: string;
    bad: boolean;
    /** The call failed because a host is not on the person's list: of this chain's provider. */
    allow?: string;
    /** The call ended because another app (the wallet) needs the person to decide: its request. */
    need?: NeedsUser;
};

const samePlace = (a: PaidFrom, b: PaidFrom) => a.trustee === b.trustee && a.kind === b.kind && sameTag(a.tag, b.tag);
/** A proof is asked for again this often, and for this long, while this chain cannot give it yet. */
const RETRY_SECONDS = 2;
const MAX_WAIT_SECONDS = 60;
const DAYS_REFUSED = "a transfer is given 1 to 22 days to be received";

/** A sentence after a press: green, or the refusal in red; and what to do where a host is not allowed. */
const Note = ({ said, provider, decide, typed = false }: { said?: Said; provider?: string; decide?: (need: NeedsUser) => void; /** The person typed what is asked about (a send's form). */ typed?: boolean }) => {
    if (!said || !said.text) return null;
    return (
        <div className="space-y-2 text-sm" data-testid="note" data-bad={said.bad ? "true" : "false"}>
            {/* (Another app's sentence may hold a word as long as a chain's id: it breaks where it must, never widening the page.) */}
            <p role={said.bad ? "alert" : "status"} className={`[overflow-wrap:anywhere] ${said.bad ? "text-destructive" : said.need ? "" : "text-emerald-700 dark:text-emerald-400"}`}>
                {said.text}
            </p>
            {/* ANOTHER APP NEEDS THE PERSON (lib/ask.ts): its own sentence above, and the one way there. */}
            {said.need && decide && (
                <div className="bg-muted/50 space-y-2 rounded-md border p-3" data-testid="needs-you" data-app={said.need.app}>
                    <p>{youComeBack(typed)}</p>
                    <Button type="button" size="sm" data-testid="decide-in-wallet" onClick={() => decide(said.need as NeedsUser)}>
                        {DECIDE_IN_WALLET}
                    </Button>
                </div>
            )}
            {said.allow !== undefined && (
                <div className="bg-muted/50 space-y-1 rounded-md border p-3" data-testid="allow-help">
                    <p>{CANNOT_ASK_YET}</p>
                    {hostsToAllow(provider ?? "").map((host) => (
                        <code key={host} className="block break-all font-mono text-xs" data-testid="allow-command">
                            {allowCommand(host)}
                        </code>
                    ))}
                </div>
            )}
        </div>
    );
};

/** A section: its title, and what takes explaining behind an (i) beside it (shown on a press, until pressed again). */
const Section = ({ id, title, help, children }: { id: string; title: string; help?: string; children: ReactNode }) => {
    const [open, setOpen] = useState(false);
    return (
        <section aria-labelledby={`${id}-title`} data-testid={id} className="bg-card space-y-3 rounded-xl border p-4 sm:p-5">
            <h2 id={`${id}-title`} className="flex flex-wrap items-center gap-2 text-base font-semibold">
                {title}
                {help && (
                    <button
                        type="button"
                        className="text-muted-foreground hover:text-foreground inline-flex size-5 items-center justify-center rounded-full border text-xs font-normal"
                        aria-label={`About: ${title}`}
                        aria-expanded={open}
                        data-testid="section-help"
                        onClick={() => setOpen((was) => !was)}
                    >
                        i
                    </button>
                )}
            </h2>
            {help && open && (
                <p className="text-muted-foreground text-sm" role="note" data-testid="section-help-text">
                    {help}
                </p>
            )}
            {children}
        </section>
    );
};

const Quiet = ({ children }: { children: ReactNode }) => <p className="text-muted-foreground text-sm">{children}</p>;

/**
 * UNDER A LIST THAT GOES ON: the button that brings its next part, and
 * what became of its last press. One press, one call; nothing is fetched
 * until it is pressed. While the call runs the button says so and cannot
 * be pressed. A press that failed says why beside the button (not in the
 * page's line of failure), until a press goes well. A press that brought
 * no row, where more may follow, says so under the list, by the rows
 * shown (`shown` of them). Where no row of the list is shown the button
 * does not stand alone: a sentence above it says that none came so far
 * and that there may be more (and, after a press that again brought
 * none, to press again). WHILE A PRESS IS OUT "Loading…" stands in the
 * place of either sentence: each tells the person to press the button,
 * which cannot be pressed then.
 */
const ShowMore = ({ id, shown, pressed, onMore }: { id: string; shown: number; pressed: Pressed; onMore: () => void }) => {
    const said = pressed.none ? noRowCame(shown) : shown === 0 ? NONE_SO_FAR_FIRST : null;
    const none = said !== null && pressed.loading ? LOADING_MORE : said;
    return (
        <div className="space-y-2">
            {none !== null && (
                <p className="text-muted-foreground text-sm" data-testid={`more-${id}-none`}>
                    {none}
                </p>
            )}
            <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
                <Button type="button" size="sm" variant="outline" disabled={pressed.loading} data-testid={`more-${id}`} onClick={onMore}>
                    {pressed.loading ? LOADING_MORE : SHOW_MORE}
                </Button>
                {pressed.failed !== null && (
                    <p role="alert" className="text-destructive text-sm [overflow-wrap:anywhere]" data-testid={`more-${id}-failed`}>
                        {couldNotLoadMore(pressed.failed)}
                    </p>
                )}
            </div>
        </div>
    );
};

/** A row: what it is on the left, its buttons on the right; on a narrow screen the buttons go below. */
const Row = ({ testid, data, children, buttons }: { testid: string; data?: Record<string, string>; children: ReactNode; buttons?: ReactNode }) => (
    <li className="space-y-2 border-t pt-3 first:border-t-0 first:pt-0" data-testid={testid} {...data}>
        <div className="flex flex-wrap items-start justify-between gap-x-4 gap-y-2">
            <div className="min-w-0 flex-1 basis-64 space-y-1 text-sm">{children}</div>
            {buttons && <div className="flex flex-wrap gap-2">{buttons}</div>}
        </div>
    </li>
);

/**
 * A link, whole, on as many lines as it needs: nothing of it is cut. It
 * is shown, and copied, AS THE PLUGIN GIVES IT: no host is put before it.
 */
const Link = ({ link, onCopy }: { link: string; onCopy: () => void }) => (
    <div className="space-y-1">
        <div className="flex flex-wrap items-start gap-2">
            <code className="bg-muted min-w-0 flex-1 basis-64 break-all rounded-md p-2 font-mono text-xs" data-testid="link">
                {link}
            </code>
            <Button size="sm" variant="outline" onClick={onCopy} data-testid="copy-link">
                Copy link
            </Button>
        </div>
        <p className="text-muted-foreground text-sm" data-testid="open-it-there">{OPEN_IT_THERE}</p>
    </div>
);

/** UNDER THE DOCK a frame opens no window: the dock asks the person, opens it, and passes the messages. (One for the page: not made anew on each drawing.) */
const underTheDock = dockWindows((address) => dock.window(address));

export const App = ({
    plugin,
    framed = window.top !== window,
    windows = framed ? underTheDock : browserWindows,
    view = "send",
    leave = (path: string) => void dock.go(path).catch(() => undefined),
    openApp = (app: string, path: string) => dock.open(app, path),
    pause = (ms: number) => new Promise<void>((done) => window.setTimeout(done, ms)),
}: {
    /** Waiting between two tries (a test does not wait). */
    pause?: (ms: number) => Promise<void>;
    /** How the other chain's window is opened and heard (`lib/other.ts`): the browser's, or a test's. */
    windows?: Windows;
    plugin: BridgePlugin;
    /** The page is not the top window: it runs as a frame of the home page (the dock). */
    framed?: boolean;
    /** Goes to another of the bridge's OWN pages (a path of this origin; under the dock the frame moves within its app). */
    leave?: (path: string) => void;
    /** WHICH PAGE: "send" (the form first, then everything of the person's transfers) or "history" (the transfers, without the form). */
    view?: "send" | "history";
    /** Framed: asks the dock to show another app at a path of its own (the library's `dock.open`). */
    openApp?: (app: string, path: string) => void;
}) => {
    const bridge: Bridge = useBridge(plugin);
    const { user, deposits, waiting, shown, sent, holdings, chains, providers, seen, tokens } = bridge;
    const { mutate: signIn } = useConnectAccount();

    const [said, setSaid] = useState<Record<string, Said>>({});
    const [busy, setBusy] = useState<Record<string, boolean>>({});
    const say = useCallback((key: string, note: Said | null) => {
        setSaid((was) => {
            const next = { ...was };
            if (note) next[key] = note;
            else delete next[key];
            return next;
        });
    }, []);

    /** The networks relay knows here, with the tokens that crossed: for the line "You can send to" and the tokens' tiles. */
    const [networks, setNetworks] = useState<Network[]>([]);
    const readNetworks = useCallback(() => {
        plugin.call("networks", {}).then(setNetworks, () => setNetworks([]));
    }, [plugin]);
    useEffect(() => {
        if (user !== undefined) readNetworks();
    }, [user, readNetworks]);
    useEffect(() => plugin.on("transfers_changed", readNetworks), [plugin, readNetworks]);
    /**
     * THE NETWORKS' PICTURES: each asked of the plugin once (the relay app's plugin reads it from this network's own
     * store where the profile is kept here, for anybody; else, for the person signed in only, it reaches the other
     * network through that person's allowed outside hosts). No bytes or a refusal: the neutral mark, without a word.
     */
    const [pictures, setPictures] = useState<Record<string, string>>({});
    const picturesAsked = useRef(new Set<string>());
    useEffect(() => {
        if (user === undefined) return;
        for (const network of networks) {
            // (Kept on this network, which its profile's name here says: read here, for anybody. Else only for the person signed in.)
            if (!network.logo || !P.canSend(network) || (!user && !network.display_name) || picturesAsked.current.has(`${user}/${network.chain}`)) continue;
            picturesAsked.current.add(`${user}/${network.chain}`);
            plugin
                .call("logo", { chain: network.chain })
                .then((logo) => {
                    const picture = P.pictureOf(logo);
                    if (picture) setPictures((was) => ({ ...was, [network.chain]: picture }));
                })
                .catch(() => undefined);
        }
    }, [plugin, user, networks]);
    const [copied, setCopied] = useState(false);
    const myAddress = user ? P.addressOf(user, window.location.host.split(".").slice(1).join(".")) : "";
    /** The relay app's page on this network (in the dock the dock shows it; on a host of its own, a link). */
    const relaySite = `${window.location.protocol}//relay.${window.location.host.split(".").slice(1).join(".")}`;
    const toRelay = (path: string) => (event: { preventDefault(): void }) => {
        if (!framed) return;
        event.preventDefault();
        openApp("relay", path);
    };
    /** The typed address is of a network relay does not know (or cannot use yet): asked whether to create the relay. */
    const [noRelay, setNoRelay] = useState<{ provider: string; ready: boolean; need?: NeedsUser } | null>(null);
    /** This page's own address, without what it was opened with (never the front page's: a reload stays here). */
    const home = view === "history" ? HISTORY_PATH : SEND_PATH;
    // (Arrived on one of the two pages: whatever was kept for a way back is spent.)
    useEffect(() => void leftFor(), []);
    /** The wallet answered no to the bridge reading the balances: it will not ask the person again by itself. */
    const [saidNo, setSaidNo] = useState(false);
    /** The wallet's own Settings, on its own host (in the dock the dock is asked instead). */
    const walletSettings = `${window.location.protocol}//tokens.${window.location.host.split(".").slice(1).join(".")}${WALLET_SETTINGS_PATH}`;
    /** The presses that ended with another app needing the person (read by who pressed, after the press). */
    const asked = useRef<Record<string, boolean>>({});

    /**
     * THE ONE WAY TO THE APP THAT NEEDS THE PERSON, on a page of its own
     * host: the library is handed the need and goes (it brings the person
     * back). In the dock no call ends this way: the dock shows that app's
     * page on top and the call waits.
     */
    const decide = useCallback(
        (need: NeedsUser) => {
            // (Kept for the way back: where the wallet has no path of its own to return to, it links the front page.)
            leaving(home);
            plugin.proceed(need);
        },
        [plugin, home],
    );

    /**
     * A press: one call of the plugin. What it answers is said in green
     * under what was pressed; a refusal in red, in its own words. Then
     * everything is read again.
     */
    const press = useCallback(
        async (key: string, chain: string | null, run: () => Promise<string>, doneAt: string = key) => {
            say(key, null);
            asked.current[key] = false;
            if (doneAt !== key) say(doneAt, null);
            setBusy((was) => ({ ...was, [key]: true }));
            let done = false;
            try {
                // (`doneAt`: where it is said that it was done, when what was pressed is gone by then.)
                say(doneAt, { text: await run(), bad: false });
                done = true;
            } catch (error) {
                const need = needsUser(error);
                // ANOTHER APP NEEDS THE PERSON: not a refusal. Its own sentence, and the button (`Note`).
                if (need) say(key, { text: need.sentence, bad: false, need });
                // THE BROWSER HOST cannot sign a transaction two apps add to yet: said plainly.
                else if (hostCannotConfirm(error)) say(key, { text: key === "send" ? APPROVED_NOT_SIGNED : NOT_SIGNED, bad: true });
                else say(key, { text: why(error), bad: true, allow: notAllowed(error) && chain !== null ? chain : undefined });
                if (need) asked.current[key] = true;
            } finally {
                setBusy((was) => ({ ...was, [key]: false }));
            }
            await bridge.read();
            return done;
        },
        [say, bridge],
    );

    // ---- a transfer opened by its link ----

    const [pasted, setPasted] = useState("");
    const [linkChain, setLinkChain] = useState("");
    /** The link of the transfer that is shown and not kept (it opened the page), for “Keep this transfer”. */
    const [brought, setBrought] = useState<LinkParts | null>(null);
    const open = useCallback(
        async (parts: LinkParts | null, by: "address" | "press") => {
            if (!parts) {
                say("link", { text: NOT_A_LINK, bad: true });
                return false;
            }
            const args = { from_chain: parts.from, seq: parts.seq, body: parts.body };
            const signedIn = !!plugin.state().user;
            setLinkChain(parts.from.toLowerCase());
            // KEPT ONLY ON A PRESS (the person pasted it and pressed Open, or presses “Keep this transfer”).
            if (linkDoes(signedIn, by) === "keep") {
                const kept = await press("link", parts.from, async () => ((await plugin.call("add_link", args)), ""));
                if (kept) {
                    bridge.setShown(null);
                    setBrought(null);
                }
                return kept;
            }
            // Shown to anybody. (Signed in: with the button that keeps it.)
            return press("link", parts.from, async () => {
                bridge.setShown(await plugin.call("transfer", args));
                setBrought(parts);
                return signedIn ? LINK_BROUGHT : SHOWN_NOT_KEPT;
            });
        },
        [plugin, press, say, bridge],
    );

    // THE PAGE IS ALSO OPENED BY A LINK: /receive?from=…&n=…  It is SHOWN; nothing is kept by an address.
    const opened = useRef(false);
    useEffect(() => {
        if (user === undefined || opened.current) return;
        opened.current = true;
        const parts = openedBy(window.location);
        if (parts) void open(parts, "address");
    }, [user, open]);
    /** “Keep this transfer”, pressed: kept, and the address is the page's own again (a reload does not show it twice). */
    const keepBrought = async () => {
        if (brought && (await open(brought, "press"))) window.history.replaceState(null, "", home);
    };

    // ---- the send form ----

    const [form, setForm] = useState({ token: "", amount: "", to: "", days: String(DEFAULT_DAYS), from: OWN_BALANCE });
    /** An address filled the form (another app's link): said over it until that send has gone. */
    const [filledByLink, setFilledByLink] = useState(false);
    const [receipt, setReceipt] = useState<{ link: string; chain: string; said: string } | null>(null);
    const amountField = useRef<HTMLInputElement>(null);
    // THE TOKEN IS A CHOICE where the plugin lists the person's tokens; a
    // wrapped one goes only home.
    // By its number, as a press on the list writes it. TEXT THAT IS NOT A NUMBER (another app's link names a token
    // by its name) IS READ BY THE PLUGIN, the one reader of a typed token here (`about`: one word is the bridge's
    // own token of that name first): the page compares no names itself.
    const typedToken = form.token.trim();
    const [readAs, setReadAs] = useState<{ text: string; token: number } | null>(null);
    const hasList = !!tokens && tokens.length > 0;
    useEffect(() => {
        if (!hasList || typedToken === "" || /^[1-9][0-9]{0,9}$/.test(typedToken)) return;
        let stale = false;
        plugin.call("about", { token: typedToken }).then(
            (about) => !stale && setReadAs({ text: typedToken, token: about.exists ? about.token : 0 }),
            () => undefined,
        );
        return () => {
            stale = true;
        };
    }, [plugin, hasList, typedToken]);
    const chosenNumber = /^[1-9][0-9]{0,9}$/.test(typedToken) ? Number(typedToken) : readAs?.text === typedToken ? readAs.token : 0;
    const chosen = tokens?.find((token) => token.token === chosenNumber && token.can_send);

    // ---- where it goes: the other chain's window ----

    /** The providers this device has sent to, each with its chain. */
    const [used, setUsed] = useState<UsedProvider[]>([]);
    const readUsed = useCallback(async () => {
        if (!user) return setUsed([]);
        try {
            setUsed(await plugin.call("used_providers", {}));
        } catch {
            setUsed([]);
        }
    }, [plugin, user]);
    useEffect(() => void readUsed(), [readUsed]);
    /** The provider this device reaches a chain through: one it sent to, or one entered under "Other chains". */
    const providerOfChain = (chain: string) => used.find((row) => row.chain === chain)?.provider ?? providers[chain] ?? "";

    const other = useRef<Other | null>(null);
    useEffect(() => {
        const made = otherWindow(windows);
        other.current = made;
        return () => made.stop();
    }, [windows]);

    /**
     * A SEND ON ITS WAY THROUGH THE STEPS: shown where it goes (`confirm`);
     * the other chain's window asked (`asking`); it said yes and named a
     * chain this device has not sent to before, which the person reads
     * (`named`).
     */
    type Going = { receiver: string; provider: string; /** As typed or chosen: what the form is filled with again. */ token: string; /** The token the plugin read it as (`Preview`): its number, which is what is sent, and its own label, which is what is shown. */ id: number; label: string; amount: string; days: string; from: PaidFrom; body: string; stage: "confirm" | "asking" | "named"; chain: string; home: string };
    const [going, setGoing] = useState<Going | null>(null);
    // "More" opens by itself when there is a transfer to open there (the page was opened by a transfer's link).
    const more = useRef<HTMLDetailsElement>(null);
    const toOpen = waiting.length + (shown ? 1 : 0);
    useEffect(() => {
        if (toOpen > 0 && more.current) more.current.open = true;
    }, [toOpen]);

    /** Hands a sent transfer to the other chain's window, which then offers "Post receipt?". */
    const handOver = async (key: string, provider: string, chain: string, link: string) => {
        const parts = linkParts(link);
        const window_ = other.current;
        if (!parts || !window_) return;
        if (!window_.isOpen(provider) && !window_.open(provider)) return say(key, { text: NO_WINDOW, bad: true });
        let here: string;
        try {
            here = await plugin.call("this_chain", {});
        } catch (error) {
            return say(key, { text: why(error), bad: true });
        }
        const handed: Post = { bridge: 1, type: "post", id: newId(), fromChain: here, seq: String(parts.seq), body: parts.body, proof: null };
        if (!readMessage(handed)) return say(key, { text: NOT_READABLE, bad: true });
        say(key, { text: SHOWING, bad: false });
        const posted = (answer: Posted) => {
            say(key, { text: postedSaid(answer.ok, provider, answer.by), bad: !answer.ok });
            // ITS WORD IS KEPT on this device: the transfer's row says "Arrived" from now on.
            const noted = answer.ok ? plugin.call("arrived", { to_chain: chain, seq: parts.seq, by: answer.by }).catch(() => null) : Promise.resolve(null);
            void noted.then(() => bridge.read());
        };
        let exporting = false;
        window_.post(handed, posted, async (want) => {
            // THE WINDOW SAYS WHERE ITS CHAIN IS: the proof is exported from there and handed over.
            if (exporting) return;
            exporting = true;
            for (let waited = 0; ; waited += RETRY_SECONDS) {
                try {
                    // (Bytes from here on: the proof crosses to the other network's window as it is.)
                    const proof = fromPlugin(await plugin.call("export", { to_chain: chain, seq: parts.seq, changes: want.changes }));
                    const withProof: Post = { ...handed, proof };
                    if (!readMessage(withProof)) return say(key, { text: NOT_READABLE, bad: true });
                    if (!window_.isOpen(provider)) return say(key, { text: NO_WINDOW, bad: true });
                    say(key, { text: handedOver(provider), bad: false });
                    return window_.post(withProof, posted);
                } catch (error) {
                    // (Not provable yet: a few seconds after the send.)
                    if (!String((error as Error)?.message ?? error).startsWith("not-ready:")) return say(key, { text: why(error), bad: true, allow: notAllowed(error) ? here : undefined });
                    if (waited >= MAX_WAIT_SECONDS) return say(key, { text: cannotShowYet(provider), bad: true });
                    await pause(RETRY_SECONDS * 1000);
                }
            }
        });
    };

    /** One send: the plugin's `send`, with what the form holds (or what was kept of it). */
    const sendNow = async (draft: { token: string; id: number; amount: string; chain: string; provider: string; receiver: string; days: string; from: PaidFrom; label: string }, again: boolean) => {
        let sentLink = "";
        const days = draft.days.trim() === "" ? String(DEFAULT_DAYS) : draft.days.trim();
        // (What is not a number is not sent as one: the plugin's own sentence for it.)
        if (!/^[0-9]{1,5}$/.test(days)) {
            say("send", { text: DAYS_REFUSED, bad: true });
            return;
        }
        await press("send", draft.chain, async () => {
            // THE TOKEN THE PERSON CONFIRMED, by its number: the typed text is not read a second time.
            const sentNow = await plugin.call("send", { token: String(draft.id), amount: draft.amount, to_chain: draft.chain, receiver: draft.receiver, days: Number(days), from: draft.from });
            if (sentNow.link) setReceipt({ link: sentNow.link, chain: draft.chain.toLowerCase(), said: sentNow.text });
            bridge.name(draft.chain.toLowerCase());
            sentLink = sentNow.link;
            // (The plugin's own account of it is under "Details".)
            // (The token by its own label, as the plugin says what it sent.)
            return sentTo(`${draft.amount} ${sentNow.token_name}`.trim(), draft.receiver, draft.provider);
        });
        // THE OTHER NETWORK'S WINDOW takes it from here: handed the transfer, it receives it there. Still open:
        // at once. This page came back from the wallet (a new document): the window is taken back when it
        // says "here", with no press; if it was closed, the transfer's row has the button.
        const provider = draft.provider;
        const chain = draft.chain.toLowerCase();
        if (sentLink && provider) {
            const link = sentLink;
            if (other.current?.isOpen(provider)) await handOver("send-post", provider, chain, link);
            else {
                let found = false;
                other.current?.expect(provider, () => {
                    found = true;
                    void handOver("send-post", provider, chain, link);
                });
                void pause(WINDOW_GONE_SECONDS * 1000).then(() => !found && say("send-post", { text: windowClosed(provider), bad: false }));
            }
        }
        // THE WALLET NEEDS THE PERSON: what was entered is kept for when they are back.
        if (asked.current.send && user) keepDraft(user, { ...draft, again });
    };

    /**
     * TAKE, pressed (or asked again once, back from the wallet's question about that press). Where the wallet has to
     * ask the person, WHICH take it was is kept for the return: the address they come back at names nothing.
     */
    const take = async (token: number) => {
        await press("received", null, async () => (await plugin.call("take", { token })).text);
        if (asked.current.received && user) keepTake(user, token);
    };

    // BACK FROM THE WALLET (`/?back=send`, the path the wallet has on
    // record): the form is as it was left, the address is the page's own
    // again, and the send is ASKED AGAIN, the same, ONCE by itself. What
    // the wallet's address says of the outcome is not read: the plugin's
    // answer is. A send that the wallet still asks about after that is the
    // person's to press.
    const cameBack = useRef(false);
    useEffect(() => {
        if (!user || cameBack.current) return;
        cameBack.current = true;
        // BACK FROM THE WALLET AFTER A TAKE'S QUESTION: the take is asked again, the same, once by itself.
        // (The wallet asks twice for a token not held yet: to hold it, then to bring it home.)
        // THE ADDRESS NAMES NOTHING: the take is the one the person pressed here, kept then (`keepTake`), read once
        // and not older than ten minutes. With nothing kept the address is only made the page's own.
        if (backToTake(window.location)) {
            window.history.replaceState(null, "", home);
            const taking = takeKeptTake(user);
            if (taking !== null) void take(taking);
            return;
        }
        // ANOTHER APP'S LINK (the wallet's "send it with the bridge"): the form is filled, and nothing more.
        const handed = handedOverForm(window.location);
        if (handed) {
            window.history.replaceState(null, "", home);
            setForm((was) => ({ ...was, to: handed.to || was.to, token: handed.token || was.token, amount: handed.amount || was.amount }));
            setFilledByLink(true);
            // (A network's card hands over "@<its address>": the cursor waits in front of it, for the account's name.)
            if (handed.to.startsWith("@")) {
                window.setTimeout(() => {
                    const to = document.querySelector<HTMLInputElement>('[data-testid="send-to"]');
                    to?.focus();
                    to?.setSelectionRange(0, 0);
                }, 0);
            }
            return;
        }
        if (!backToSend(window.location)) return;
        window.history.replaceState(null, "", home);
        const kept = takeDraft(user);
        if (!kept) return;
        const { draft, fresh } = kept;
        setForm({ token: draft.token, amount: draft.amount, to: `${draft.receiver}@${draft.provider}`, days: draft.days || String(DEFAULT_DAYS), from: draft.from });
        // KEPT TOO LONG AGO: the form is filled, and sending is the person's press.
        if (!fresh) {
            say("send", { text: SEND_KEPT_TOO_LONG, bad: false });
            return;
        }
        if (draft.again) {
            say("send", { text: PRESS_SEND_AGAIN, bad: false });
            return;
        }
        say("send", { text: TRYING_AGAIN, bad: false });
        void sendNow(draft, true);
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [user]);

    /** Send, pressed: nothing is sent yet. What would be sent is read, and where it goes is shown. */
    const send = async (event: FormEvent) => {
        event.preventDefault();
        // (What follows is drawn over the form: the field is left first, and a browser's own list goes with the focus.)
        leaveField();
        setNoRelay(null);
        setReceipt(null);
        setGoing(null);
        say("send-post", null);
        const to = receiverAt(form.to);
        if (!to) return say("send", { text: TO_FORM, bad: true });
        const days = form.days.trim() === "" ? String(DEFAULT_DAYS) : form.days.trim();
        if (!/^[0-9]{1,5}$/.test(days)) return say("send", { text: DAYS_REFUSED, bad: true });
        say("send", null);
        setBusy((was) => ({ ...was, send: true }));
        try {
            // WHICH TOKEN THE TYPED TEXT NAMES is the plugin's to say (`Preview`): its label is what is shown to
            // confirm, never the text typed, and its number is what is sent.
            const read = await plugin.call("preview", { token: form.token, amount: form.amount, receiver: to.receiver });
            const kept = used.find((row) => row.provider === to.provider)?.chain ?? "";
            if (kept) bridge.name(kept);
            const next: Going = { ...to, token: form.token, id: read.token, label: read.token_name, amount: form.amount, days, from: form.from, body: read.body, stage: "confirm", chain: kept, home: tokens?.find((token) => token.token === read.token)?.home_chain ?? "" };
            setGoing(next);
            // A NETWORK SENT TO BEFORE: its window is opened by this very press, and asked.
            if (kept) await check(next);
        } catch (error) {
            say("send", { text: why(error), bad: true });
        } finally {
            setBusy((was) => ({ ...was, send: false }));
        }
    };

    /** The other network's window opens (on a press: Send for a network sent to before, else Continue), and is asked. */
    const check = async (going: Going | null) => {
        const window_ = other.current;
        if (!going || !window_) return;
        // (A window of this network was opened from this tab before: if the browser now opens a new one
        // instead of bringing that one forward, the new one says so, and the person is told of the old.)
        const flag = `bridge:window:${going.provider}`;
        const before = window.sessionStorage.getItem(flag) !== null;
        const provider = going.provider;
        say("send-window", null);
        const gone = () => {
            // (Under the dock: the person said "Not now" in its bar, or the browser opened nothing.)
            setGoing(going);
            say("send", { text: windowGone(provider), bad: true });
        };
        if (!window_.open(provider, () => before && say("send-window", { text: earlierWindow(provider), bad: false }), gone)) return say("send", { text: NO_WINDOW, bad: true });
        window.sessionStorage.setItem(flag, "1");
        let here: string;
        try {
            here = await plugin.call("this_chain", {});
        } catch (error) {
            return say("send", { text: why(error), bad: true });
        }
        const asking = { ...going, stage: "asking" as const };
        const question: Ask = { bridge: 1, type: "ask", id: newId(), fromChain: here, body: going.body };
        // (What the window would not read is not sent: the person would wait for nothing.)
        if (!readMessage(question)) return say("send", { text: NOT_READABLE, bad: true });
        setGoing(asking);
        say("send", { text: framed ? `${openInBar(going.provider)} ${waitingAnswer(going.provider)}` : waitingAnswer(going.provider), bad: false });
        window_.ask(question, async (answer) => {
            // ADVICE, from the origin this page opened and no other.
            // A provider used before names the chain it was used for, or nothing is sent.
            if (asking.chain && asking.chain !== answer.chain) {
                setGoing(null);
                return say("send", { text: otherChainNow(asking.provider), bad: true });
            }
            // A token of another chain goes only home.
            if (asking.home && asking.home !== answer.chain) {
                setGoing(null);
                return say("send", { text: notItsHome(asking.provider), bad: true });
            }
            // IS THERE A RELAY TO THAT NETWORK? The relay app's to answer (its plugin's `need`, asked through the
            // bridge's plugin), now that the address's own window said which network it is: nothing on this network
            // binds an address to a network. Where there is none the relay app has written the request down and
            // its own page makes one: the person is asked whether to, and comes back to this form as it was typed.
            const none = (found: { ready: boolean; need?: NeedsUser }) => {
                setGoing(null);
                say("send", null);
                setNoRelay({ provider: asking.provider, ...found });
            };
            try {
                const back = `/?${new URLSearchParams({ to: `${asking.receiver}@${asking.provider}`, token: asking.token, amount: asking.amount })}`;
                const relay = await plugin.call("relay_to", { address: asking.provider, chain: answer.chain, back });
                if (!relay.usable) return none({ ready: false });
            } catch (error) {
                const need = needsUser(error);
                if (need) return none({ ready: true, need });
                // (The relay app could not say: its own list of networks is read instead, and Create is a link to its page.)
                const known = networks.find((network) => network.chain === answer.chain);
                if (!known || !P.canSend(known)) return none({ ready: !known });
            }
            if (!answer.ok) {
                setGoing(null);
                return say("send", { text: saysNo(asking.provider), bad: true });
            }
            if (asking.chain) return void goOn({ ...asking, chain: answer.chain });
            // NOT USED BEFORE: the chain it names is shown, and sending takes one more press.
            bridge.name(answer.chain);
            say("send", null);
            setGoing({ ...asking, stage: "named", chain: answer.chain });
        });
    };

    /** The send itself: the provider is kept for its chain, then the one transaction. */
    const goOn = async (ready: Going) => {
        setGoing(null);
        setFilledByLink(false);
        try {
            await plugin.call("use_provider", { provider: ready.provider, chain: ready.chain });
            await readUsed();
        } catch (error) {
            return say("send", { text: why(error), bad: true });
        }
        await sendNow({ token: ready.token, id: ready.id, amount: ready.amount, chain: ready.chain, provider: ready.provider, receiver: ready.receiver, days: ready.days, from: ready.from, label: ready.label }, false);
    };

    const copy = (key: string, link: string) => {
        void navigator.clipboard.writeText(link).then(
            () => say(key, { text: "Copied.", bad: false }),
            () => say(key, { text: "The link could not be copied: select it and copy it.", bad: true }),
        );
    };

    // ---- other chains ----

    const [roots, setRoots] = useState<Record<string, string>>({});
    const rootOf = (chain: string) => roots[chain] ?? providers[chain] ?? "";

    const chainName = (chain: string) => <ChainName chain={chain} seen={seen[chain]} />;
    // (One that is shown and is in the list already is the list's row.)
    const keyOf = (row: Waiting) => `waiting:${row.from_chain}:${row.seq}`;
    const waitingRows: Waiting[] = [...waiting, ...(shown && !waiting.some((row) => keyOf(row) === keyOf(shown)) ? [shown] : [])];
    const sentKey = (row: Progress) => `sent:${row.to_chain}:${row.seq}`;
    const canReceive = (row: Waiting) =>
        row.state === STATE.ready || row.state === STATE.notReceived || row.state === STATE.waiting || row.state === STATE.unknown;

    return (
        <div className="bg-background text-foreground min-h-dvh">
            <header className="flex h-14 shrink-0 items-center gap-3 border-b px-4">
                <h1 className="text-base font-semibold">
                    <a href="/" data-testid="to-front">
                        {P.TITLE}
                    </a>
                </h1>
                <nav className="flex gap-3 text-sm" aria-label={P.TITLE}>
                    <a href="/" aria-current={view === "send" ? "page" : undefined} className={view === "send" ? "font-semibold" : "text-muted-foreground"} data-testid="nav-send">
                        Send
                    </a>
                    <a href={HISTORY_PATH} aria-current={view === "history" ? "page" : undefined} className={view === "history" ? "font-semibold" : "text-muted-foreground"} data-testid="nav-history">
                        History
                    </a>
                </nav>
                <span className="ml-auto" />
                {/* (The dock draws the account itself: what is marked is hidden there, DOCK-APPS.md section 3.) */}
                {user ? (
                    <span className="flex items-center gap-3" data-dock-hide>
                        <span className="text-muted-foreground text-sm" data-testid="whoami">{user}</span>
                        {/* NOT MOUNTED IN THE DOCK, not merely hidden: the shared account menu watches whether this app's
                            own host agrees on who is signed in and, where it does not, SENDS THE PAGE to the network's
                            sign-in page by itself. A framed page never navigates itself: in the dock the account is the
                            dock's, and the dock asks ("Open Bridge as …"). */}
                        {!framed && <AccountMenu />}
                    </span>
                ) : user === "" ? (
                    <Button size="sm" variant="outline" onClick={() => signIn()} data-testid="header-sign-in" data-dock-hide>
                        Sign in
                    </Button>
                ) : null}
            </header>

            {/* EVERY SENTENCE BREAKS WHERE IT MUST: another app's words may hold a chain's 64 digits as one word, anywhere on the page. */}
            <main className="mx-auto w-full max-w-3xl space-y-4 p-3 [overflow-wrap:anywhere] sm:p-6" data-testid="bridge" data-loaded={bridge.loaded ? "true" : "false"}>
                {view === "send" && user && (
                    <div className="bg-card flex flex-wrap items-center gap-3 rounded-2xl border p-3 sm:px-5" data-testid="your-address">
                        <span className="text-muted-foreground text-sm">{P.YOUR_ADDRESS}</span>
                        <span className="bg-primary/10 text-primary rounded-full px-4 py-1.5 font-mono text-base font-semibold" data-testid="address">
                            {myAddress}
                        </span>
                        <Button
                            type="button"
                            size="sm"
                            variant="outline"
                            data-testid="copy-address"
                            onClick={() =>
                                void navigator.clipboard?.writeText(myAddress).then(() => {
                                    setCopied(true);
                                    window.setTimeout(() => setCopied(false), 2000);
                                })
                            }
                        >
                            {copied ? P.COPIED : P.COPY}
                        </Button>
                    </div>
                )}
                {view === "send" && (
                    <p className="flex flex-wrap items-center gap-x-2 gap-y-1 text-sm" data-testid="send-to-line">
                        {networks.filter(P.canSend).length > 0 ? (
                            <>
                                <span className="text-muted-foreground">{P.SEND_TO}</span>
                                {networks.filter(P.canSend).map((network) => (
                                    <span key={network.chain} className="inline-flex items-center gap-1.5 rounded-full border px-2 py-0.5" data-testid="send-to-network">
                                        {pictures[network.chain] ? (
                                            <img src={pictures[network.chain]} alt="" className="size-5 rounded-full object-cover" data-testid="send-to-picture" />
                                        ) : (
                                            <span className={`${P.hueOf(network.chain)} flex size-5 items-center justify-center rounded-full text-xs font-semibold text-white`} aria-hidden="true">
                                                {P.markOf(network)}
                                            </span>
                                        )}
                                        {P.cardName(network)}
                                    </span>
                                ))}
                            </>
                        ) : (
                            <span className="text-muted-foreground">{P.NO_NETWORKS_LINE}</span>
                        )}
                        <a href={`${relaySite}/`} onClick={toRelay("/")} className="underline underline-offset-2" data-testid="manage-networks">
                            {P.MANAGE} ›
                        </a>
                    </p>
                )}
                {user === "" && (
                    <p className="flex flex-wrap items-center gap-3 text-sm" data-testid="signed-out">
                        <Button onClick={() => signIn()} data-testid="sign-in">Sign in</Button>
                        {SIGN_IN}
                    </p>
                )}
                {bridge.failure && <p role="alert" className="text-destructive text-sm" data-testid="failure">{bridge.failure}</p>}

                {/* 3. Send. */}
                {user && view === "send" && (
                    <Section id="send" title={TITLES.send} help={SEND_HINTS.join(" ")}>
                        <form className="space-y-3" onSubmit={send}>
                            {filledByLink && <p role="status" className="bg-muted/50 rounded-md border p-3" data-testid="filled-by-link">{FILLED_BY_LINK}</p>}
                            <Note said={said.balances} decide={decide} />
                            {/* TO FIRST: who receives it, as name@network. */}
                                <div className="space-y-1">
                                    <Label htmlFor="send-to">To</Label>
                                    <Input data-testid="send-to" value={form.to} onChange={(event) => setForm({ ...form, to: event.target.value })} {...quietProps(TO_WORDS)} />
                                    {/* Providers used before: chosen in place of typing one. */}
                                    {used.length > 0 && (
                                        <div className="flex flex-wrap gap-2">
                                            {used.map((row) => (
                                                <Button key={row.provider} type="button" size="sm" variant="outline" data-testid="used-provider" data-provider={row.provider} onClick={() => setForm({ ...form, to: `${form.to.split("@")[0].trim()}@${row.provider}` })}>
                                                    {row.provider}
                                                </Button>
                                            ))}
                                        </div>
                                    )}
                                </div>
                            {tokens && tokens.length > 0 && (
                                <fieldset className="space-y-2">
                                    <legend className="text-sm font-medium">Token</legend>
                                    {tokens.map((token) => (
                                        <div key={token.token} data-testid="token-choice" data-token={String(token.token)} data-can-send={token.can_send ? "true" : "false"}>
                                            <label className={`flex flex-wrap items-baseline gap-2 text-sm ${token.can_send ? "" : "text-muted-foreground"}`}>
                                                <input
                                                    type="radio"
                                                    name="send-token"
                                                    disabled={!token.can_send}
                                                    checked={chosen?.token === token.token}
                                                    onChange={() => setForm({ ...form, token: String(token.token), from: OWN_BALANCE })}
                                                />
                                                <span className="whitespace-pre-wrap">{youHave(token.token_name, token.balance)}</span>
                                            </label>
                                            {!token.can_send && <p className="text-muted-foreground pl-6 text-sm" data-testid="token-why">{token.why}</p>}
                                        </div>
                                    ))}
                                </fieldset>
                            )}
                            {/* WHERE IT IS PAID FROM: offered where the wallet says there is more than the balance. */}
                            {chosen && chosen.sources.length > 1 && (
                                <fieldset className="space-y-2" data-testid="send-from">
                                    <legend className="text-sm font-medium">{FROM}</legend>
                                    {chosen.sources.map((source) => (
                                        <label key={`${source.from.trustee}/${source.from.kind}/${source.from.tag}`} className="flex flex-wrap items-baseline gap-2 text-sm" data-testid="from-choice" data-what={source.what}>
                                            <input type="radio" name="send-from" checked={samePlace(form.from, source.from)} onChange={() => setForm({ ...form, from: source.from })} />
                                            <span>{sourceWords(source)}</span>
                                        </label>
                                    ))}
                                </fieldset>
                            )}
                            {tokens && tokens.length === 0 && <Quiet>{NOTHING_TO_SEND}</Quiet>}
                            <div className="grid gap-3 sm:grid-cols-2">
                                {/* The token as text: where the plugin lists none (the wallet has not let the bridge see the balances, or the list could not be read). */}
                                {!(tokens && tokens.length > 0) && (
                                    <div className="space-y-1">
                                        <Label htmlFor="send-token">Token</Label>
                                        <Input id="send-token" data-testid="send-token" value={form.token} onChange={(event) => setForm({ ...form, token: event.target.value })} placeholder="its name or its number" autoComplete="off" />
                                        {/* THE TOKEN FIELD'S OWN WAY TO A LIST: the wallet is asked, once, to let the bridge list what the person holds. */}
                                    {bridge.tokensNotGranted && (
                                        <div className="flex flex-wrap items-center gap-3 pt-1 text-sm" data-testid="balances-not-seen">
                                            <Button
                                                type="button"
                                                size="sm"
                                                variant="outline"
                                                disabled={busy.balances}
                                                data-testid="ask-balances"
                                                onClick={() =>
                                                    // (Where the wallet has to ask the person, the press ends with its need: the same button as for a send.)
                                                    void press("balances", null, async () => {
                                                        const answer = await plugin.call("ask_balances", {});
                                                        setSaidNo(answer !== "granted");
                                                        return answer === "granted" ? "" : NOT_LET;
                                                    })
                                                }
                                            >
                                                {saidNo ? ASK_AGAIN : LET_IT_SEE}
                                            </Button>
                                            {/* AFTER A NO the wallet does not ask again until it is told to forget it: where that is done, and the way there. */}
                                            {saidNo && (
                                                <p className="basis-full" data-testid="said-no">
                                                    {SAID_NO}{" "}
                                                    <a
                                                        className="underline underline-offset-2"
                                                        data-testid="wallet-settings"
                                                        href={walletSettings}
                                                        onClick={(event) => {
                                                            // (In the dock nothing navigates: the dock is asked for the wallet's screen.)
                                                            if (!framed) return;
                                                            event.preventDefault();
                                                            openApp("tokens", WALLET_SETTINGS_PATH);
                                                        }}
                                                    >
                                                        {OPEN_WALLET_SETTINGS}
                                                    </a>
                                                </p>
                                            )}
                                        </div>
                                    )}
                                    </div>
                                )}
                                <div className="space-y-1">
                                    <Label htmlFor="send-amount">Amount</Label>
                                    <Input id="send-amount" ref={amountField} data-testid="send-amount" value={form.amount} onChange={(event) => setForm({ ...form, amount: event.target.value })} inputMode="decimal" autoComplete="off" />
                                </div>
                                <div className="space-y-1">
                                    <Label htmlFor="send-days">{VALID_DAYS}</Label>
                                    <Input id="send-days" data-testid="send-days" value={form.days} onChange={(event) => setForm({ ...form, days: event.target.value })} inputMode="numeric" autoComplete="off" />
                                </div>
                            </div>
                            <p className="text-sm" data-testid="take-back-after">{takeBackAfter(form.days)}</p>
                            <Button type="submit" size="lg" disabled={busy.send || going?.stage === "asking"} data-testid="send-button">{SEND}</Button>
                        </form>
                        {/* NO RELAY TO THE NETWORK TYPED: the relay app makes one, on its own page; the form is kept for the way back. */}
                        {noRelay && (
                            <div className="flex flex-wrap items-center gap-3 rounded-xl border border-amber-300 bg-amber-50 p-3 text-sm dark:border-amber-900 dark:bg-amber-950" role="status" data-testid="no-relay">
                                <span>{noRelay.ready ? P.NO_RELAY : P.RELAY_NOT_READY}</span>
                                {noRelay.ready && (
                                    noRelay.need ? (
                                        // THE RELAY APP ASKED FOR ITS OWN PAGE: the library goes there (in the dock it comes up on top) and brings the person back.
                                        <Button type="button" size="sm" data-testid="create-relay" onClick={() => decide(noRelay.need!)}>
                                            {P.CREATE}
                                        </Button>
                                    ) : (
                                        <Button asChild size="sm">
                                            <a href={`${relaySite}${P.relayAdd(noRelay.provider)}`} onClick={toRelay(P.relayAdd(noRelay.provider))} data-testid="create-relay">
                                                {P.CREATE}
                                            </a>
                                        </Button>
                                    )
                                )}
                            </div>
                        )}
                        {/* WHERE THIS GOES: shown before anything is opened or sent. */}
                        {going && (
                            <div className="space-y-2 rounded-md border p-3" data-testid="where" data-stage={going.stage}>
                                {/* WHAT IS SENT: the token by its own label, as the plugin read what was typed. */}
                                <p className="text-sm font-medium" data-testid="where-what">{sending(going.amount, going.label, going.receiver)}</p>
                                <p className="text-muted-foreground text-sm">{WHERE_TITLE}</p>
                                <p className="break-all text-2xl font-semibold" data-testid="where-provider">{going.provider}</p>
                                {going.chain ? (
                                    <p className="flex flex-wrap items-baseline gap-x-2 text-sm" data-testid="where-chain">
                                        {going.stage === "named" && <span className="basis-full">{namedChain(going.provider)}</span>}
                                        {/* (Reached at the provider above: the one this is being sent through.) */}
                                        <ChainName chain={going.chain} seen={{ ...(seen[going.chain] ?? { chain: going.chain, name: "", name_time: 0, same_name: false, problem: "" }), provider: going.provider }} />
                                    </p>
                                ) : (
                                    <p className="text-sm font-medium" data-testid="where-first">{firstTime(going.provider)}</p>
                                )}
                                {going.stage === "confirm" && (
                                    <>
                                        <Button type="button" data-testid="check-button" onClick={() => void check(going)}>{VALIDATE}</Button>
                                        {/* WHAT THE PRESS DOES, for who wants to read it: not in the way of the press. */}
                                        <details className="text-sm" data-testid="where-more">
                                            <summary className="text-muted-foreground cursor-pointer">{HOW_IT_GOES}</summary>
                                            <div className="space-y-1 pt-2">
                                                <p data-testid="need-account">{needAccount(going.provider)}</p>
                                                <Quiet>{whatOpens(going.provider, going.receiver)}</Quiet>
                                                <p className="text-muted-foreground" data-testid="no-account">{noAccount(going.provider)}</p>
                                            </div>
                                        </details>
                                    </>
                                )}
                                {going.stage === "named" && (
                                    <Button type="button" data-testid="send-to-it" onClick={() => void goOn(going)}>{SEND_TO_IT}</Button>
                                )}
                            </div>
                        )}
                        <Note said={said.send} provider={going?.provider} decide={decide} typed />
                        <Note said={said["send-post"]} />
                        <Note said={said["send-window"]} />
                        {receipt && (
                            <details className="text-sm" data-testid="send-receipt">
                                <summary className="text-muted-foreground cursor-pointer">{DETAILS}</summary>
                                <div className="space-y-2 pt-2">
                                    <Quiet>{receipt.said}</Quiet>
                                    <Link link={receipt.link} onCopy={() => copy("send-copy", receipt.link)} />
                                    <Note said={said["send-copy"]} />
                                </div>
                            </details>
                        )}
                    </Section>
                )}

                {/* 1. What arrived: it is here, and one press takes it. */}
                {user && (
                    <Section id="received" title={TITLES.received}>
                        {deposits.length === 0 ? (
                            // (No row yet and more to ask for: the sentence above the button below says so, not "Nothing.")
                            !bridge.moreDeposits && <Quiet>{bridge.loaded ? "Nothing." : "…"}</Quiet>
                        ) : (
                            <ul className="space-y-3">
                                {deposits.map((deposit) => {
                                    return (
                                        <Row
                                            key={deposit.token}
                                            testid="deposit"
                                            data={{ "data-token": String(deposit.token) }}
                                            buttons={
                                                <Button size="sm" disabled={busy.received} data-testid="take" onClick={() => void take(deposit.token)}>
                                                    Take into balance
                                                </Button>
                                            }
                                        >
                                            <p className="font-medium">{deposit.amount} {deposit.token_name}</p>
                                        </Row>
                                    );
                                })}
                            </ul>
                        )}
                        {bridge.moreDeposits && <ShowMore id="deposits" shown={deposits.length} pressed={bridge.pressed.deposits} onMore={() => void bridge.showMore("deposits")} />}
                        <Note said={said.received} decide={decide} />
                    </Section>
                )}

                {/* 4. What the person sent from this device. */}
                {view === "send" && (
                    <Section id="tokens" title={P.TOKENS_TITLE}>
                        {networks.every((network) => network.tokens.length === 0) ? (
                            <p className="rounded-xl border border-dashed p-6 text-center text-sm" data-testid="no-tokens">{P.NO_TOKENS}</p>
                        ) : (
                            <ul className="grid gap-3 sm:grid-cols-2">
                                {networks.flatMap((network) =>
                                    network.tokens.map((token) => (
                                        <li key={`${network.chain}:${token.token}`} className="space-y-3 rounded-lg border p-3" data-testid="token-tile" data-token={String(token.token)}>
                                            <div className="flex items-center gap-2">
                                                <span className={`${P.hueOfName(token.token_name.replace(/^.*\./, ""))} flex size-9 shrink-0 items-center justify-center rounded-full text-sm font-semibold text-white`} aria-hidden="true" data-testid="token-mark">
                                                    {token.token_name.replace(/^.*\./, "").slice(0, 1).toUpperCase()}
                                                </span>
                                                <div className="min-w-0">
                                                    <p className="font-semibold" data-testid="tile-name">{token.token_name}</p>
                                                    <p className="text-muted-foreground text-xs" data-testid="tile-where">{P.tokenWhere(token, P.cardName(network))}</p>
                                                </div>
                                            </div>
                                            <dl className="grid grid-cols-3 gap-2 text-center">
                                                {P.tokenTiles(token).map(([label, figure]) => (
                                                    <div key={label} className="bg-muted/50 rounded-md px-1 py-2">
                                                        <dd className="text-sm font-semibold tabular-nums">{figure}</dd>
                                                        <dt className="text-muted-foreground text-xs">{label}</dt>
                                                    </div>
                                                ))}
                                            </dl>
                                        </li>
                                    )),
                                )}
                            </ul>
                        )}
                    </Section>
                )}
                {user && (
                    <Section id="sent" title={TITLES.sent} help={HOW_IT_COMES_BACK}>
                        {sent.length === 0 ? (
                            <Quiet>{bridge.loaded ? NOTHING_SENT : "…"}</Quiet>
                        ) : (
                            <ul className="space-y-3">
                                {sent.map((row) => {
                                    const key = sentKey(row);
                                    return (
                                        <Row
                                            key={key}
                                            testid="sent-row"
                                            data={{ "data-chain": row.to_chain, "data-seq": String(row.seq), "data-state": row.state }}
                                            buttons={
                                                row.state === STATE.sent && !row.expired && row.has_body && !row.arrived ? (
                                                    <Button size="sm" variant="outline" disabled={busy[key]} data-testid="post-receipt" onClick={() => (providerOfChain(row.to_chain) ? void handOver(key, providerOfChain(row.to_chain), row.to_chain, row.link) : say(key, { text: NO_PROVIDER_KEPT, bad: true }))}>
                                                        {finishOn(providerOfChain(row.to_chain) || OTHER_NETWORK)}
                                                    </Button>
                                                ) : row.state === STATE.canTakeBack && row.has_body ? (
                                                    <Button size="sm" disabled={busy[key]} data-testid="take-back" onClick={() => void press(key, row.to_chain, async () => (await plugin.call("take_back", { to_chain: row.to_chain, seq: Number(row.seq) })).text)}>
                                                        Take back
                                                    </Button>
                                                ) : undefined
                                            }
                                        >
                                            <p className="font-medium" data-testid="sent-what">
                                                {row.amount} {row.token_name} to {row.receiver}
                                                {providerOfChain(row.to_chain) ? `@${providerOfChain(row.to_chain)}` : ""}
                                            </p>
                                            <p data-testid="sent-note">{sentState(row, providerOfChain(row.to_chain))}</p>
                                            <details className="text-muted-foreground" data-testid="sent-details">
                                                <summary className="cursor-pointer">{DETAILS}</summary>
                                                <div className="space-y-1 pt-1">
                                                    <p className="flex flex-wrap items-baseline gap-x-2">
                                                        <span>number {String(row.seq)}, to</span>
                                                        {chainName(row.to_chain)}
                                                    </p>
                                                    <ol className="space-y-0.5">
                                                        {steps(row).map(([what, how], at) => (
                                                            <li key={what} className="flex flex-wrap justify-between gap-x-4" data-testid="step">
                                                                <span>({at + 1}) {what}</span>
                                                                <span>{how}</span>
                                                            </li>
                                                        ))}
                                                    </ol>
                                                    {row.arrived && row.state === STATE.sent && <p data-testid="as-reported">{asReported(providerOfChain(row.to_chain), row.arrived_by)}</p>}
                                                    {untilWhen(row) && <p data-testid="until-when">{untilWhen(row)}</p>}
                                                    {row.state === STATE.sent && (
                                                        <>
                                                            <p>{KEEP_THE_LINK}</p>
                                                            <Link link={row.link} onCopy={() => copy(key, row.link)} />
                                                        </>
                                                    )}
                                                </div>
                                            </details>
                                            <Note said={said[key]} provider={providers[row.to_chain]} />
                                        </Row>
                                    );
                                })}
                            </ul>
                        )}
                    </Section>
                )}

                {/* LESS OFTEN NEEDED, and with more detail: a transfer opened by its link, the other networks, what is held. */}
                <details className="space-y-4" data-testid="more" ref={more}>
                    <summary className="text-muted-foreground cursor-pointer text-sm">{TITLES.more}</summary>
                    <div className="space-y-4 pt-4">
                {/* 2. The transfers the person holds a link for. */}
                <Section id="waiting" title={TITLES.waiting}>
                    {waitingRows.length === 0 ? (
                        <Quiet>{NOTHING_WAITING}</Quiet>
                    ) : (
                        <ul className="space-y-3">
                            {waitingRows.map((row) => {
                                const key = keyOf(row);
                                const seq = Number(row.seq);
                                const what = waitingWhat(row);
                                const about = waitingAbout(row);
                                return (
                                    <Row
                                        key={key}
                                        testid="waiting-row"
                                        data={{ "data-chain": row.from_chain, "data-seq": String(row.seq), "data-state": row.state }}
                                        buttons={
                                            <>
                                                {/* ONE THAT A LINK BROUGHT, signed in: shown, and kept on this press. */}
                                                {row === shown && brought && user && (
                                                    <Button size="sm" disabled={busy.link} data-testid="keep-link" onClick={() => void keepBrought()}>
                                                        {KEEP_TRANSFER}
                                                    </Button>
                                                )}
                                                {canReceive(row) && row !== shown && (
                                                    <Button size="sm" disabled={busy[key]} data-testid="receive" onClick={() =>
                                                        void press(key, row.from_chain, async () => (await plugin.call("receive", { from_chain: row.from_chain, seq, body: "" })).text, "link")
                                                    }>
                                                        Receive
                                                    </Button>
                                                )}
                                                {row.state === STATE.expired && (
                                                    <Button size="sm" disabled={busy[key]} data-testid="void" onClick={() => void press(key, row.from_chain, async () => ((await plugin.call("void", { from_chain: row.from_chain, seq })), VOIDED))}>
                                                        {CANCEL_TRANSFER}
                                                    </Button>
                                                )}
                                                <Button
                                                    size="sm"
                                                    variant="outline"
                                                    disabled={busy[key]}
                                                    data-testid="forget"
                                                    onClick={() => {
                                                        // One only shown (nobody signed in) was never kept: nothing to ask.
                                                        if (row === shown) {
                                                            bridge.setShown(null);
                                                            setBrought(null);
                                                            say("link", null);
                                                            return;
                                                        }
                                                        void press("link", null, async () => ((await plugin.call("forget_link", { from_chain: row.from_chain, seq })), FORGOTTEN));
                                                    }}
                                                >
                                                    Forget
                                                </Button>
                                            </>
                                        }
                                    >
                                        {what && <p className="font-medium">{what}</p>}
                                        <p className="flex flex-wrap items-baseline gap-x-2">
                                            <span>number {String(row.seq)}, from</span>
                                            {chainName(row.from_chain)}
                                        </p>
                                        {about && <p>{about}</p>}
                                        <p className="text-muted-foreground" data-testid="waiting-note">{waitingNote(row)}</p>
                                        <Note said={said[key]} provider={providers[row.from_chain]} />
                                    </Row>
                                );
                            })}
                        </ul>
                    )}
                    <form
                        className="flex flex-wrap items-end gap-2 border-t pt-3"
                        onSubmit={(event) => {
                            event.preventDefault();
                            void open(linkParts(pasted), "press").then((ok) => ok && setPasted(""));
                        }}
                    >
                        <div className="min-w-0 flex-1 basis-64 space-y-1">
                            <Label htmlFor="open-link">Open a link</Label>
                            <Input id="open-link" data-testid="link-field" value={pasted} onChange={(event) => setPasted(event.target.value)} placeholder="Paste the link the sender gave you" autoComplete="off" />
                        </div>
                        <Button type="submit" variant="outline" disabled={busy.link} data-testid="open-link">Open</Button>
                    </form>
                    <Note said={said.link} provider={providers[linkChain]} />
                </Section>

                {/* 5. Where each other chain is reached. */}
                <Section id="chains" title={TITLES.chains}>
                    <Quiet>{PROVIDER_WHY}</Quiet>
                    {chains.length === 0 ? (
                        <Quiet>{NO_OTHER_CHAINS}</Quiet>
                    ) : (
                        <ul className="space-y-3">
                            {chains.map((chain) => {
                                const key = `chain:${chain}`;
                                return (
                                    <Row key={key} testid="chain-row" data={{ "data-chain": chain }}>
                                        <p className="flex flex-wrap items-baseline gap-x-2">
                                                                                        {chainName(chain)}
                                        </p>
                                        <form
                                            className="flex flex-wrap items-end gap-2"
                                            onSubmit={(event) => {
                                                event.preventDefault();
                                                const root = rootOf(chain);
                                                void press(key, chain, async () => {
                                                    await plugin.call("set_provider", { chain, root });
                                                    return providerKept(root);
                                                }).then(() => bridge.readChains());
                                            }}
                                        >
                                            <div className="min-w-0 flex-1 basis-56 space-y-1">
                                                <Label htmlFor={`root-${chain}`}>Where it is reached</Label>
                                                <Input id={`root-${chain}`} data-testid="provider-field" value={rootOf(chain)} onChange={(event) => setRoots({ ...roots, [chain]: event.target.value })} placeholder="example.org:8443" autoComplete="off" />
                                            </div>
                                            <Button type="submit" size="sm" variant="outline" disabled={busy[key]} data-testid="keep-provider">Keep</Button>
                                            {!seen[chain]?.name && (
                                                <Button
                                                    type="button"
                                                    size="sm"
                                                    variant="outline"
                                                    disabled={busy[key]}
                                                    data-testid="prove-name"
                                                    onClick={() =>
                                                        void press(key, chain, async () => {
                                                            await plugin.call("prove_name", { chain });
                                                            return NAME_PROVEN;
                                                        }).then(() => bridge.readChains())
                                                    }
                                                >
                                                    {PROVE_ITS_NAME}
                                                </Button>
                                            )}
                                        </form>
                                        <Note said={said[key]} provider={rootOf(chain)} />
                                    </Row>
                                );
                            })}
                        </ul>
                    )}
                </Section>

                {/* Everywhere: the tokens of other chains here, and what is locked here. */}
                <Section id="wrapped" title={TITLES.wrapped}>
                    {holdings.wrapped.length === 0 ? (
                        // (As with what arrived: no row yet and more to ask for is said above the button below.)
                        !bridge.moreWrapped && <Quiet>{bridge.loaded ? NO_WRAPPED : "…"}</Quiet>
                    ) : (
                        <ul className="space-y-3">
                            {holdings.wrapped.map((wrapped) => (
                                <Row
                                    key={wrapped.token}
                                    testid="wrapped-row"
                                    data={{ "data-token": String(wrapped.token) }}
                                    buttons={
                                        user ? (
                                            <Button
                                                size="sm"
                                                variant="outline"
                                                data-testid="send-back"
                                                onClick={() => {
                                                    // (On History there is no form: Send's own page takes it, with the token and where it goes filled in.)
                                                    if (view !== "send") {
                                                        const to = providerOfChain(wrapped.home_chain);
                                                        leave(`${SEND_PATH}?${new URLSearchParams({ token: String(wrapped.token), ...(to ? { to: `@${to}` } : {}) })}`);
                                                        return;
                                                    }
                                                    // A wrapped token goes only home: the form says where.
                                                    setForm({ ...form, token: String(wrapped.token), from: OWN_BALANCE, to: providerOfChain(wrapped.home_chain) ? `@${providerOfChain(wrapped.home_chain)}` : form.to, amount: "" });
                                                    setReceipt(null);
                                                    say("send", null);
                                                    amountField.current?.focus();
                                                }}
                                            >
                                                Send back
                                            </Button>
                                        ) : undefined
                                    }
                                >
                                    <p className="font-medium">{wrapped.token_name}</p>
                                    <p className="flex flex-wrap items-baseline gap-x-2">
                                        <span>token {wrapped.home_token} at home. Home:</span>
                                        {chainName(wrapped.home_chain)}
                                    </p>
                                </Row>
                            ))}
                        </ul>
                    )}
                    {bridge.moreWrapped && <ShowMore id="wrapped" shown={holdings.wrapped.length} pressed={bridge.pressed.wrapped} onMore={() => void bridge.showMore("wrapped")} />}
                </Section>

                <Section id="locked" title={TITLES.locked}>
                    {holdings.locked.length === 0 ? (
                        <Quiet>{NOTHING_LOCKED}</Quiet>
                    ) : (
                        <ul className="space-y-3">
                            {holdings.locked.map((locked) => (
                                <Row key={`${locked.token}:${locked.chain}`} testid="locked-row">
                                    <p className="font-medium">{locked.amount} {locked.token_name}</p>
                                    <p className="flex flex-wrap items-baseline gap-x-2">
                                        <span>For</span>
                                        {chainName(locked.chain)}
                                    </p>
                                </Row>
                            ))}
                        </ul>
                    )}
                </Section>
                    </div>
                </details>
            </main>
        </div>
    );
};
