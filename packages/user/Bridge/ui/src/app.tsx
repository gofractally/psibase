// The bridge's page: one screen, the sections of ../MOCK.md in the order a
// person needs them. It has NO LOGIC OF ITS OWN: every button is one
// method of the client plugin, every refusal is shown in the plugin's (or
// the service's) own words, and everything listed is read again when the
// plugin says something changed.
import { type FormEvent, type ReactNode, useCallback, useEffect, useRef, useState } from "react";

import { ChainName } from "@/components/chain-name";

import { type Bridge, useBridge } from "@/hooks/use-bridge";
import { WALLET_CONFIRMS_ON_ITS_OWN_PAGES } from "@/lib/mode";
import { type BridgePlugin, type Progress, STATE, type Waiting } from "@/lib/plugin";
import { backToReceived, backToSend, returned, walletPage } from "@/lib/wallet";
import {
    ALSO_WHAT_YOU_PUT_IN,
    CANNOT_ASK_YET,
    CANNOT_SEE_BALANCES,
    DECIDE_IN_WALLET,
    DEFAULT_DAYS,
    HOW_IT_COMES_BACK,
    INTRO,
    IN_NOW_SEND,
    IN_YOUR_BALANCE,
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
    NOT_PUT_IN,
    NOT_TAKEN_OUT,
    NO_OTHER_CHAINS,
    NO_WRAPPED,
    OPEN_IT_THERE,
    PROVE_ITS_NAME,
    PROVIDER_WHY,
    RECEIVED_TAKE_IT,
    SEND_HINTS,
    SHOWN_NOT_KEPT,
    SIGN_IN,
    VOIDED,
    WHY_TWO_STEPS,
    allowCommand,
    approvalPage,
    forgotten,
    hostsToAllow,
    linkParts,
    notAllowed,
    openedBy,
    providerKept,
    putIn,
    receivedNotTaken,
    sentState,
    steps,
    takeBackAfter,
    untilWhen,
    waitingAbout,
    waitingNote,
    waitingWhat,
    why,
    youHave,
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
};

const OTHER = "other";
const DAYS_REFUSED = "a transfer is given 1 to 22 days to be received";

