// ONE WAY A TOKEN IS SHOWN, wherever the page shows one. SHORT, nearly everywhere: its coin and its short name (the
// person's own label; else the name the market's maker gave it there; else its issuer's name, or its handle: `view.ts`
// `tokenShown`). FULL, once on a page (the market's strip) and where a token is picked from a list: its coin, its name,
// and THE HANDLE WRITTEN WHOLE. A short name too long for its place is cut with "…": it never makes its place wider
// and never takes a second line (History alone writes every name whole: ex.css). The whole of it, with the handle,
// shows under the pointer (the title) and at a press on the token. THE COIN TURNS OVER to its issuer's picture: under
// the pointer, and at that same press. (On touch a token is pressed over at least 44 px each way: the style sheet.)
//
// (The turning coin is the page's own here: the wallet's is not in this tree. It stands behind `Coin`, so that the
// wallet's takes its place in one file.)
import { type CSSProperties, Fragment, type MouseEvent, type ReactNode, useEffect, useRef, useState } from "react";

import type { Market, TokenInfo } from "../hooks";
import { type Within, feeMark, labelOf, tokenShown, usePage } from "../view";

const disc = (letter: string, hue: number, back?: boolean) => (
    // (the letter is drawn by the style sheet: it is no part of what the page says in words)
    <i className={back ? "face back" : "face"} data-l={letter} style={{ "--hue": hue } as CSSProperties} />
);

/**
 * The coin: the token's picture, and without one a lettered disc. On its other side its issuer's picture (without one,
 * the issuer's letter on a block). A pool's shares: the two tokens of the pool, half a coin each, with no other side.
 */
export function Coin({ t, depth = 0 }: { t: TokenInfo; depth?: number }) {
    const { markets } = usePage(), s = tokenShown(t, markets); // prettier-ignore
    if (s.halves && depth < 3) return <i className="coin two" aria-hidden="true"><Coin t={s.halves[0]} depth={depth + 1} /><Coin t={s.halves[1]} depth={depth + 1} /></i>; // prettier-ignore
    const front = s.coin ? <img className="face" src={s.coin} alt="" /> : disc(s.letter, s.hue);
    // (half of a pool's coin does not turn; nor does a coin of which no issuer is known)
    if (depth > 0 || (!s.back && !s.backLetter)) return <i className="coin" aria-hidden="true">{front}</i>; // prettier-ignore
    return (
        <i className="coin turns" aria-hidden="true">
            <i className="faces">{front}{s.back ? <img className="face back" src={s.back} alt="" /> : disc(s.backLetter ?? "", s.hue, true)}</i>
        </i>
    ); // prettier-ignore
}

/** A handle of more characters than this may break after its dots, hyphens, pluses and strokes; a shorter one stays whole. */
const WHOLE = 20;
/** The fewest characters that may stand alone at a handle's end: "…2027-a" goes to the next line together, never "a" by itself. */
const TAIL = 4;
/** The pieces a long handle may break between. */
const pieces = (text: string): string[] => {
    const parts = text.split(/(?<=[.+/-])/);
    while (parts.length > 1 && parts[parts.length - 1].length < TAIL) parts.splice(-2, 2, parts[parts.length - 2] + parts[parts.length - 1]);
    return parts;
};
/** A handle as it is written, whole, with the places a long one may break at. (Of two lines, the two are evened out: the style sheet.) */
const Handle = ({ text, alone }: { text: string; alone?: boolean }) => (
    <span className={alone ? "hd alone" : "hd"}>{text.length <= WHOLE ? text : pieces(text).map((part, i) => <Fragment key={i}>{i > 0 && <wbr />}{part}</Fragment>)}</span>
); // prettier-ignore

/** The most letters of a name that is short: where names give way to make room (the style sheets), such a name does not. */
const SHORT = 5;
/** The most letters of a name that stays on ONE line where names are written whole (ex.css, History): only a longer one, a person's own label of several words, may go onto more lines there, at its spaces. */
const ONE_LINE = 14;
/** What a press on a token is not: a press on the control the token stands in. */
const CONTROL = "button,a,label,summary,[role=option]";

