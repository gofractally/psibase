// THE LIST: the conversations in the plugin's order (the newest first),
// and above them the REQUESTS: first messages from accounts that are
// neither contacts nor accepted. Of a request only the sender and the text
// are shown, never an attachment, until it is accepted. Each is a list of
// the plugin's own (`conversations`, `requests`: hooks/use-chat.tsx).
import { Clock, ShieldAlert } from "lucide-react";
import { useState } from "react";
import { Link, useNavigate, useParams } from "react-router-dom";

import { Account } from "@/components/account";
import { Drawn, NoRow } from "@/components/drawn";
import { Face, GroupFace } from "@/components/face";
import { HuddleMark } from "@/components/huddle";
import { type Conversations, useChat } from "@/hooks/use-chat";
import { sameAccount } from "@/lib/account";
import { listTime } from "@/lib/format";
import { type ConvLine, ms, why } from "@/plugin";

/**
 * Who a line is with: its title as ordinary words, and the account's own name in the account's style. A title that
 * IS the account is drawn once, as the account, by the name the line has for it. (Whether it is: by the account's
 * NUMBER. A title may be the `#` text of the number where `peer` is the account's spelling, and that is no name
 * somebody gave.)
 */
export const Title = ({ line }: { line: Pick<ConvLine, "group" | "peer" | "title"> }) =>
    !line.group && line.peer && (!line.title || sameAccount(line.title, line.peer)) ? (
        <Account name={line.peer} />
    ) : (
        <span className="title-words">{line.title}</span>
    );

const Row = ({ line, open }: { line: ConvLine; open: boolean }) => {
    const { me, person } = useChat();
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
                            {me(line.last_from) ? "You: " : line.group && line.last_from ? (
                                <>
                                    <Account name={line.last_from} />
                                    {": "}
                                </>
                            ) : null}
                            {line.last_text}
                        </span>
                        {line.huddle && <HuddleMark huddle={line.huddle} />}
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
                    {!line.group && line.peer && line.title && !sameAccount(line.title, line.peer) && <Account name={line.peer} />}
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

export const ConversationList = ({ list }: { list: Conversations }) => {
    const { conv } = useParams();
    const { requests, lines } = list;
    return (
        <div className="list" data-testid="list">
            {list.error && (
                <p role="alert" className="error pad">
                    {list.error}{" "}
                    <button type="button" className="btn" onClick={list.again}>
                        Try again
                    </button>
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
                            <Drawn key={line.conv} of={line} instead={<NoRow words="This request cannot be shown." />}>
                                <Request line={line} />
                            </Drawn>
                        ))}
                    </ul>
                </section>
            )}
            <ul data-testid="conversations">
                {lines.map((line) => (
                    <Drawn key={line.conv} of={line} instead={<NoRow words="This conversation cannot be shown." />}>
                        <Row line={line} open={line.conv === conv} />
                    </Drawn>
                ))}
            </ul>
            {!list.loading && !list.error && lines.length + requests.length === 0 && (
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