/** A sentence after a press: green, or the refusal in red; and what to do where a host is not allowed. */
const Note = ({ said, provider }: { said?: Said; provider?: string }) => {
    if (!said || !said.text) return null;
    return (
        <div className="space-y-2 text-sm" data-testid="note" data-bad={said.bad ? "true" : "false"}>
            <p role={said.bad ? "alert" : "status"} className={said.bad ? "text-destructive" : "text-emerald-700 dark:text-emerald-400"}>
                {said.text}
            </p>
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

const Section = ({ id, title, children }: { id: string; title: string; children: ReactNode }) => (
    <section aria-labelledby={`${id}-title`} data-testid={id} className="bg-card space-y-3 rounded-xl border p-4 sm:p-5">
        <h2 id={`${id}-title`} className="text-base font-semibold">
            {title}
        </h2>
        {children}
    </section>
);

const Quiet = ({ children }: { children: ReactNode }) => <p className="text-muted-foreground text-sm">{children}</p>;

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

export const App = ({
    plugin,
    twoSteps = WALLET_CONFIRMS_ON_ITS_OWN_PAGES,
    leave = (address: string) => window.location.assign(address),
}: {
    plugin: BridgePlugin;
    /** The wallet confirms what leaves and enters the balance on its own pages (`lib/mode.ts`). */
    twoSteps?: boolean;
    /** Leaves this page for another address (the wallet's page). */
    leave?: (address: string) => void;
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

    /**
     * A press: one call of the plugin. What it answers is said in green
     * under what was pressed; a refusal in red, in its own words. Then
     * everything is read again.
     */
    const press = useCallback(
        async (key: string, chain: string | null, run: () => Promise<string>, doneAt: string = key) => {
            say(key, null);
            if (doneAt !== key) say(doneAt, null);
            setBusy((was) => ({ ...was, [key]: true }));
            let done = false;
            try {
                // (`doneAt`: where it is said that it was done, when what was pressed is gone by then.)
                say(doneAt, { text: await run(), bad: false });
                done = true;
            } catch (error) {
                say(key, { text: why(error), bad: true, allow: notAllowed(error) && chain !== null ? chain : undefined });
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
    const open = useCallback(
        async (parts: LinkParts | null) => {
            if (!parts) {
                say("link", { text: NOT_A_LINK, bad: true });
                return false;
            }
            const args = { from_chain: parts.from, seq: parts.seq, body: parts.body };
            setLinkChain(parts.from.toLowerCase());
            // Kept for the signed-in account; shown to anybody.
            if (plugin.state().user) return press("link", parts.from, async () => ((await plugin.call("add_link", args)), ""));
            return press("link", parts.from, async () => {
                bridge.setShown(await plugin.call("transfer", args));
                return SHOWN_NOT_KEPT;
            });
        },
        [plugin, press, say, bridge],
    );

    // THE PAGE IS ALSO OPENED BY A LINK: /receive?from=…&n=…
    const opened = useRef(false);
    useEffect(() => {
        if (user === undefined || opened.current) return;
        opened.current = true;
        const parts = openedBy(window.location);
        if (!parts) return;
        void open(parts).then((kept) => {
            // Kept: the address is the page's own again (a reload does not ask twice).
            if (kept && plugin.state().user) window.history.replaceState(null, "", "/");
        });
    }, [user, open, plugin]);

    // ---- the send form ----

    const [form, setForm] = useState({ token: "", amount: "", chain: "", other: "", receiver: "", days: String(DEFAULT_DAYS) });
    const [receipt, setReceipt] = useState<{ link: string; chain: string } | null>(null);
    const amountField = useRef<HTMLInputElement>(null);
    // THE TOKEN IS A CHOICE where the plugin lists the person's tokens; a
    // wrapped one goes only home, so choosing it chooses the chain.
    const chosen = tokens?.find((token) => String(token.token) === form.token.trim() && token.can_send);
    const home = chosen?.home_chain ?? "";
    const offered = home ? [home] : chains;
    const picked = home || (chains.includes(form.chain) ? form.chain : OTHER);
    const toChain = picked === OTHER ? form.other.trim() : picked;

    // BACK FROM THE WALLET (the two-step mode): the form is as it was left,
    // and what the wallet says was done is said. (It proves nothing: what
    // the bridge holds is read again through the plugin, as on any load.)
    const cameBack = useRef(false);
    useEffect(() => {
        if (user === undefined || cameBack.current) return;
        cameBack.current = true;
        if (window.location.pathname !== "/") return;
        const back = returned(window.location.search);
        if (!back) return;
        if (back.to === "send") {
            const { draft } = back;
            setForm({ token: draft.token, amount: draft.amount, chain: draft.chain, other: draft.chain, receiver: draft.receiver, days: draft.days || String(DEFAULT_DAYS) });
            if (back.status === "deposited") say("send", { text: IN_NOW_SEND, bad: false });
            else if (back.status === "cancelled") say("send", { text: NOT_PUT_IN, bad: false });
        } else if (back.status === "withdrawn") say("received", { text: IN_YOUR_BALANCE, bad: false });
        else if (back.status === "cancelled") say("received", { text: NOT_TAKEN_OUT, bad: false });
        window.history.replaceState(null, "", "/");
    }, [user, say]);

    /** STEP 1 of a send in two steps: the token is opened at the bridge, and the wallet's page puts the amount in. */
    const putItIn = () =>
        void press("send", null, async () => {
            const token = await plugin.call("open_deposits", { token: form.token });
            leave(walletPage("deposit", token, form.amount, backToSend({ token: form.token, amount: form.amount, chain: toChain, receiver: form.receiver, days: form.days }, window.location), window.location));
            return "";
        });

    const send = (event: FormEvent) => {
        event.preventDefault();
        setReceipt(null);
        const days = form.days.trim() === "" ? String(DEFAULT_DAYS) : form.days.trim();
        // (What is not a number is not sent as one: the plugin's own sentence for it.)
        if (!/^[0-9]{1,5}$/.test(days)) {
            say("send", { text: DAYS_REFUSED, bad: true });
            return;
        }
        void press("send", toChain, async () => {
            // In two steps: out of what the person put in at their wallet, the bridge's own actions alone.
            const sentNow = await plugin.call(twoSteps ? "send_from_deposit" : "send", { token: form.token, amount: form.amount, to_chain: toChain, receiver: form.receiver, days: Number(days) });
            if (sentNow.link) setReceipt({ link: sentNow.link, chain: toChain.toLowerCase() });
            bridge.name(toChain.toLowerCase());
            return sentNow.text;
        });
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
    const waitingRows: Waiting[] = [...waiting, ...(shown ? [shown] : [])];
    const keyOf = (row: Waiting) => `waiting:${row.from_chain}:${row.seq}`;
    const sentKey = (row: Progress) => `sent:${row.to_chain}:${row.seq}`;
    const canReceive = (row: Waiting) =>
        row.state === STATE.ready || row.state === STATE.notReceived || row.state === STATE.waiting || row.state === STATE.unknown;

    return (
        <div className="bg-background text-foreground min-h-dvh">
            <header className="flex h-14 shrink-0 items-center gap-3 border-b px-4">
                <h1 className="text-base font-semibold">Bridge</h1>
                <span className="ml-auto" />
                {user ? (
                    <>
                        <span className="text-muted-foreground text-sm" data-testid="whoami">{user}</span>
                        <AccountMenu />
                    </>
                ) : user === "" ? (
                    <Button size="sm" variant="outline" onClick={() => signIn()} data-testid="header-sign-in">
                        Sign in
                    </Button>
                ) : null}
            </header>

            <main className="mx-auto w-full max-w-3xl space-y-4 p-3 sm:p-6" data-testid="bridge" data-loaded={bridge.loaded ? "true" : "false"}>
                <Quiet>{INTRO}</Quiet>
                {user === "" && (
                    <p className="flex flex-wrap items-center gap-3 text-sm" data-testid="signed-out">
                        <Button onClick={() => signIn()} data-testid="sign-in">Sign in</Button>
                        {SIGN_IN}
                    </p>
                )}
                {bridge.failure && <p role="alert" className="text-destructive text-sm" data-testid="failure">{bridge.failure}</p>}

                {/* 1. What arrived: it is here, and one press takes it. */}
                {user && (
                    <Section id="received" title="Received, not yet in your balance">
                        {deposits.length === 0 ? (
                            <Quiet>{bridge.loaded ? "Nothing." : "…"}</Quiet>
                        ) : (
                            <ul className="space-y-3">
                                {deposits.map((deposit) => {
                                    return (
                                        <Row
                                            key={deposit.token}
                                            testid="deposit"
                                            data={{ "data-token": String(deposit.token) }}
                                            buttons={
                                                twoSteps ? (
                                                    // IN TWO STEPS an amount at the bridge always has both ways out: on, or back.
                                                    <>
                                                        <Button
                                                            size="sm"
                                                            variant="outline"
                                                            data-testid="send-it"
                                                            onClick={() => {
                                                                setForm({ ...form, token: String(deposit.token), amount: deposit.amount });
                                                                setReceipt(null);
                                                                say("send", null);
                                                                amountField.current?.focus();
                                                            }}
                                                        >
                                                            Send it
                                                        </Button>
                                                        <Button size="sm" data-testid="take" onClick={() => leave(walletPage("withdraw", deposit.token, deposit.amount, backToReceived(window.location), window.location))}>
                                                            Take it into your balance
                                                        </Button>
                                                    </>
                                                ) : (
                                                    <Button size="sm" disabled={busy.received} data-testid="take" onClick={() => void press("received", null, async () => (await plugin.call("take", { token: deposit.token })).text)}>
                                                        Take into balance
                                                    </Button>
                                                )
                                            }
                                        >
                                            <p className="font-medium">{deposit.amount} {deposit.token_name}</p>
                                        </Row>
                                    );
                                })}
                            </ul>
                        )}
                        {twoSteps && <Quiet>{ALSO_WHAT_YOU_PUT_IN}</Quiet>}
                        <Note said={said.received} />
                    </Section>
                )}

                {/* 2. The transfers the person holds a link for. */}
                <Section id="waiting" title="Waiting for you">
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
                                                {canReceive(row) && (
                                                    <Button size="sm" disabled={busy[key]} data-testid="receive" onClick={() =>
                                                        void press(key, row.from_chain, async () => {
                                                            const { text } = await plugin.call("receive", { from_chain: row.from_chain, seq, body: "" });
                                                            // In two steps it is received and waits above, where the wallet's page takes it.
                                                            return twoSteps && receivedNotTaken(text) ? RECEIVED_TAKE_IT : text;
                                                        }, "link")
                                                    }>
                                                        Receive
                                                    </Button>
                                                )}
                                                {row.state === STATE.expired && (
                                                    <Button size="sm" disabled={busy[key]} data-testid="void" onClick={() => void press(key, row.from_chain, async () => ((await plugin.call("void", { from_chain: row.from_chain, seq })), VOIDED))}>
                                                        Void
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
                                                            say("link", null);
                                                            return;
                                                        }
                                                        void press("link", null, async () => ((await plugin.call("forget_link", { from_chain: row.from_chain, seq })), forgotten(row.seq)));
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
                            void open(linkParts(pasted)).then((ok) => ok && setPasted(""));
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

                {/* 3. Send. */}
                {user && (
                    <Section id="send" title="Send to another chain">
                        {twoSteps && <p className="text-sm" data-testid="why-two-steps">{WHY_TWO_STEPS}</p>}
                        <form className="space-y-3" onSubmit={send}>
                            {bridge.tokensNotGranted && (
                                <div className="flex flex-wrap items-center gap-3 text-sm" data-testid="balances-not-seen">
                                    <span>{CANNOT_SEE_BALANCES}</span>
                                    <Button
                                        type="button"
                                        size="sm"
                                        variant="outline"
                                        disabled={busy.balances}
                                        data-testid="ask-balances"
                                        onClick={() =>
                                            void press("balances", null, async () => {
                                                try {
                                                    return (await plugin.call("ask_balances", {})) === "granted" ? "" : NOT_LET;
                                                } catch (error) {
                                                    // The wallet asks on its own page: opened beside this one.
                                                    const decide = approvalPage(error, user, window.location);
                                                    if (!decide) throw error;
                                                    window.open(decide, "_blank", "noopener");
                                                    return DECIDE_IN_WALLET;
                                                }
                                            })
                                        }
                                    >
                                        {LET_IT_SEE}
                                    </Button>
                                </div>
                            )}
                            <Note said={said.balances} />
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
                                                    onChange={() => setForm({ ...form, token: String(token.token) })}
                                                />
                                                <span className="whitespace-pre-wrap">{youHave(token.token_name, token.balance)}</span>
                                            </label>
                                            {!token.can_send && <p className="text-muted-foreground pl-6 text-sm" data-testid="token-why">{token.why}</p>}
                                        </div>
                                    ))}
                                </fieldset>
                            )}
                            {tokens && tokens.length === 0 && <Quiet>{NOTHING_TO_SEND}</Quiet>}
                            <div className="grid gap-3 sm:grid-cols-2">
                                {/* The token as text: where the plugin lists none (the wallet has not let the bridge see the balances, or the list could not be read). */}
                                {!(tokens && tokens.length > 0) && (
                                    <div className="space-y-1">
                                        <Label htmlFor="send-token">Token</Label>
                                        <Input id="send-token" data-testid="send-token" value={form.token} onChange={(event) => setForm({ ...form, token: event.target.value })} placeholder="its symbol or its number" autoComplete="off" />
                                    </div>
                                )}
                                <div className="space-y-1">
                                    <Label htmlFor="send-amount">Amount</Label>
                                    <Input id="send-amount" ref={amountField} data-testid="send-amount" value={form.amount} onChange={(event) => setForm({ ...form, amount: event.target.value })} inputMode="decimal" autoComplete="off" />
                                </div>
                            </div>
                            <fieldset className="space-y-2">
                                <legend className="text-sm font-medium">To chain</legend>
                                {offered.map((chain) => (
                                    <label key={chain} className="flex flex-wrap items-baseline gap-2 text-sm" data-testid="chain-choice" data-chain={chain}>
                                        <input type="radio" name="to-chain" checked={picked === chain} onChange={() => setForm({ ...form, chain })} />
                                        {chainName(chain)}
                                    </label>
                                ))}
                                {/* A wrapped token goes only home: no other chain is offered for it. */}
                                {!home && (
                                    <label className="flex flex-wrap items-baseline gap-2 text-sm" data-testid="chain-choice" data-chain={OTHER}>
                                        {chains.length > 0 && <input type="radio" name="to-chain" checked={picked === OTHER} onChange={() => setForm({ ...form, chain: OTHER })} />}
                                        <span>{chains.length > 0 ? "another chain" : "that chain's id"}</span>
                                    </label>
                                )}
                                {picked === OTHER && (
                                    <Input data-testid="send-chain" aria-label="That chain's id" value={form.other} onChange={(event) => setForm({ ...form, other: event.target.value })} placeholder="that chain's id: 64 hex digits" autoComplete="off" className="font-mono text-xs" />
                                )}
                            </fieldset>
                            <div className="grid gap-3 sm:grid-cols-2">
                                <div className="space-y-1">
                                    <Label htmlFor="send-receiver">To account</Label>
                                    <Input id="send-receiver" data-testid="send-receiver" value={form.receiver} onChange={(event) => setForm({ ...form, receiver: event.target.value })} placeholder="the account on that chain" autoComplete="off" />
                                </div>
                                <div className="space-y-1">
                                    <Label htmlFor="send-days">Can be received for (days)</Label>
                                    <Input id="send-days" data-testid="send-days" value={form.days} onChange={(event) => setForm({ ...form, days: event.target.value })} inputMode="numeric" autoComplete="off" />
                                </div>
                            </div>
                            <p className="text-sm" data-testid="take-back-after">{takeBackAfter(form.days)}</p>
                            {SEND_HINTS.map((hint) => (
                                <Quiet key={hint}>{hint}</Quiet>
                            ))}
                            {twoSteps ? (
                                <div className="flex flex-wrap gap-2">
                                    <Button type="button" variant="outline" disabled={busy.send} data-testid="put-in" onClick={putItIn}>
                                        1. {putIn(form.amount, chosen?.token_name ?? form.token)}
                                    </Button>
                                    <Button type="submit" disabled={busy.send} data-testid="send-button">2. Send</Button>
                                </div>
                            ) : (
                                <Button type="submit" disabled={busy.send} data-testid="send-button">Send</Button>
                            )}
                        </form>
                        <Note said={said.send} provider={providers[toChain]} />
                        {receipt && (
                            <div className="space-y-2" data-testid="send-receipt">
                                <Link link={receipt.link} onCopy={() => copy("send-copy", receipt.link)} />
                                <Note said={said["send-copy"]} />
                            </div>
                        )}
                    </Section>
                )}

                {/* 4. What the person sent from this device. */}
                {user && (
                    <Section id="sent" title="On its way">
                        <Quiet>{HOW_IT_COMES_BACK}</Quiet>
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
                                                row.state === STATE.canTakeBack && row.has_body ? (
                                                    <Button size="sm" disabled={busy[key]} data-testid="take-back" onClick={() => void press(key, row.to_chain, async () => (await plugin.call(twoSteps ? "refund" : "take_back", { to_chain: row.to_chain, seq: Number(row.seq) })).text)}>
                                                        Take back
                                                    </Button>
                                                ) : undefined
                                            }
                                        >
                                            <p className="font-medium">{row.amount} {row.token_name} to {row.receiver}</p>
                                            <p className="flex flex-wrap items-baseline gap-x-2">
                                                <span>number {String(row.seq)}, to</span>
                                                {chainName(row.to_chain)}
                                            </p>
                                            <ol className="text-muted-foreground space-y-0.5">
                                                {steps(row).map(([what, how], at) => (
                                                    <li key={what} className="flex flex-wrap justify-between gap-x-4" data-testid="step">
                                                        <span>({at + 1}) {what}</span>
                                                        <span>{how}</span>
                                                    </li>
                                                ))}
                                            </ol>
                                            <p data-testid="sent-note">{sentState(row)}</p>
                                            {untilWhen(row) && <p data-testid="until-when">{untilWhen(row)}</p>}
                                            {row.state === STATE.sent && (
                                                <>
                                                    <Quiet>{KEEP_THE_LINK}</Quiet>
                                                    <Link link={row.link} onCopy={() => copy(key, row.link)} />
                                                </>
                                            )}
                                            <Note said={said[key]} provider={providers[row.to_chain]} />
                                        </Row>
                                    );
                                })}
                            </ul>
                        )}
                    </Section>
                )}

                {/* 5. Where each other chain is reached. */}
                <Section id="chains" title="Other chains">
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
                <Section id="wrapped" title="Your tokens from other chains">
                    {holdings.wrapped.length === 0 ? (
                        <Quiet>{bridge.loaded ? NO_WRAPPED : "…"}</Quiet>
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
                                                    // A wrapped token goes only home: the form says where.
                                                    setForm({ ...form, token: String(wrapped.token), chain: wrapped.home_chain, amount: "" });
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
                </Section>

                <Section id="locked" title="Locked here for other chains">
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
            </main>
        </div>
    );
};