/**
 * A token. `m`: the market it is shown in (its maker's short names). `full`: with its handle written whole.
 * A press on a token that stands in no control turns its coin over and shows the whole of it beside it, until the
 * next press anywhere, Escape, or the token moving from where it was (the page scrolled, the window resized).
 */
export function Tok({ t, m, full }: { t: TokenInfo; m?: Within | null; full?: boolean }) {
    const { markets } = usePage(), s = tokenShown(t, markets, m), ref = useRef<HTMLSpanElement>(null), was = useRef({ x: 0, y: 0 }); // prettier-ignore
    const [at, setAt] = useState<CSSProperties | null>(null);
    useEffect(() => {
        if (!at) return;
        const shut = () => setAt(null);
        const press = (e: Event) => void ((e.target instanceof Node && ref.current?.contains(e.target)) || shut());
        const key = (e: KeyboardEvent) => void (e.key === "Escape" && shut());
        // (The whole of it stands where the token was at the press: once the token is somewhere else, it goes. A scroll
        // that ended before the press may still be told afterwards: the token has not moved by it.)
        const moved = () => {
            const r = ref.current?.getBoundingClientRect();
            if (!r || Math.abs(r.left - was.current.x) > 1 || Math.abs(r.top - was.current.y) > 1) shut();
        };
        document.addEventListener("pointerdown", press, true);
        document.addEventListener("keydown", key);
        window.addEventListener("scroll", moved, true);
        window.addEventListener("resize", moved);
        return () => {
            document.removeEventListener("pointerdown", press, true);
            document.removeEventListener("keydown", key);
            window.removeEventListener("scroll", moved, true);
            window.removeEventListener("resize", moved);
        };
    }, [at]);
    const press = (e: MouseEvent<HTMLSpanElement>) => {
        if (e.currentTarget.closest(CONTROL)) return;
        const r = e.currentTarget.getBoundingClientRect(), right = r.left > window.innerWidth / 2; // prettier-ignore
        was.current = { x: r.left, y: r.top };
        setAt(at ? null : { top: r.bottom + 4, ...(right ? { right: Math.max(8, window.innerWidth - r.right) } : { left: Math.max(8, r.left) }) });
    };
    // (the pool's fee after the name of shares that are one of two such: a piece of its own, which a name cut short does not take with it)
    const label = labelOf(s), mark = s.mark && <span className="fee"> {s.mark}</span>; // prettier-ignore
    const whole = label === s.handle ? s.handle : `${label} · ${s.handle}`;
    return (
        <span ref={ref} className={"tok" + (full ? " full" : "") + (at ? " turned" : "")} data-tok={t.id} title={full ? undefined : whole} onClick={press}>
            <Coin t={t} />
            {full ? <span className="nh">{label !== s.handle && <span className="nm">{label}</span>}<Handle text={s.handle} alone={label === s.handle} /></span> : <><span className={s.name.length <= SHORT ? "nm short" : s.name.length > ONE_LINE ? "nm long" : "nm"}>{s.name}</span>{mark}</>}
            {at && !full && <span className="whole" role="tooltip" style={at}>{label !== s.handle && <b>{label}</b>}<Handle text={s.handle} /></span>}
        </span>
    ); // prettier-ignore
}

/** An amount with the token it is of, where a line holds more than one: the two stay on one line, and the line breaks between such pairs. */
export const Of = ({ children }: { children: ReactNode }) => <span className="of">{children}</span>;

/**
 * A market, named by its two tokens; and, where the page knows another market of the same two, by its fee after them
 * (`feeMark`: "BTC/USD 0.30%"). The fee stands after the two names, and under them where the two do not fit on one
 * line: the names are not cut short to make room for it. `plain`: the two tokens alone, where the fee stands beside
 * the market already (the strip's Fee, a row of the market menu).
 */
export function Pair({ m, full, plain }: { m: Market; full?: boolean; plain?: boolean }) {
    const { markets } = usePage(), fee = plain ? null : feeMark(m, markets); // prettier-ignore
    const pair = <span className={full ? "pair full" : "pair"}><Tok t={m.base} m={m} full={full} /><span className="sl">/</span><Tok t={m.quote} m={m} full={full} /></span>; // prettier-ignore
    return fee ? <span className="pair-fee">{pair}<span className="fee"> {fee}</span></span> : pair;
}
