// A CONVERSATION'S SHEET: who is in it. For a group, from the top: its
// picture (pressed to change it) and its title (edited in place), which any
// member may change and the conversation says who did; its members, each
// with what marks them ("You", "Admin"), and "Add people" as the row that
// opens the search (any member may add, up to 32; ONLY THE ADMIN may
// remove another, so only the admin is shown the way to); and, apart from
// everything else, the way out, which asks once more before it is taken.
// A group may have its maker as its only member: "Add people" is how it
// grows. Whoever is added sees what is written from then on, never what
// was written before.
//
// What it shows is the conversation's live query (hooks/use-chat.tsx
// `useInfo`): what a command changed is drawn when the plugin answers it,
// and so is what somebody else changed meanwhile.
//
// The parts are the new-group form's too (components/group-sheet.tsx), and
// every field is one of components/fields.tsx.
import { ArrowLeft, LogOut, ShieldAlert, UserMinus } from "lucide-react";
import { useState } from "react";
import { Link, useNavigate, useParams } from "react-router-dom";

import { GroupFace, GroupLetter, useGroupPicture } from "@/components/face";
import { AddRow, Card, GroupTop, PersonRow } from "@/components/group-sheet";
import { PeoplePicker } from "@/components/people-picker";
import { PICTURE_SHOWN, PictureChooser } from "@/components/picture-chooser";
import { useChat, useInfo } from "@/hooks/use-chat";
import { sameAccount } from "@/lib/account";
import { NO_SUCH } from "@/pages/conversation";
import { GROUP_CAP } from "@/pages/new";
import { type Hex, isConv, toHex, why } from "@/plugin";

