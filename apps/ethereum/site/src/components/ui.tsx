// The few pieces every screen is drawn with. A name, an amount, an address
// and a hex value are each drawn in ONE place, here.
import { type ReactNode, useId, useState } from "react";
import { Link } from "react-router-dom";

import { addressText, hexText } from "@/lib/address";
import { amountText, etherText } from "@/lib/amount";
import type { EthCall } from "@/lib/plugin";

/** An account, by its name with `@`: whole, never shortened. THE ONE PLACE a name is drawn. */
export const Account = ({ name }: { name: string }) => <span className="acct">@{name}</span>;

/** An amount of the bridge's token: the figure. */
export const Amount = ({ units }: { units: bigint }) => <span className="figure">{amountText(units)}</span>;

/** An Ethereum address: whole, with `0x`, in the checksum form. It wraps; it is never cut. */
export const Address = ({ digits }: { digits: string }) => <code className="hex">{addressText(digits)}</code>;

/** A hex value (a block's hash): whole, with `0x`. It wraps; it is never cut. */
export const Hex = ({ hex }: { hex: string }) => <code className="hex">{hexText(hex)}</code>;

/**
 * The "i" beside a heading: the fuller words, shown under the heading while
 * the mark is pointed at or has the keyboard, and a link to the part of
 * About that says it whole.
 */
export const Info = ({ to, label, children }: { to: string; label: string; children: ReactNode }) => {
    const id = useId();
    return (
        <Link className="i" to={to} aria-label={label} aria-describedby={id}>
            <span className="i-mark" aria-hidden="true">
                i
            </span>
            <span className="tip" role="tooltip" id={id}>
                {children}
            </span>
        </Link>
    );
};

/** A press that copies `text`; it says so until it is left or the text is another. */
export const Copy = ({ text, label = "Copy" }: { text: string; label?: string }) => {
    const [copied, setCopied] = useState<string>();
    const copy = () =>
        void navigator.clipboard.writeText(text).then(
            () => setCopied(text),
            // (The clipboard can be refused: the text stays there to be selected.)
            () => setCopied(undefined),
        );
    return (
        <button type="button" className="b q" onClick={copy} onBlur={() => setCopied(undefined)} aria-live="polite">
            {copied === text ? "Copied" : label}
        </button>
    );
};

/** A value a person takes elsewhere: its name, the value whole, and the press that copies it. */
export const Copyable = ({ label, text, testId }: { label: string; text: string; testId?: string }) => (
    <div className="copyable">
        <div>
            <small>{label}</small>
            <code className="hex" data-testid={testId}>
                {text}
            </code>
        </div>
        {/* ("Copy data", "Copy to"; a name written in capitals stays so: "Copy ETH to send".) */}
        <Copy text={text} label={`Copy ${label.replace(/^[A-Z](?=[a-z]|$)/, (first) => first.toLowerCase())}`} />
    </div>
);

/** Something that could not be had, in the words it was refused with, and the press that opens the query anew. */
export const Failed = ({ words, onRead }: { words: string; onRead: () => void }) => (
    <div className="note bad" role="alert" data-testid="failed">
        <span>{words}</span>
        <button type="button" className="b q" onClick={onRead}>
            Read again
        </button>
    </div>
);

/** The quiet mark of what nobody says a change of: it is as it was read, and a press reads it again. Nothing reads by itself. */
export const NotLive = ({ onRead }: { onRead: () => void }) => (
    <span className="notlive" data-testid="not-live">
        <span>not live</span>
        <button type="button" className="b q" onClick={onRead}>
            Read again
        </button>
    </span>
);

/** A transaction for the person's own Ethereum wallet, as the plugin says it: nothing here sends it. */
export const CallToSend = ({ call }: { call: EthCall }) => (
    <div className="call" data-testid="call">
        <p data-testid="call-text">{call.text}</p>
        <div className="kv">
            <span>Network</span>
            <b data-testid="call-network">Ethereum chain {`${call.chain_id}`}</b>
        </div>
        <Copyable label="To" text={addressText(call.to)} testId="call-to" />
        <Copyable label="ETH to send" text={etherText(call.value_wei)} testId="call-value" />
        <Copyable label="Data" text={hexText(call.data)} testId="call-data" />
    </div>
);
