// WHAT STANDS BETWEEN THE PAGE AND THE MESSAGES (../identity.ts): nobody is
// signed in; Chat was never set up for the account; the vault is locked; Files asks once; the chain has other
// keys than this device's. Each is said on a screen of its own, with the
// one thing to do. Nothing here decides anything: `bootstrap` did.
import { KeyRound, Lock, LogIn, MessageCircle, RefreshCw } from "lucide-react";
import type { ReactNode } from "react";

import { Account } from "@/components/account";
import type { Identity } from "@/identity";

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
    identity,
    user,
    ownTab,
    busy,
    onSignIn,
    onRetry,
    onSetup,
    onPublish,
    onProceed,
}: {
    identity: Exclude<Identity, { kind: "ready" }>;
    user: string;
    /** This page is the top of its tab: a round of signing in can be made from here. */
    ownTab: boolean;
    busy: boolean;
    onSignIn: () => void;
    onRetry: () => void;
    /** The one press that makes the account's first chat key. */
    onSetup: () => void;
    onPublish: () => void;
    onProceed: (hop: string) => void;
}) => {
    switch (identity.kind) {
        case "signed-out":
            return (
                <Screen id="signed-out" icon={<MessageCircle />} title="Sign in to use Chat">
                    <p>Messages are sealed to your account's chat key, so Chat needs to know whose they are.</p>
                    {/* (Inside the dock the account, and every round of it, is the dock's: no button of this page's. lib/own-chrome.ts) */}
                    {ownTab && (
                        <button type="button" className="btn primary" onClick={onSignIn}>
                            <LogIn aria-hidden /> Sign in
                        </button>
                    )}
                </Screen>
            );
        case "setup":
            return (
                <Screen id="setup" icon={<MessageCircle />} title="Set up Chat">
                    <p>
                        Private messages and calls with the people you know. Only you and the people you write to can read what you send.
                    </p>
                    <button type="button" className="btn primary" disabled={busy} onClick={onSetup}>
                        Set up Chat
                    </button>
                </Screen>
            );
        case "locked":
            return (
                <Screen id="locked" icon={<Lock />} title="Unlock your vault to read your messages">
                    <p>
                        Your messages are sealed with a chat key that is kept in your files, locked by your vault. The vault of <Account name={user} /> is locked in
                        this browser, so Chat cannot open the key.
                    </p>
                    <p>Unlock it with your passkey: open the account menu of the network's bar and sign in again as this account. Then come back here.</p>
                    <button type="button" className="btn primary" disabled={busy} onClick={onRetry}>
                        <RefreshCw aria-hidden /> Try again
                    </button>
                </Screen>
            );
        case "grant":
            return (
                <Screen id="grant" icon={<KeyRound />} title="Chat needs a place for your chat key">
                    <p>Your chat key is kept sealed in your own files, so that every device with your passkey has the same one. Files asks you once:</p>
                    <p className="quote">{identity.grant.sentence}</p>
                    {/* (On a page of its own the answer is given on Files' page: one button goes there. In the dock Files' question was shown over this page and put off: asking again shows it again.) */}
                    {identity.grant.hop ? (
                        <>
                            <button type="button" className="btn primary" disabled={busy} onClick={() => onProceed(identity.grant.hop)}>
                                Continue in Files
                            </button>
                            <button type="button" className="btn" disabled={busy} onClick={onRetry}>
                                <RefreshCw aria-hidden /> Try again
                            </button>
                        </>
                    ) : (
                        <button type="button" className="btn primary" disabled={busy} onClick={onRetry}>
                            <RefreshCw aria-hidden /> Ask me again
                        </button>
                    )}
                </Screen>
            );
        case "mismatch":
            if (identity.lost)
                return (
                    <Screen id="lost" icon={<KeyRound />} title="Your account's chat key is not in your files">
                        <p>
                            The network has a chat key for <Account name={user} />, but the sealed key it was made from is not in your files: it is on another device,
                            or it is lost. Chat makes no new key by itself.
                        </p>
                        <p>
                            If you make a new key here, new messages will be sealed to it, your contacts will be told that your safety info changed, and messages
                            sealed to the old key cannot be opened on this device. Nothing is made or published unless you press the button.
                        </p>
                        <button type="button" className="btn primary" disabled={busy} onClick={onPublish}>
                            <KeyRound aria-hidden /> Make a new key and publish it as <Account name={user} />
                        </button>
                    </Screen>
                );
            return (
                <Screen id="mismatch" icon={<KeyRound />} title="This device's chat key is not the one published for your account">
                    <p>
                        The network has a chat key for <Account name={user} /> that is not the one this device holds. Another device may have set it. People who write
                        to you seal their messages to the published key, and this device cannot open those.
                    </p>
                    <p>
                        If you publish this device's key instead, new messages will be sealed to it, your contacts will be told that your safety info changed, and a
                        device that holds the other key will stop receiving. Nothing is published unless you press the button.
                    </p>
                    <button type="button" className="btn primary" disabled={busy} onClick={onPublish}>
                        <KeyRound aria-hidden /> Publish this device's key as <Account name={user} />
                    </button>
                </Screen>
            );
        case "error":
            return (
                <Screen id="error" icon={<KeyRound />} title="Chat could not start">
                    <p role="alert">{identity.text}</p>
                    <button type="button" className="btn primary" disabled={busy} onClick={onRetry}>
                        <RefreshCw aria-hidden /> Try again
                    </button>
                </Screen>
            );
    }
};
