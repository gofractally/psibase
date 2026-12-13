// A CONVERSATION'S SHEET: who is in it. For a group: its picture and its
// name (any member may change either; the conversation says who did), its
// members (any member may add, up to 32; ONLY THE
// ADMIN may remove another, so only the admin is shown the way to), and
// the way out. A group may have its maker as its only member: "Add
// people" is how it grows. Whoever is added sees what is written from
// then on, never what was written before.
import { ArrowLeft, LogOut, ShieldAlert, UserMinus, UserPlus } from "lucide-react";
import { useState } from "react";
import { Link, useNavigate, useParams } from "react-router-dom";

import { Account } from "@/components/account";
import { Face, GroupFace, GroupLetter, useGroupPicture } from "@/components/face";
import { PeoplePicker } from "@/components/people-picker";
import { PICTURE_SHOWN, PictureChooser } from "@/components/picture-chooser";
import { useChat, useInfo } from "@/hooks/use-chat";
import { GROUP_CAP } from "@/pages/new";
import { type Hex, isConv, toHex, why } from "@/plugin";

const Info = ({ conv }: { conv: Hex }) => {
    const { plugin, user } = useChat();
    const navigate = useNavigate();
    const { info, error: infoError, reload } = useInfo(conv);
    const [name, setName] = useState<string | null>(null);
    const [adding, setAdding] = useState<string[] | null>(null);
    const [leaving, setLeaving] = useState(false);
    const [error, setError] = useState("");
    const [busy, setBusy] = useState(false);
    const picture = useGroupPicture(conv, info?.picture);
    const act = (run: () => Promise<unknown>) => {
        setBusy(true);
        setError("");
        return run()
            .then(reload, (e) => setError(why(e)))
            .finally(() => setBusy(false));
    };
    if (!info)
        return (
            <div className="sheet" data-testid="info">
                {infoError ? (
                    <p role="alert" className="error pad">
                        {infoError}
                    </p>
                ) : (
                    <p className="muted pad">…</p>
                )}
            </div>
        );
    const admin = info.group && !info.left && info.admin === user;
    const room = GROUP_CAP - info.members.length;
    return (
        <div className="sheet" data-testid="info">
            <header className="conv-head">
                <Link to={`/c/${conv}`} className="icon-btn" aria-label="Back to the conversation" data-testid="info-back">
                    <ArrowLeft aria-hidden />
                </Link>
                <h1>{info.group ? "Group info" : "Conversation info"}</h1>
            </header>
            {error && (
                <p role="alert" className="error pad" data-testid="info-error">
                    {error}
                </p>
            )}
            {info.safety_changed && (
                <div className="banner warn" role="status">
                    <ShieldAlert aria-hidden />
                    <span>Somebody here published a new chat key. The conversation says who; acknowledge it there.</span>
                </div>
            )}
            {info.group &&
                (info.request || info.left ? (
                    <div className="picture-chooser">
                        <GroupFace id={conv} title={info.title} size={PICTURE_SHOWN} picture={info.picture} />
                    </div>
                ) : (
                    <PictureChooser
                        shown={picture}
                        placeholder={<GroupLetter id={conv} title={info.title} size={PICTURE_SHOWN} />}
                        busy={busy}
                        onPick={(picked) => act(() => plugin.call("set_group_picture", { conv, bytes: toHex(picked.bytes), mime: picked.mime }))}
                        onRemove={() => void act(() => plugin.call("remove_group_picture", { conv }))}
                    />
                ))}
            {info.group && (
                <form
                    className="form"
                    onSubmit={(e) => {
                        e.preventDefault();
                        const to = (name ?? info.title).trim();
                        if (to && to !== info.title) void act(() => plugin.call("rename_group", { conv, name: to })).then(() => setName(null));
                    }}
                >
                    <label>
                        <span>Name</span>
                        <input data-testid="group-name" value={name ?? info.title} maxLength={64} onChange={(e) => setName(e.target.value)} />
                    </label>
                    {name !== null && name.trim() !== info.title && (
                        <button type="submit" className="btn primary" data-testid="group-rename" disabled={busy || !name.trim()}>
                            Rename
                        </button>
                    )}
                </form>
            )}
            <h2 className="section">
                {info.group ? "Members" : "People"} <span className="count">{info.members.length}</span>
            </h2>
            <ul className="people" data-testid="members">
                {info.members.map((member) => {
                    const words = member.nickname || member.name;
                    return (
                        <li key={member.account} className="person" data-testid="member" data-member={member.account}>
                            <Face account={member.account} avatar={member.avatar} size={40} online={member.online} />
                            <span className="person-names">
                                {words && <span className="person-name">{words}</span>}
                                <Account name={member.account} />
                                <small className="muted">
                                    {[member.account === user ? "you" : "", info.admin === member.account ? "admin" : ""].filter(Boolean).join(" · ")}
                                </small>
                            </span>
                            {admin && member.account !== user && (
                                <button type="button" className="btn" data-testid="member-remove" disabled={busy} onClick={() => void act(() => plugin.call("remove_members", { conv, members: [member.account] }))}>
                                    <UserMinus aria-hidden /> Remove
                                </button>
                            )}
                        </li>
                    );
                })}
            </ul>
            {info.group && !info.request && !info.left && (
                <div className="form">
                    {info.members.length === 1 && (
                        <p className="muted small" data-testid="group-alone">
                            Only you are in this group. What you write here is kept on this device and sent to nobody.
                        </p>
                    )}
                    {adding === null ? (
                        <button type="button" className="btn" data-testid="members-add" disabled={room <= 0} onClick={() => setAdding([])}>
                            <UserPlus aria-hidden /> Add people
                        </button>
                    ) : (
                        <>
                            <p className="muted small" data-testid="members-add-note">
                                {room - adding.length} more can join ({GROUP_CAP} at most). People you add see what is written after they join, not what was written before.
                            </p>
                            <PeoplePicker
                                label="Add people"
                                chosen={adding}
                                exclude={info.members.map((m) => m.account)}
                                full={adding.length >= room}
                                onPick={(person) => setAdding(adding.includes(person.account) ? adding.filter((a) => a !== person.account) : [...adding, person.account])}
                            />
                            <span className="acts">
                                <button type="button" className="btn primary" data-testid="members-add-done" disabled={busy || adding.length === 0} onClick={() => void act(() => plugin.call("add_members", { conv, members: adding })).then(() => setAdding(null))}>
                                    Add {adding.length || ""}
                                </button>
                                <button type="button" className="btn" onClick={() => setAdding(null)}>
                                    Cancel
                                </button>
                            </span>
                        </>
                    )}
                    {leaving ? (
                        <span className="acts">
                            <button
                                type="button"
                                className="btn danger"
                                data-testid="group-leave-sure"
                                disabled={busy}
                                onClick={() => {
                                    setBusy(true);
                                    plugin.call("leave_group", { conv }).then(
                                        () => navigate("/"),
                                        (e) => (setError(why(e)), setBusy(false)),
                                    );
                                }}
                            >
                                Leave “{info.title}”
                            </button>
                            <button type="button" className="btn" onClick={() => setLeaving(false)}>
                                Stay
                            </button>
                        </span>
                    ) : (
                        <button type="button" className="btn" data-testid="group-leave" onClick={() => setLeaving(true)}>
                            <LogOut aria-hidden /> Leave group
                        </button>
                    )}
                </div>
            )}
        </div>
    );
};

export const InfoPage = () => {
    const { conv } = useParams();
    if (!isConv(conv)) return <p className="muted pad">There is no such conversation.</p>;
    return <Info key={conv} conv={conv} />;
};
