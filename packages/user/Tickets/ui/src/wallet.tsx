import {
    Check,
    ChevronRight,
    MapPin,
    QrCode,
    Send,
    Tag,
    TicketCheck,
    WifiOff,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { Poster } from "./art";
import {
    type PassSnapshot,
    type Saved,
    framed,
    home,
    homeOrigin,
    register,
    samePass,
    syncPass,
} from "./lib/home";
import {
    type Desk,
    type EventInfo,
    type Quote,
    type Ticket,
    format,
    now,
    when,
} from "./lib/plugin";
import { useSession, why } from "./lib/session";
import { Prices, payment } from "./organize";

export function Prepare({
    enabled,
    set,
}: {
    enabled: boolean;
    set: (v: boolean) => void;
}) {
    return framed() ? (
        <label className="option">
            <input
                type="checkbox"
                checked={enabled}
                onChange={(ev) => set(ev.target.checked)}
            />
            Save for offline entry on this device
        </label>
    ) : (
        <small>
            For offline entry,{" "}
            <a href={homeOrigin() + "/@tickets/"}>
                open Tickets in Psibase Home
            </a>{" "}
            on your phone.
        </small>
    );
}
function Owned({
    t,
    e,
    listing,
}: {
    t: Ticket;
    e: EventInfo;
    listing?: Desk["listings"][number];
}) {
    const { desk, plugin, run, block, pending } = useSession();
    const [pane, choose] = useState("");
    const [moving, move] = useState<bigint>();
    const [to, send] = useState("");
    const [prices, price] = useState<Quote[]>([]);
    const [prepare, toggle] = useState(framed);
    const [local, set] = useState<{
        revision: bigint;
        state: Saved;
        error?: string;
    }>();
    const id = t.id,
        incoming = t.owner !== desk.me;
    const last = useRef<PassSnapshot | undefined>(undefined);
    const state = local?.revision === t.revision ? local.state : undefined;
    const ended = now() >= e.ends;
    useEffect(() => {
        if (incoming || !framed()) {
            last.current = undefined;
            return;
        }
        if (pending || !block) return;
        const pass = { ticket: t, event: e, block };
        if (last.current && samePass(last.current, pass)) return;
        last.current = pass;
        const work = async () => {
            if (t.used || t.offered) {
                await home(t.used ? "remove" : "suspend", {
                    nftId: t.id,
                    block,
                });
                return;
            }
            const state = await syncPass(t, e, block);
            if (last.current === pass) set({ revision: t.revision, state });
        };
        void work().catch((err) => {
            if (last.current === pass) {
                last.current = undefined;
                set({ revision: t.revision, state: "none", error: why(err) });
            }
        });
    }, [block, t, e, incoming, pending]);
    function bind() {
        run(async () => {
            if (state === "other" && moving !== t.revision) {
                move(t.revision);
                return;
            }
            move(undefined);
            const key = await register(id, true);
            await plugin.call("bind", {
                id,
                revision: String(t.revision),
                key,
            });
        });
    }
    const save = () =>
        run(async () => {
            const ready = await syncPass(t, e, block, true);
            set({ revision: t.revision, state: ready });
            if (ready !== "ready" && ready !== "online")
                throw new Error("Check this device’s admission key.");
            await home("show", { nftId: id });
        });
    return (
        <article className="card ticket">
            <Poster event={e} />
            <section className="stack">
                <div className="row meta">
                    <span>Ticket № {String(t.serial).padStart(3, "0")}</span>
                    <span>NFT #{id}</span>
                </div>
                <h2>
                    <a href={"#event/" + e.id}>
                        {e.title}
                        <ChevronRight />
                    </a>
                </h2>
                <strong>{when(e)}</strong>
                <p className="icon">
                    <MapPin />
                    {e.venue}
                </p>
            </section>
            <section className="stack tear">
                {t.used ? (
                    <strong className="status">
                        <TicketCheck />
                        Checked in · {new Date(t.used * 1000).toLocaleString()}
                    </strong>
                ) : incoming ? (
                    <>
                        <strong>Gift from @{t.owner}</strong>
                        <Prepare enabled={prepare} set={toggle} />
                        <button
                            onClick={() =>
                                run(
                                    async () =>
                                        plugin.call("accept", {
                                            id,
                                            key: await register(id, prepare),
                                        }),
                                    "Ticket accepted.",
                                )
                            }
                        >
                            Accept ticket
                        </button>
                    </>
                ) : t.offered ? (
                    <>
                        <strong>
                            {listing
                                ? "Listed for " +
                                  listing.prices.map(format).join(" or ")
                                : "Offered to @" + t.offered}
                        </strong>
                        <small>
                            Entry is paused until you withdraw the offer.
                        </small>
                        <button
                            className="alt"
                            onClick={() =>
                                run(
                                    () => plugin.call("withdraw", { id }),
                                    "Offer withdrawn.",
                                )
                            }
                        >
                            Withdraw offer
                        </button>
                    </>
                ) : ended ? (
                    <strong>Event ended</strong>
                ) : (
                    <>
                        {!framed() ? (
                            <Prepare enabled={false} set={toggle} />
                        ) : (
                            <>
                                {state === "ready" ? (
                                    <small className="status">
                                        <WifiOff />
                                        Ready offline
                                    </small>
                                ) : state === "online" ? (
                                    <small>
                                        Saved here. Reopen Psibase Home to check
                                        offline access.
                                    </small>
                                ) : state === "other" ? (
                                    <small>
                                        {moving === t.revision
                                            ? "This will disable the entry code on your other device."
                                            : "Another device holds the entry key."}
                                    </small>
                                ) : state === "none" ? (
                                    <small>
                                        {local?.error ||
                                            "Save this ticket in Home before you go offline."}
                                    </small>
                                ) : null}
                                <button
                                    disabled={!state || pending}
                                    onClick={
                                        state === "ready" ||
                                        state === "online" ||
                                        state === "locked"
                                            ? save
                                            : bind
                                    }
                                >
                                    <QrCode />
                                    {state === "ready" || state === "online"
                                        ? "Show entry code"
                                        : state === "locked"
                                          ? "Unlock and save"
                                          : state === "other"
                                            ? moving === t.revision
                                                ? "Confirm move"
                                                : "Move to this device"
                                            : state
                                              ? "Prepare for offline entry"
                                              : "Checking device…"}
                                </button>
                                {state === "other" && moving === t.revision && (
                                    <button
                                        className="plain"
                                        onClick={() => move(undefined)}
                                    >
                                        Cancel
                                    </button>
                                )}
                            </>
                        )}
                        <div className="row split">
                            <button
                                className="alt"
                                aria-pressed={pane === "give"}
                                onClick={() =>
                                    choose(pane === "give" ? "" : "give")
                                }
                            >
                                <Send />
                                Transfer
                            </button>
                            <button
                                className="alt"
                                aria-pressed={pane === "sell"}
                                onClick={() =>
                                    choose(pane === "sell" ? "" : "sell")
                                }
                            >
                                <Tag />
                                Resell
                            </button>
                        </div>
                        {pane && (
                            <div className="stack">
                                <small>
                                    Offering pauses entry. A recipient with
                                    automatic acceptance takes ownership
                                    immediately.
                                </small>
                                {pane === "give" ? (
                                    <label>
                                        Recipient
                                        <input
                                            value={to}
                                            placeholder="@account"
                                            onChange={(ev) =>
                                                send(ev.target.value)
                                            }
                                        />
                                    </label>
                                ) : (
                                    <Prices prices={prices} set={price} />
                                )}
                                <button
                                    disabled={
                                        pane === "give"
                                            ? !to.trim()
                                            : !prices.length
                                    }
                                    onClick={() =>
                                        run(async () => {
                                            if (pane === "give")
                                                await plugin.call("send", {
                                                    id,
                                                    to: to
                                                        .trim()
                                                        .replace(/^@/, ""),
                                                });
                                            else
                                                await plugin.call("list", {
                                                    id,
                                                    prices: prices.map(payment),
                                                });
                                            choose("");
                                        }, "Offer sent.")
                                    }
                                >
                                    <Check />
                                    {pane === "give"
                                        ? "Offer ticket"
                                        : "List for resale"}
                                </button>
                            </div>
                        )}
                    </>
                )}
            </section>
        </article>
    );
}

// Mounted even from Explore. A confirmed purchase can arrive after the
// buyer navigates away. Home receives the exact confirmed ticket context.
export function Wallet({ active }: { active: boolean }) {
    const { desk, block, pending } = useSession();
    const events = new Map(desk.events.map((event) => [event.id, event]));
    const listings = new Map(
        desk.listings.map((listing) => [listing.id, listing]),
    );
    const ownership = useRef<{ ids: string; block: number } | undefined>(
        undefined,
    );
    // A missing row is a revocation only for a complete, confirmed first
    // page. If the page fills, preserve older passes until seen explicitly.
    useEffect(() => {
        if (!framed() || pending || !block) return;
        if (desk.tickets.length >= 64) {
            ownership.current = undefined;
            return;
        }
        const ids = desk.tickets
            .filter((t) => t.owner === desk.me)
            .map((t) => t.id);
        const next = { ids: ids.join(","), block };
        const previous = ownership.current;
        if (previous && previous.ids === next.ids && previous.block <= block)
            return;
        ownership.current = next;
        void home("reconcile", { ids, block }).catch(() => {
            if (ownership.current === next) ownership.current = undefined;
        });
    }, [desk, block, pending]);
    return (
        <div hidden={!active}>
            <h1>My tickets</h1>
            <p className="lead">
                In airplane mode, open <b>My Tickets</b> in Psibase Home.
            </p>
            {!desk.tickets.length ? (
                <div className="empty">
                    <TicketCheck />
                    <h2>No tickets yet</h2>
                    <p>Tickets you buy and gifts you receive appear here.</p>
                    <a className="button" href="#events">
                        Explore events
                    </a>
                </div>
            ) : (
                <div className="grid">
                    {desk.tickets
                        .slice()
                        .sort((a, b) => a.used - b.used || b.id - a.id)
                        .map((t) => {
                            const e = events.get(t.event);
                            return e ? (
                                <Owned
                                    key={t.id}
                                    t={t}
                                    e={e}
                                    listing={listings.get(t.id)}
                                />
                            ) : (
                                <p key={t.id}>
                                    Ticket #{t.id} · Load more events for
                                    details.
                                </p>
                            );
                        })}
                </div>
            )}
        </div>
    );
}
