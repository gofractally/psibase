// WHAT STANDS BETWEEN THE PAGE AND THE MESSAGES (../keys.ts): nobody is
// signed in; the account's key roots are not on the network yet; the vault
// is locked; this device's passkey is not the account's; the browser keeps
// the vault apart from this page. Each is said on a screen of its own,
// with the one thing to do. NOTHING HERE ASKS ABOUT A KEY: there is no key
// to make, to save or to publish in Chat.
import { Hourglass, KeyRound, Lock, LogIn, MessageCircle, RefreshCw, ShieldAlert } from "lucide-react";
import type { ReactNode } from "react";

import { Account } from "@/components/account";
import type { Keys } from "@/keys";

const Screen = ({ id, icon, title, children }: { id: string; icon: ReactNode; title: string; children: ReactNode }) => (
    <div className="gate" data-testid={`gate-${id}`}>
        <i className="gate-icon" aria-hidden>
            {icon}
        </i>
        <h1>{title}</h1>
        {children}
    </div>
);

export const Starting = () => (
    <div className="gate" data-testid="gate-starting" role="status">
        <p className="muted">Opening Chat…</p>
    </div>
);

export const Gate = ({
    keys,
    user,
    ownTab,
    busy,
    onSignIn,
    onRetry,
}: {
    keys: Exclude<Keys, { kind: "ready" }>;
    user: string;
    /** This page is the top of its tab: a round of signing in can be made from here. */
    ownTab: boolean;
    busy: boolean;
    onSignIn: () => void;
    onRetry: () => void;
}) => {
    const again = (
        <button type="button" className="btn primary" disabled={busy} onClick={onRetry}>
            <RefreshCw aria-hidden /> Try again
        </button>
    );
    switch (keys.kind) {
        case "signed-out":
            return (
                <Screen id="signed-out" icon={<MessageCircle />} title="Sign in to use Chat">
                    <p>Messages are sealed to your account, so Chat needs to know whose they are.</p>
                    {/* (Inside the dock the account, and every round of it, is the dock's: no button of this page's. lib/own-chrome.ts) */}
                    {ownTab && (
                        <button type="button" className="btn primary" onClick={onSignIn}>
                            <LogIn aria-hidden /> Sign in
                        </button>
                    )}
                </Screen>
            );
        case "pending":
            return (
                <Screen id="pending" icon={<Hourglass />} title="Getting your account ready">
                    <p role="status">
                        The network is being told how to seal messages to <Account name={user} />. This takes a moment after you sign in, and Chat opens by itself when it
                        is done.
                    </p>
                </Screen>
            );
        case "locked":
            return (
                <Screen id="locked" icon={<Lock />} title="Unlock your vault to read your messages">
                    <p>
                        Your messages are sealed to keys that only your vault has, and the vault of <Account name={user} /> is locked on this device.
                    </p>
                    <p>Unlock it with your passkey: open the account menu of the network's bar and sign in again as this account. Chat opens when it is unlocked.</p>
                    {again}
                </Screen>
            );
        case "other-passkey":
            return (
                <Screen id="other-passkey" icon={<KeyRound />} title="This device used a different passkey">
                    <p>
                        The keys people seal messages to for <Account name={user} /> were made with another passkey than the one this device signed in with. This device
                        cannot open those messages, and Chat shows nothing here rather than something that would not be yours.
                    </p>
                    <p>Sign in on this device with the passkey your account was set up with. Nothing is changed on the network from here.</p>
                    {again}
                </Screen>
            );
        case "apart":
            return (
                <Screen id="apart" icon={<ShieldAlert />} title="This browser keeps your vault apart from this page">
                    <p>
                        Your messages are opened by your vault, and this browser does not let this page reach it: it keeps each site's storage separate, and your keys
                        are never copied out of the vault.
                    </p>
                    <p>{ownTab ? "Open Chat from the network's home page, where your vault is." : "Chat cannot open your messages in this browser as it is set up."}</p>
                    {again}
                </Screen>
            );
        case "error":
            return (
                <Screen id="error" icon={<KeyRound />} title="Chat could not start">
                    <p role="alert">{keys.text}</p>
                    {again}
                </Screen>
            );
    }
};
