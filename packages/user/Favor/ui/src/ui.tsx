// The small parts every screen uses: a person's face and name, a figure, a
// sheet, a switch. Nothing here asks anything of the plugin.
import { type ReactNode, useEffect, useRef, useState } from "react";

import { identicon } from "./identicon";
import type { Person } from "./plugin";
import type { Tie } from "./record";
import { figuresOf, pictureUrl } from "./words";

/** When this page loaded: see the picture's address, below. */
const LOADED = Date.now().toString(36);

export const Identicon = ({ account, size }: { account: string; size: number }) => {
    const { hue, cells } = identicon(account);
    return (
        <svg viewBox="0 0 7 7" width={size} height={size} aria-hidden data-testid="identicon" className="face">
            <rect width="7" height="7" rx="1.5" fill="#27272a" />
            {cells.map(([x, y]) => (
                <rect key={`${x}.${y}`} x={x} y={y} width="1.02" height="1.02" fill={`hsl(${hue} 65% 62%)`} />
            ))}
        </svg>
    );
};

/**
 * A person's face: the picture their Profile has (a path of the profiles app's site, as Favor's plugin had it from
 * Profiles' plugin; asked for through this page's own host, `/proxy/profiles/...`, because a page may not ask
 * another app's host), and where there is none, or it does not load, the identicon every app draws for the name.
 *
 * `?v=<when this page loaded>`: the picture is served with an ETag and `no-cache`; a node whose proxy does not pass
 * a 304 through answers 502 the second time (packages/user/Forum/ui/src/components/people.tsx has the story). An
 * address the browser has no copy of is asked for plainly.
 */
export const Face = ({ account, person, size }: { account: string; person?: Person; size: number }) => {
    const [broken, setBroken] = useState("");
    const avatar = person?.avatar ?? "";
    if (!avatar || broken === avatar) return <Identicon account={account} size={size} />;
    return (
        <img
            src={`${pictureUrl(avatar)}${avatar.startsWith("/") ? `?v=${LOADED}` : ""}`}
            alt=""
            width={size}
            height={size}
            data-testid="picture"
            referrerPolicy="no-referrer"
            onError={() => setBroken(avatar)}
            style={{ width: size, height: size }}
            className="face"
        />
    );
};

/** The display name (if Profiles gave one) over the account's name; the account's name alone otherwise. */
export const Who = ({ account, person }: { account: string; person?: Person }) =>
    person?.display_name ? (
        <span className="who">
            <b data-testid="display-name">{person.display_name}</b>
            <span className="dim">@{account}</span>
        </span>
    ) : (
        <span className="who">
            <b>@{account}</b>
        </span>
    );

/** A tie's six figures. `big`: a person's own page. */
export const Figures = ({ tie, big = false }: { tie: Tie; big?: boolean }) => (
    <dl className={big ? "figures big" : "figures"}>
        {figuresOf(tie).map(({ key, label, value }) => (
            <div key={key}>
                <dt>{label}</dt>
                <dd data-figure={key}>{value}</dd>
            </div>
        ))}
    </dl>
);

/**
 * A sheet over the page: from the bottom on a phone, in the middle of a wide window. Escape and the backdrop close
 * it (not while something is being sent: `busy`).
 */
export const Sheet = ({ title, onClose, busy = false, testid, children }: { title: string; onClose: () => void; busy?: boolean; testid?: string; children: ReactNode }) => {
    const box = useRef<HTMLDivElement>(null);
    useEffect(() => {
        const key = (event: KeyboardEvent) => {
            if (event.key === "Escape" && !busy) onClose();
        };
        window.addEventListener("keydown", key);
        // The keyboard goes to the sheet's first field where the page has it (the dock gives it to the app in front).
        if (document.hasFocus()) box.current?.querySelector<HTMLElement>("input:not([readonly]), select, textarea")?.focus({ preventScroll: true });
        return () => window.removeEventListener("keydown", key);
    }, [busy, onClose]);
    return (
        <div className="veil" onMouseDown={(event) => event.target === event.currentTarget && !busy && onClose()}>
            <div className="sheet" role="dialog" aria-modal="true" aria-label={title} data-testid={testid ?? "sheet"} ref={box}>
                <div className="sheet-head">
                    <h2>{title}</h2>
                    <button type="button" className="btn plain" onClick={onClose} disabled={busy} data-testid="sheet-close">
                        Close
                    </button>
                </div>
                {children}
            </div>
        </div>
    );
};

/** A switch with its words: the whole row is the control. */
export const Switch = ({ on, onChange, label, hint, disabled, testid }: { on: boolean; onChange: (on: boolean) => void; label: string; hint?: string; disabled?: boolean; testid?: string }) => (
    <button type="button" role="switch" aria-checked={on} className="switch" disabled={disabled} onClick={() => onChange(!on)} data-testid={testid}>
        <span>
            <span className="switch-label">{label}</span>
            {hint && <small>{hint}</small>}
        </span>
        <span className="knob" aria-hidden />
    </button>
);

export const Field = ({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) => (
    <label className="field">
        <span className="field-label">{label}</span>
        {children}
        {hint && <small>{hint}</small>}
    </label>
);

const icon = (path: ReactNode) => (
    <svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" aria-hidden>
        {path}
    </svg>
);
export const ICONS = {
    people: icon(
        <>
            <circle cx="9" cy="8" r="3.5" />
            <path d="M2.5 20c.6-3.6 3.2-5.5 6.5-5.5s5.9 1.9 6.5 5.5" />
            <circle cx="17.5" cy="9" r="2.5" />
            <path d="M17 14.5c2.4.2 4 1.7 4.5 4.5" />
        </>,
    ),
    history: icon(
        <>
            <circle cx="12" cy="12" r="9" />
            <path d="M12 7v5l3.5 2" />
        </>,
    ),
    requests: icon(
        <>
            <path d="M4 13v5a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-5" />
            <path d="M12 3v11" />
            <path d="m7.5 9.5 4.5 4.5 4.5-4.5" />
        </>,
    ),
    settings: icon(
        <>
            <path d="M4 7h10M18 7h2M4 17h2M10 17h10" />
            <circle cx="16" cy="7" r="2" />
            <circle cx="8" cy="17" r="2" />
        </>,
    ),
};
