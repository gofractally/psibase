// THE LIST: the conversations in the plugin's order (the newest first),
// and above them the REQUESTS: first messages from accounts that are
// neither contacts nor accepted. Of a request only the sender and the text
// are shown, never an attachment, until it is accepted.
import { Clock, ShieldAlert } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { Link, useNavigate, useParams } from "react-router-dom";

import { Account } from "@/components/account";
import { Face, GroupFace } from "@/components/face";
import { type Conversations, useChat } from "@/hooks/use-chat";
import { listTime } from "@/lib/format";
import { type ConvLine, ms, why } from "@/plugin";

/** Who a line is with: its title as ordinary words, and the account's own name in the account's style. A title that IS the account's name is drawn once, as the account. */
export const Title = ({ line }: { line: Pick<ConvLine, "group" | "peer" | "title"> }) =>
    !line.group && line.peer && (line.title === line.peer || !line.title) ? (
        <Account name={line.peer} />
    ) : (
        <span className="title-words">{line.title}</span>
    );

const Row = ({ line, open }: { line: ConvLine; open: boolean }) => {
    const { user, person } = useChat();
    return (
        <li>
            <Link to={`/c/${line.conv}`} className="row" data-testid="conv-row" data-conv={line.conv} aria-current={open ? "page" : undefined}>
                {line.group || !line.peer ? <GroupFace id={line.conv} title={line.title} size={46} picture={line.picture} /> : <Face account={line.peer} avatar={person(line.peer)?.avatar} size={46} online={line.online} />}
                <span className="row-text">
                    <span className="row-top">
                        <span className="row-title">
                            <Title line={line} />
                        </span>
                        <time className="row-time">{listTime(ms(line.last_at_ms))}</time>
                    </span>
                    <span className="row-bottom">
                        <span className="row-last">
                            {line.last_from === user ? "You: " : line.group && line.last_from ? (
                                <>
                                    <Account name={line.last_from} />
                                    {": "}
                                </>
                            ) : null}
                            {line.last_text}
                        </span>
                        {line.safety_changed && <ShieldAlert className="warn-mark" role="img" aria-label="Safety info changed" />}
                        {line.waiting && (
                            <span className="hint" data-testid="waiting" title="Something you sent waits on this device: until they open Chat for the first time, or until they are online">
                                <Clock aria-hidden /> waiting
                            </span>
                        )}
                        {line.unread > 0 && (
                            <span className="unread" data-testid="unread" aria-label={`${line.unread} unread`}>
                                {line.unread > 99 ? "99+" : line.unread}
                            </span>
                        )}
                    </span>
                </span>
            </Link>
        </li>
    );
};

const Request = ({ line }: { line: ConvLine }) => {
    const { plugin } = useChat();
    const navigate = useNavigate();
    const [error, setError] = useState("");
    const [busy, setBusy] = useState(false);
    const act = (run: () => Promise<unknown>) => {
        setBusy(true);
        setError("");
        run()
            .catch((e) => setError(why(e)))
            .finally(() => setBusy(false));
    };
    return (
        <li className="request" data-testid="request-row" data-conv={line.conv}>
            <Link to={`/c/${line.conv}`} className="request-text">
                <span className="row-title">
                    <Title line={line} />
                    {!line.group && line.peer && line.title && line.title !== line.peer && <Account name={line.peer} />}
                </span>
                {/* (The text only. What is attached is neither shown nor asked for before the request is accepted.) */}
                <span className="row-last">{line.last_text}</span>
            </Link>
            <span className="request-acts">
                <button type="button" className="btn primary" disabled={busy} onClick={() => act(() => plugin.call("accept_request", { conv: line.conv }).then(() => navigate(`/c/${line.conv}`)))}>
                    Accept
                </button>
                <button type="button" className="btn" disabled={busy} onClick={() => act(() => plugin.call("decline_request", { conv: line.conv }))}>
                    Delete
                </button>
            </span>
            {error && (
                <p role="alert" className="error">
                    {error}
                </p>
            )}
        </li>
    );
};

export const REACH_TITLE = "Chat does not ring while it is closed";
/** Neither rung nor reached while closed. */
export const REACH_SAID =
    "While Chat is closed a call does not ring, nothing here tells you that somebody is writing to you, and what people send waits in your mailbox on the chain. To let Chat ring you, turn it on in Settings under “May ring you”. For messages only, turn it on under “May reach you when closed”.";