const Info = ({ conv }: { conv: Hex }) => {
    const { plugin, me } = useChat();
    const navigate = useNavigate();
    const { info, missing, error: infoError } = useInfo(conv);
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
            .then(() => undefined)
            .catch((e) => setError(why(e)))
            .finally(() => setBusy(false));
    };
    if (!info) {
        const gone = missing ? NO_SUCH : infoError;
        return (
            <div className="sheet" data-testid="info">
                {gone ? (
                    <p role="alert" className="error pad">
                        {gone}
                    </p>
                ) : (
                    <p className="muted pad">…</p>
                )}
            </div>
        );
    }
    const mine = info.group && !info.request && !info.left;
    const admin = mine && me(info.admin);
    const room = GROUP_CAP - info.members.length;
    const renamed = name !== null && name.trim() !== info.title;
    const rename = () => {
        const to = (name ?? info.title).trim();
        if (to && to !== info.title && !busy) void act(() => plugin.call("rename_group", { conv, name: to })).then(() => setName(null));
    };
    const count = `${info.members.length} ${info.members.length === 1 ? "member" : "members"}`;
    return (
        <div className="sheet" data-testid="info">
            <header className="conv-head">
                <Link to={`/c/${conv}`} className="icon-btn" aria-label="Back to the conversation" data-testid="info-back">
                    <ArrowLeft aria-hidden />
                </Link>
                <h1>{info.group ? "Group info" : "Conversation info"}</h1>
            </header>
            <div className="sheet-body">
                {error && (
                    <p role="alert" className="error" data-testid="info-error">
                        {error}
                    </p>
                )}
                {info.safety_changed && (
                    <div className="banner warn" role="status">
                        <ShieldAlert aria-hidden />
                        <span>Somebody here published a new chat key. The conversation says who; acknowledge it there.</span>
                    </div>
                )}
                {info.group && (
                    <GroupTop
                        picture={
                            mine ? (
                                <PictureChooser
                                    shown={picture}
                                    placeholder={<GroupLetter id={conv} title={info.title} size={PICTURE_SHOWN} />}
                                    busy={busy}
                                    onPick={(picked) => act(() => plugin.call("set_group_picture", { conv, bytes: toHex(picked.bytes), mime: picked.mime }))}
                                    onRemove={() => void act(() => plugin.call("remove_group_picture", { conv }))}
                                />
                            ) : (
                                <div className="picture-chooser">
                                    <GroupFace id={conv} title={info.title} size={PICTURE_SHOWN} picture={info.picture} />
                                </div>
                            )
                        }
                        title={name ?? info.title}
                        onTitle={mine ? setName : undefined}
                        onEnter={rename}
                        under={<span data-testid="group-count">{count}</span>}
                    >
                        {renamed && (
                            <span className="acts centre">
                                <button type="button" className="btn primary" data-testid="group-rename" disabled={busy || !name.trim()} onClick={rename}>
                                    Save
                                </button>
                                <button type="button" className="btn" data-testid="group-rename-cancel" onClick={() => setName(null)}>
                                    Cancel
                                </button>
                            </span>
                        )}
                    </GroupTop>
                )}
                <Card heading={info.group ? "Members" : "People"} data-testid="members">
                    {info.members.map((member) => (
                        <PersonRow
                            key={member.account}
                            data-testid="member"
                            data-member={member.account}
                            account={member.account}
                            avatar={member.avatar}
                            online={member.online}
                            words={member.nickname || member.name}
                            marks={[me(member.account) ? "You" : "", info.admin !== null && sameAccount(info.admin, member.account) ? "Admin" : ""].filter(Boolean)}
                            action={
                                admin &&
                                !me(member.account) && (
                                    <button type="button" className="text-btn danger" data-testid="member-remove" disabled={busy} aria-label={`Remove @${member.account}`} onClick={() => void act(() => plugin.call("remove_members", { conv, members: [member.account] }))}>
                                        <UserMinus aria-hidden /> Remove
                                    </button>
                                )
                            }
                        />
                    ))}
                    {mine && adding === null && <AddRow testid="members-add" open={false} disabled={room <= 0} onPress={() => setAdding([])} />}
                </Card>
                {mine && info.members.length === 1 && adding === null && (
                    <p className="helper" data-testid="group-alone">
                        Only you are in this group. What you write here is kept on this device and sent to nobody.
                    </p>
                )}
                {mine && adding !== null && (
                    <section className="card-section" data-testid="members-adding">
                        <h2 className="section">Add people</h2>
                        <div className="card add-panel">
                            <PeoplePicker
                                chosen={adding}
                                exclude={info.members.map((m) => m.account)}
                                full={adding.length >= room}
                                onPick={(person) => setAdding(adding.includes(person.account) ? adding.filter((a) => a !== person.account) : [...adding, person.account])}
                                onDrop={(account) => setAdding(adding.filter((a) => a !== account))}
                            />
                            <span className="acts panel-acts">
                                <button type="button" className="btn primary" data-testid="members-add-done" disabled={busy || adding.length === 0} onClick={() => void act(() => plugin.call("add_members", { conv, members: adding })).then(() => setAdding(null))}>
                                    {adding.length > 1 ? `Add ${adding.length}` : "Add"}
                                </button>
                                <button type="button" className="btn" data-testid="members-add-cancel" onClick={() => setAdding(null)}>
                                    Cancel
                                </button>
                            </span>
                        </div>
                        <p className="helper" data-testid="members-add-note">
                            {room - adding.length} more can join. They see what is written after they join, not before.
                        </p>
                    </section>
                )}
                {mine && (
                    <section className="card-section leave">
                        {leaving ? (
                            <div className="card confirm" role="alertdialog" aria-label="Leave this group?" data-testid="group-leave-ask">
                                <p>
                                    <strong>Leave “{info.title}”?</strong>
                                </p>
                                <p className="muted">You get nothing more that is written here, and only a member can add you again.</p>
                                <span className="acts">
                                    <button
                                        type="button"
                                        className="btn danger solid"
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
                                        Leave group
                                    </button>
                                    <button type="button" className="btn" data-testid="group-leave-stay" onClick={() => setLeaving(false)}>
                                        Stay
                                    </button>
                                </span>
                            </div>
                        ) : (
                            <ul className="card">
                                <li>
                                    <button type="button" className="person row-danger" data-testid="group-leave" onClick={() => setLeaving(true)}>
                                        <LogOut aria-hidden /> Leave group
                                    </button>
                                </li>
                            </ul>
                        )}
                    </section>
                )}
            </div>
        </div>
    );
};

export const InfoPage = () => {
    const { conv } = useParams();
    if (!isConv(conv)) return <p className="muted pad">{NO_SUCH}</p>;
    return <Info key={conv} conv={conv} />;
};
