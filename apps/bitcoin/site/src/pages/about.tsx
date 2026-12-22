import { type ReactNode, useEffect } from "react";
import { Link, useLocation } from "react-router-dom";

import { Screen } from "@/components/ui";

import { useBridge } from "@/hooks/use-bridge";
import { useWallet } from "@/hooks/use-wallet";
import { BRIDGE_UNIT, bridgeNetworkName } from "@/lib/bridge";

const Part = ({ id, title, children }: { id: string; title: string; children: ReactNode }) => (
    <section id={id} aria-labelledby={`${id}-title`} className="scroll-mt-6">
        <h2 id={`${id}-title`} className="text-lg font-semibold tracking-tight">
            {title}
        </h2>
        <div className="text-muted-foreground mt-2 space-y-3 text-sm leading-relaxed">{children}</div>
    </section>
);

const Term = ({ children }: { children: ReactNode }) => <strong className="text-foreground font-semibold">{children}</strong>;

/**
 * THE WRITE-UP the screens' "i" notes link to: what each of the two
 * holdings is, who can move it, and what this network checks of Bitcoin.
 * The screens say figures; this says what the figures are. It reads
 * nothing of its own: the two figures in it are the bridge's, as the
 * Bridge screen has them.
 */
export const AboutPage = () => {
    const { hash } = useLocation();
    const { network } = useWallet();
    const bridge = useBridge();
    const state = bridge.overview?.bridge.ready ? bridge.overview.bridge : undefined;
    const confirmations = state ? `${state.required} confirmation${state.required === 1 ? "" : "s"}` : "the confirmations the relay asks for";
    // (A link to a part of this screen arrives at that part.)
    useEffect(() => {
        if (hash) document.getElementById(hash.slice(1))?.scrollIntoView({ block: "start" });
    }, [hash]);
    return (
        <Screen
            title="What you hold here"
            lede="This app shows two different things under one name. They are held differently, moved differently and lost differently."
        >
            <div className="overflow-x-auto" data-testid="about-compare">
                <table className="w-full min-w-[30rem] border-collapse text-left text-sm">
                    <thead>
                        <tr className="border-b">
                            <th className="py-2 pr-3 font-medium" />
                            <th className="py-2 pr-3 font-semibold">Wallet</th>
                            <th className="py-2 font-semibold">Bridge</th>
                        </tr>
                    </thead>
                    <tbody className="text-muted-foreground divide-y align-top">
                        <tr>
                            <th className="text-foreground py-2 pr-3 font-medium">What it is</th>
                            <td className="py-2 pr-3">Bitcoin, on Bitcoin ({network.unit})</td>
                            <td className="py-2">A token on this network ({BRIDGE_UNIT}), one unit for each satoshi</td>
                        </tr>
                        <tr>
                            <th className="text-foreground py-2 pr-3 font-medium">Who can move it</th>
                            <td className="py-2 pr-3">Only your keys, in your vault</td>
                            <td className="py-2">Your account here. On Bitcoin: 2 of the bridge&apos;s 3 signers</td>
                        </tr>
                        <tr>
                            <th className="text-foreground py-2 pr-3 font-medium">Where it is written</th>
                            <td className="py-2 pr-3">Bitcoin&apos;s own blocks</td>
                            <td className="py-2">This network&apos;s chain</td>
                        </tr>
                        <tr>
                            <th className="text-foreground py-2 pr-3 font-medium">How it is lost</th>
                            <td className="py-2 pr-3">You lose your passkey and your recovery phrase</td>
                            <td className="py-2">Two signers sign wrongly or lose their keys</td>
                        </tr>
                    </tbody>
                </table>
            </div>

            <Part id="wallet" title="Your wallet">
                <p>
                    <Term>Bitcoin itself.</Term> The Wallet screen shows bitcoin that is on the Bitcoin network and nowhere
                    else. Its keys are made by your passkey and kept in your vault. This app asks the vault for public keys
                    and for signatures, and never sees a private key. Nobody on this network can move, freeze or recover it.
                </p>
                <p>
                    <Term>Read from servers you choose.</Term> The page asks the Bitcoin servers named in{" "}
                    <Link to="/settings" className="underline underline-offset-4">
                        Settings
                    </Link>{" "}
                    which payments your addresses received, and hands them your signed payments. Those servers learn which
                    addresses your browser asks about.
                </p>
                <p>
                    <Term>Final.</Term> A payment that was sent cannot be called back, by this app or by anyone.
                </p>
            </Part>

            <Part id="bridge" title="The bridge">
                <p>
                    <Term>A token, not bitcoin in your wallet.</Term> The Bridge screen shows {BRIDGE_UNIT}: a token on this
                    network, held for your account. Each unit is a claim on one satoshi in a Bitcoin wallet that pays out
                    on the signatures of two of three named signers
                    {state ? `, on ${bridgeNetworkName(state.network)}` : ""}. It moves with your account here, not with your
                    Bitcoin keys.
                </p>
                <p>
                    <Term>Moving in.</Term> You pay bitcoin from your wallet to a deposit address that is your account&apos;s
                    alone. When Bitcoin has given the payment {confirmations} and its proof has been published here in time,
                    the bridge holds the same amount for your account, less its fee.
                </p>
                <p>
                    <Term>Using it here.</Term> What the bridge holds for you is not in your balance yet. To pay or bid with
                    it on this network, open the network&apos;s Wallet app (the one for tokens, not this app&apos;s Wallet
                    screen), accept the token {BRIDGE_UNIT} once, and take it from the bridge&apos;s holding into your
                    balance. Moving bitcoin out is paid from what the bridge holds, so put it back there first.
                </p>
                <p>
                    <Term>Moving out.</Term> You name a Bitcoin address and an amount. The amount, the bridge&apos;s fee and
                    the most you will pay in Bitcoin fees are set aside. The bridge pays in batches, and two signers sign
                    each one. From the time the bridge allows it you start your batch from this page; once it is
                    signed you send it to Bitcoin and, when Bitcoin has confirmed it, bring the proof that settles it
                    here: a press each. Until it is in a batch you can cancel it; after that nobody can.
                </p>
                <p>
                    <Term>It can stop.</Term> If the relay stops, or somebody proves the bridge&apos;s wallet was spent
                    outside these rules, moving in and out stops.
                </p>
            </Part>

            <Part id="relay" title="The relay and proofs">
                <p>
                    <Term>What this network knows of Bitcoin.</Term> The relay keeps Bitcoin&apos;s block headers, from a
                    trusted block on. It takes a header only if it links to one it has and carries its proof of work, and it
                    follows the chain with the most work. The{" "}
                    <Link to="/relay" className="underline underline-offset-4">
                        Relay screen
                    </Link>{" "}
                    shows them as they arrive.
                </p>
                <p>
                    <Term>What a proof shows.</Term> That a transaction is in a block the relay has, deep enough to count.
                    That is all the bridge takes as true of a deposit or a payout.
                </p>
                <p>
                    <Term>What it does not show.</Term> That the transaction was valid. A block with enough work is taken at
                    its word, as a light Bitcoin wallet takes it.
                </p>
                <p>
                    <Term>Nobody&apos;s word is needed, and nobody&apos;s help.</Term> Anyone may bring a header or a proof,
                    and each is checked the same whoever brings it. You bring your own proofs from this page, with any
                    headers the relay lacks, read from your wallet&apos;s Bitcoin servers: a deposit&apos;s, and a
                    payment out&apos;s once two signers have signed it, which this page also sends to Bitcoin.
                    Starting the batch of your payment out, when the bridge allows it, is yours too. Each is a
                    transaction signed as you, on your fuel, and waits for your press on the Bridge screen. On the
                    Relay screen you can switch on that this page sends your proofs without asking each time, while
                    it is open, and allow this app to start your payments out when they are due (Home asks you
                    once, and tells you of each one it sends). The one part that is somebody else&apos;s is the
                    signing: two of the three signers must sign.
                </p>
            </Part>

            <Part id="terms" title="The terms">
                <p>
                    What is and is not promised is in the app&apos;s terms of service. This is development software: use it
                    with a test network&apos;s coins, or with amounts you can afford to lose.
                </p>
            </Part>
        </Screen>
    );
};
