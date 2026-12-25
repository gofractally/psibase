import {
    ArrowLeft,
    CalendarPlus,
    Plus,
    Trash2,
    UserPlus,
    X,
} from "lucide-react";
import { useMemo, useState } from "react";

import { rosterQuery } from "./generated/roster.pql";
import { tokenQuery } from "./generated/token.pql";
import { homeOrigin } from "./lib/home";
import { type EventInfo, type Quote, amount, format, when } from "./lib/plugin";
import { go, useLive, useSession, why } from "./lib/session";
import { Markdown } from "./markdown";

function TokenLine({ add }: { add: (q: Quote) => void }) {
    const { plugin } = useSession();
    const [id, setId] = useState("1");
    const [value, setValue] = useState("");
    const vars = useMemo(() => ({ id: Number(id) }), [id]);
    const { data, error } = useLive(plugin, tokenQuery, vars);
    const token = data?.token;
    let price = "",
        invalid = "";
    if (token && value)
        try {
            price = amount(value, token.precision);
        } catch (err) {
            invalid = why(err);
        }
    return (
        <>
            <div className="row inputs">
                <label>
                    Token ID
                    <input
                        inputMode="numeric"
                        value={id}
                        onChange={(e) => {
                            const v = e.target.value;
                            if (/^\d{0,10}$/.test(v) && Number(v) <= 4294967295)
                                setId(v);
                        }}
                        placeholder="1"
                    />
                </label>
                <label>
                    Price {token && "in " + (token.label || "#" + id)}
                    <input
                        inputMode="decimal"
                        maxLength={40}
                        placeholder="0.00"
                        value={value}
                        onChange={(e) => setValue(e.target.value)}
                    />
                </label>
                <button
                    type="button"
                    className="alt"
                    disabled={!id || !token || !price}
                    onClick={() => {
                        if (token) {
                            add({
                                ...token,
                                token: token.id,
                                amount: BigInt(price),
                            });
                            setValue("");
                        }
                    }}
                >
                    <Plus />
                    Add
                </button>
            </div>
            {(error || invalid || token === null) && (
                <small role="alert">
                    {error ||
                        invalid ||
                        "Choose a token that exists in Wallet."}
                </small>
            )}
        </>
    );
}
export function Prices({
    prices,
    set,
}: {
    prices: Quote[];
    set: (v: Quote[]) => void;
}) {
    return (
        <div className="stack prices">
            <strong>Accepted prices</strong>
            <small>
                Buyers pay one of these prices. Add each currency separately. In
                Wallet, open each token’s Details and settings and turn on “Take
                payments of this token in automatically”.
            </small>
            {prices.map((q) => (
                <div key={q.token} className="row chip">
                    <a
                        href={homeOrigin() + "/@tokens/token/" + q.token}
                        target="_blank"
                        rel="noopener noreferrer"
                    >
                        {format(q)} · Token #{q.token} ↗
                    </a>
                    <button
                        type="button"
                        className="plain"
                        aria-label={"Remove token " + q.token}
                        onClick={() =>
                            set(prices.filter((v) => v.token !== q.token))
                        }
                    >
                        <X />
                    </button>
                </div>
            ))}
            {prices.length < 8 && (
                <TokenLine
                    add={(q) =>
                        set([...prices.filter((v) => v.token !== q.token), q])
                    }
                />
            )}
        </div>
    );
}
export const payment = (q: Quote) => ({
    amount: String(q.amount),
    token: q.token,
});
const local = (t: number) => {
    const d = new Date(t);
    return new Date(t - d.getTimezoneOffset() * 60000)
        .toISOString()
        .slice(0, 16);
};
const instant = (s: string) => {
    const t = new Date(s).valueOf();
    if (!Number.isFinite(t) || t < 0 || t > 4294967295000 || local(t) !== s)
        throw new Error("Check the local time and date.");
    return t / 1000;
};
function Create() {
    const { run, plugin } = useSession();
    const [prices, set] = useState<Quote[]>([]);
    const [text, write] = useState("");
    const [preview, toggle] = useState(false);
    const zone = Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
    const bytes = new TextEncoder().encode(text).length;
    return (
        <div className="narrow">
            <Back />
            <h1>Create event</h1>
            <form
                className="panel stack"
                onSubmit={(e) => {
                    e.preventDefault();
                    const data = new FormData(e.currentTarget);
                    const field = (name: string) =>
                        String(data.get(name)).trim();
                    run(async () => {
                        const starts = instant(field("starts")),
                            ends = instant(field("ends")),
                            sale = instant(field("sale"));
                        if (
                            sale > starts ||
                            starts >= ends ||
                            ends <= Date.now() / 1000
                        )
                            throw new Error(
                                "Start sales by the time doors open. Entry must end after opening and in the future.",
                            );
                        await plugin.call("create", {
                            title: field("title"),
                            venue: field("venue"),
                            zone,
                            starts,
                            ends,
                            sale,
                            capacity: Number(field("capacity")),
                            prices: prices.map(payment),
                            brochure: text,
                        });
                        go("organize");
                    }, "Event published.");
                }}
            >
                <label>
                    Event name
                    <input
                        name="title"
                        maxLength={120}
                        required
                        placeholder="Give your event a name"
                    />
                </label>
                <label>
                    Venue and address
                    <input
                        name="venue"
                        maxLength={240}
                        required
                        placeholder="Where should guests meet?"
                    />
                </label>
                <small>
                    All times are in {zone}. Guests can check in during the
                    entry window.
                </small>
                <label>
                    Entry starts
                    <input name="starts" type="datetime-local" required />
                </label>
                <label>
                    Entry ends
                    <input name="ends" type="datetime-local" required />
                </label>
                <label>
                    On sale from
                    <input
                        name="sale"
                        type="datetime-local"
                        defaultValue={local(Date.now())}
                        required
                    />
                </label>
                <label>
                    Number of tickets
                    <input
                        name="capacity"
                        type="number"
                        min={1}
                        max={4294967295}
                        required
                        placeholder="100"
                    />
                </label>
                <Prices prices={prices} set={set} />
                <div className="row">
                    <strong>Event brochure</strong>
                    <button
                        className="plain"
                        type="button"
                        onClick={() => toggle(!preview)}
                    >
                        {preview ? "Edit" : "Preview"}
                    </button>
                </div>
                {preview ? (
                    <Markdown text={text || "No brochure yet."} />
                ) : (
                    <textarea
                        aria-label="Event brochure"
                        value={text}
                        rows={7}
                        placeholder={
                            "## What to expect\n\nAdd a description, schedule and other details in Markdown."
                        }
                        onChange={(e) => write(e.target.value)}
                    />
                )}
                <small>
                    {bytes.toLocaleString()} / 7,168 bytes · Supports headings,
                    lists, emphasis and HTTPS links.
                </small>
                <button disabled={!prices.length || bytes > 7168}>
                    <CalendarPlus />
                    Publish event
                </button>
            </form>
        </div>
    );
}
const Back = () => (
    <a className="back" href="#organize">
        <ArrowLeft />
        Your events
    </a>
);
function Roster({
    id,
    after,
    remove,
}: {
    id: bigint;
    after?: bigint;
    remove: (account: string) => void;
}) {
    const { plugin } = useSession();
    const vars = useMemo(() => ({ event: id, after }), [id, after]);
    const { data, error } = useLive(plugin, rosterQuery, vars);
    const [more, show] = useState(false);
    const rows = data?.roster ?? [];
    return (
        <>
            {error && <p role="alert">{error}</p>}
            {rows.map((u) => (
                <div className="row" key={u.account}>
                    @{u.account}
                    <button
                        className="plain"
                        aria-label={"Remove " + u.account}
                        onClick={() => remove(u.account)}
                    >
                        <Trash2 />
                        Remove
                    </button>
                </div>
            ))}
            {rows.length === 64 &&
                (more ? (
                    <Roster id={id} after={rows[63].number} remove={remove} />
                ) : (
                    <button className="alt" onClick={() => show(true)}>
                        More Ushers
                    </button>
                ))}
        </>
    );
}
function Manage({ event: e }: { event: EventInfo }) {
    const { desk, plugin, run } = useSession();
    const [name, set] = useState("");
    const assign = (account: string, active: boolean) =>
        run(
            async () => {
                await plugin.call("assign", {
                    event: String(e.id),
                    account,
                    active,
                });
                set("");
            },
            active ? "Usher appointed." : "Usher removed.",
        );
    return (
        <div className="narrow">
            <Back />
            <h1>{e.title}</h1>
            <p>
                {when(e)} · {e.venue}
            </p>
            <div className="metrics">
                {[
                    [e.capacity, "Capacity"],
                    [e.issued, "Issued"],
                    [
                        desk.stats.find((s) => s.event === e.id)?.admitted ?? 0,
                        "Checked in",
                    ],
                ].map(([v, l]) => (
                    <div key={l}>
                        <b>{v}</b>
                        {l}
                    </div>
                ))}
            </div>
            <div className="panel stack">
                <h2>Ushers</h2>
                <p>
                    Ushers can scan tickets for this event. Add yourself to work
                    the door.
                </p>
                <Roster id={e.id} remove={(name) => assign(name, false)} />
                <form
                    className="row inputs"
                    onSubmit={(ev) => {
                        ev.preventDefault();
                        assign(name.trim().replace(/^@/, ""), true);
                    }}
                >
                    <label>
                        Account
                        <input
                            value={name}
                            placeholder="@account"
                            required
                            onChange={(ev) => set(ev.target.value)}
                        />
                    </label>
                    <button>
                        <UserPlus />
                        Add Usher
                    </button>
                </form>
            </div>
            <a className="button alt" href={"#event/" + e.id}>
                View public event
            </a>
        </div>
    );
}
export function Organize({ route }: { route?: string }) {
    const { desk } = useSession();
    if (route === "new") return <Create />;
    const mine = desk.events.filter((e) => e.organizer === desk.me);
    const focus = mine.find((e) => String(e.id) === route);
    if (focus) return <Manage event={focus} />;
    return (
        <div className="narrow">
            <div className="row">
                <h1>Your events</h1>
                <a className="button" href="#organize/new">
                    <Plus />
                    Create
                </a>
            </div>
            {!mine.length && (
                <div className="empty">
                    <CalendarPlus />
                    <h2>Open your doors</h2>
                    <p>
                        Publish a brochure, price tickets in one or more tokens
                        and appoint Ushers.
                    </p>
                </div>
            )}
            {mine
                .slice()
                .reverse()
                .map((e) => (
                    <a
                        key={String(e.id)}
                        href={"#organize/" + e.id}
                        className="panel stack hover"
                    >
                        <h2>{e.title}</h2>
                        <p>{when(e)}</p>
                        <strong>
                            {e.issued} of {e.capacity} issued ·{" "}
                            {desk.stats.find((s) => s.event === e.id)
                                ?.admitted ?? 0}{" "}
                            checked in
                        </strong>
                        <progress max={e.capacity} value={e.issued} />
                    </a>
                ))}
        </div>
    );
}