/** Reached while closed, not rung. */
export const RING_SAID = "Messages reach you while Chat is closed, but a call does not ring. To let Chat ring you, turn it on in Settings under “May ring you”.";

/** How often, and for how long, the dock is asked again after the person went to its Settings. */
const REACH_AGAIN_MS = 2000;
const REACH_AGAIN_TIMES = 90;

/**
 * NOT RUNG, NOT REACHED WHILE CLOSED, SAID PLAINLY. No app is until the person allows it in the dock's Settings
 * ("May ring you", which also lets it reach them; or "May reach you when closed" for messages alone). Chat asks the
 * dock what it may, and where it may not ring says so at the top of the list, with the way there. "Not now" puts the
 * notice away until the page is loaded again; Chat's own Settings say it for as long as it is so.
 */
export const useReach = (): { reached: boolean | undefined; rings: boolean | undefined; open: () => void } => {
    const { dockPort } = useChat();
    const [reached, setReached] = useState<boolean | undefined>(undefined);
    const [rings, setRings] = useState<boolean | undefined>(undefined);
    const [asking, setAsking] = useState(0);
    useEffect(() => {
        if (!dockPort) return;
        let live = true;
        const ask = () => {
            void dockPort.reachesClosed().then((is) => live && setReached(is), () => undefined);
            void dockPort.ringAllowed().then((is) => live && setRings(is), () => undefined);
        };
        ask();
        if (!asking) return () => void (live = false);
        // (The person is in the dock's Settings: the answer is asked again until it is yes, for three minutes.)
        let times = 0;
        const timer = setInterval(() => (++times > REACH_AGAIN_TIMES ? clearInterval(timer) : ask()), REACH_AGAIN_MS);
        return () => {
            live = false;
            clearInterval(timer);
        };
    }, [dockPort, asking]);
    const open = useCallback(() => {
        setAsking((n) => n + 1);
        dockPort?.settings();
    }, [dockPort]);
    return { reached: dockPort ? reached : undefined, rings: dockPort ? rings : undefined, open };
};

const ReachNotice = () => {
    const { reached, rings, open } = useReach();
    const [away, setAway] = useState(false);
    if (rings !== false || reached === undefined || away) return null;
    return (
        <section className="reach-notice" role="status" aria-label={REACH_TITLE} data-testid="reach-notice" data-reached={reached ? "1" : "0"}>
            <h2>{REACH_TITLE}</h2>
            <p>{reached ? RING_SAID : REACH_SAID}</p>
            <div className="reach-actions">
                <button type="button" className="btn primary" data-testid="reach-settings" onClick={open}>
                    Open Settings
                </button>
                <button type="button" className="btn" data-testid="reach-later" onClick={() => setAway(true)}>
                    Not now
                </button>
            </div>
        </section>
    );
};

export const ConversationList = ({ list }: { list: Conversations }) => {
    const { conv } = useParams();
    const requests = list.lines.filter((line) => line.request);
    const lines = list.lines.filter((line) => !line.request);
    return (
        <div className="list" data-testid="list">
            <ReachNotice />
            {list.error && (
                <p role="alert" className="error pad">
                    {list.error}
                </p>
            )}
            {requests.length > 0 && (
                <section aria-label="Requests" data-testid="requests">
                    <h2 className="section">
                        Requests <span className="count">{requests.length}</span>
                    </h2>
                    <p className="muted pad small">From people who are not in your contacts. They are not told whether you read this.</p>
                    <ul>
                        {requests.map((line) => (
                            <Request key={line.conv} line={line} />
                        ))}
                    </ul>
                </section>
            )}
            <ul data-testid="conversations">
                {lines.map((line) => (
                    <Row key={line.conv} line={line} open={line.conv === conv} />
                ))}
            </ul>
            {!list.loading && !list.error && list.lines.length === 0 && (
                <p className="muted pad" data-testid="list-empty">
                    No conversations yet. Start one with New message.
                </p>
            )}
            {list.hasMore && (
                <button type="button" className="btn wide" onClick={list.more}>
                    Earlier conversations
                </button>
            )}
        </div>
    );
};
