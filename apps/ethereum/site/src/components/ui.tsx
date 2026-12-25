// The few pieces every screen is drawn with. A name, an amount, an address
// and a hex value are each drawn in ONE place, here.
import { type ReactNode, useId, useState } from "react";
import { Link } from "react-router-dom";

import { addressText, hexOfBytes, hexText } from "@/lib/address";
import { etherText } from "@/lib/amount";
import { coinText } from "@/lib/coin-amount";
import type { EthCall } from "@/lib/plugin";
import { APP, quoted } from "@/lib/words";

/** An account, by its name with `@`: whole, never shortened. THE ONE PLACE a name is drawn. */
export const Account = ({ name }: { name: string }) => <span className="acct">@{name}</span>;

/** An amount of a coin (one of the bridge's, in its units; one on Ethereum, in its smallest part), written with the coin's own decimal places (none said: as it is). */
export const CoinAmount = ({ units, places }: { units: bigint; places: number | null }) => <span className="figure">{coinText(units, places)}</span>;

/** A coin of the wallet's list, as the plugin says it. */
export type Coin = { contract: string; symbol: string; name: string; decimals: number | null };

/** A coin in a line of words: ETH by this app's word; an ERC20 by what its contract calls itself, in quotes. */
export const coinLabel = (coin: Coin | undefined): string => (!coin ? "of a coin not on your list" : coin.contract === "" ? coin.symbol : quoted(coin.symbol));

/**
 * A coin's name where it is listed. ETH is this app's word. AN ERC20'S
 * SYMBOL AND NAME ARE WHAT ITS CONTRACT SAYS OF ITSELF: a stranger's
 * words, shown as data, in quotes, beside the contract's address, which
 * is what the coin IS. Any contract may say "USDT".
 */
export const CoinName = ({ coin }: { coin: Coin }) =>
    coin.contract === "" ? (
        <div className="nm">
            <b data-testid="coin-symbol">{coin.symbol}</b>
            <small>{coin.name}</small>
        </div>
    ) : (
        <div className="nm">
            <b data-testid="coin-symbol">{quoted(coin.symbol)}</b>
            <small data-testid="coin-name">
                calls itself {quoted(coin.name)}
                {coin.decimals === null ? ", and says no decimals" : ""}
            </small>
            <small>
                <Address digits={coin.contract} />
            </small>
        </div>
    );

/** A coin of the bridge's, as the plugin says it: `contract` is empty for ETH. */
export type BridgeCoin = { token: number; name: string | null; label: string; contract: Uint8Array; places: number; said: string | null };

/**
 * A coin of the bridge's where it is listed: its label as the plugin says
 * it (`eth`, `eth.usdt`; `eth.#N` until the token service names its token)
 * and, for a coin on Ethereum, its contract's address, which is what the
 * coin IS. WHAT THE CONTRACT CALLS ITSELF IS A STRANGER'S WORD: in quotes,
 * as the contract's own claim, never in the place of the name. `held`: it
 * is listed as a token held for the account.
 */
export const BridgeCoinName = ({ coin, held }: { coin: BridgeCoin; held?: boolean }) => (
    <div className="nm">
        <b data-testid="coin-label">{coin.label}</b>
        {held && <span className="chip">token</span>}
        {coin.contract.length === 0
            ? held && <small>Ether, held by the {APP} bridge</small>
            : (
                  <small data-testid="coin-contract">
                      <Address digits={hexOfBytes(coin.contract)} />
                      {coin.said !== null && <span data-testid="coin-said"> calls itself {quoted(coin.said)}.</span>}
                      {coin.name === null && <span data-testid="coin-unnamed"> Not named by the bridge.</span>}
                  </small>
              )}
    </div>
);

/** A link that opens a tab of its own: in Home's frame the page opens no window, and Home opens it on the press. */
export const OwnTab = ({ href, quiet, testId, children }: { href: string; quiet?: boolean; testId?: string; children: ReactNode }) => (
    <a className={quiet ? "b q" : "b"} href={href} target="_blank" rel="noopener noreferrer" data-testid={testId}>
        {children}
    </a>
);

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
