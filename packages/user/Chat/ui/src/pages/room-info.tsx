// A ROOM'S SHEET, from the top: what the room is (its picture, name, its
// handle, which is the control that copies the room's address, what it is
// for, how many are in it); for somebody in it, Mute; what those who keep
// the room may change, each part drawn ONLY for somebody who holds the
// right to it (`RoomInfo.rights`): the room itself ("Edit": `info`),
// whether members write (`info`), who the administrators are and what each
// may do (`admins`), who was removed (`remove`); who is in it, those who
// keep it first, with a search; and, apart from everything else, the way
// out, which asks once more before it is taken.
//
// What it shows are the room's live reads (../rooms.ts): what a switch or a
// button changed is drawn when the read says so, and so is what somebody
// else changed meanwhile. Every field is one of components/fields.tsx.
import { BellOff, Check, ChevronDown, ChevronUp, Copy, LogOut, Pencil, Search, Trash2, Undo2, UserMinus } from "lucide-react";
import { Fragment, useId, useState } from "react";
import { Link, useHref, useNavigate, useParams } from "react-router-dom";

import { Account } from "@/components/account";
import { Face } from "@/components/face";
import { AboutField, FindField, LineField } from "@/components/fields";
import { AddRow, Card, PersonRow } from "@/components/group-sheet";
import { PICTURE_SHOWN, PictureChooser } from "@/components/picture-chooser";
import { RoomFace, Switch } from "@/components/room-parts";
import { useChat } from "@/hooks/use-chat";
import { useGivenRooms, useLive } from "@/hooks/use-rooms";
import type { SmallPicture } from "@/lib/group-picture";
import { SheetHead, usePicked } from "@/pages/rooms";
import { Nothing } from "@/pages/shell";
import { why } from "@/plugin";
import { RIGHTS, ROOM_ABOUT_MOST, ROOM_TITLE_MOST, type RoomEdit, type RoomInfo, type RoomMember, type RoomPeople, type RoomPerson, type RoomRight, type Rooms, STARTING_RIGHTS, countsOf, inOrder } from "@/rooms";

/** Does what a person asked for; answers whether it was done (what was in the way is said at the sheet's top). */
type Act = (run: Promise<unknown>) => Promise<boolean>;

const called = (person: RoomPerson) => person.name || `@${person.account}`;

/** THE ROOM ITSELF, BEING CHANGED: its picture, its title and what it is for. Its handle is its address, and stays. */
const Editing = ({ info, busy, onSave, onCancel }: { info: RoomInfo; busy: boolean; onSave: (to: RoomEdit) => void; onCancel: () => void }) => {
    const [name, setName] = useState(info.name);
    const [about, setAbout] = useState(info.about);
    /** undefined: the picture stays as it is; null: the room is to have none. */
    const [picture, setPicture] = useState<SmallPicture | null | undefined>(undefined);
    const picked = usePicked(picture);
    const shown = picture === undefined ? info.picture : picked;
    const title = name.trim();
    const whyId = useId();
    const save = () => {
        if (!title || busy) return;
        if (title === info.name && about.trim() === info.about && picture === undefined) return onCancel();
        onSave({ name: title, about: about.trim(), ...(picture === undefined ? {} : { picture }) });
    };
    return (
        <div className="group-top" data-testid="room-editing">
            <PictureChooser of="room" cap="" shown={shown} placeholder={<RoomFace plain room={{ ...info, name: title || info.name, picture: null }} size={PICTURE_SHOWN} />} busy={busy} onPick={setPicture} onRemove={() => setPicture(null)} />
            <div className="form-grid">
                <div className="field-box">
                    <LineField words="Room title" data-testid="room-edit-title" maxLength={ROOM_TITLE_MOST} value={name} onChange={(e) => setName(e.target.value)} />
                </div>
                <div className="field-box tall">
                    <AboutField words="Description" data-testid="room-edit-about" rows={3} maxLength={ROOM_ABOUT_MOST} value={about} onChange={(e) => setAbout(e.target.value)} />
                </div>
                <span className="acts centre">
                    <button type="button" className="btn primary" data-testid="room-edit-save" disabled={!title || busy} aria-describedby={title ? undefined : whyId} onClick={save}>
                        Save
                    </button>
                    <button type="button" className="btn" data-testid="room-edit-cancel" onClick={onCancel}>
                        Cancel
                    </button>
                </span>
                {!title && (
                    <small id={whyId} className="why" data-testid="room-edit-why">
                        Add a title
                    </small>
                )}
            </div>
        </div>
    );
};

/** A member as a row that is pressed (to be made an administrator). */
const Pick = ({ member, disabled, onPick }: { member: RoomMember; disabled: boolean; onPick: () => void }) => (
    <li>
        <button type="button" className="person" data-testid="admin-pick" data-member={member.account} disabled={disabled} onClick={onPick}>
            <Face account={member.account} size={40} online={member.here} />
            <span className="person-names">
                {member.name && <span className="person-name">{member.name}</span>}
                <span className="person-line">
                    <Account name={member.account} />
                </span>
            </span>
        </button>
    </li>
);

/**
 * THOSE WHO KEEP THE ROOM, and what each may do: a switch for each right, which is the right from the moment it is
 * pressed. The owner keeps every right and cannot be unmade; nobody changes their own.
 */
const Administrators = ({ rooms, handle, keepers, busy, act }: { rooms: Rooms; handle: string; keepers: RoomMember[]; busy: boolean; act: Act }) => {
    const { me } = useChat();
    const [open, setOpen] = useState<string | null>(null);
    const [adding, setAdding] = useState(false);
    const [filter, setFilter] = useState("");
    const found = useLive<RoomPeople>((tell) => rooms.people(handle, filter, tell), `people.${handle}.${filter}`, true);
    const others = adding ? (found?.members.filter((m) => m.tag === null) ?? []) : [];
    return (
        <>
            <Card heading="Administrators" data-testid="room-admins">
                {keepers.map((keeper) => {
                    const fixed = keeper.tag === "owner" || me(keeper.account);
                    const shown = open === keeper.account && !fixed;
                    return (
                        <Fragment key={keeper.account}>
                            <PersonRow
                                data-testid="room-admin"
                                data-member={keeper.account}
                                account={keeper.account}
                                online={keeper.here}
                                words={keeper.name}
                                marks={[me(keeper.account) ? "You" : "", keeper.tag ?? ""].filter(Boolean)}
                                action={
                                    !fixed && (
                                        <button type="button" className="icon-btn" aria-expanded={shown} aria-label={`What ${called(keeper)} may do`} data-testid="admin-open" onClick={() => setOpen(shown ? null : keeper.account)}>
                                            {shown ? <ChevronUp aria-hidden /> : <ChevronDown aria-hidden />}
                                        </button>
                                    )
                                }
                            />
                            {shown && (
                                <li className="rights" data-testid="admin-rights" data-member={keeper.account}>
                                    {RIGHTS.map(({ right, words }) => {
                                        const on = keeper.rights.includes(right);
                                        return (
                                            <span key={right} className="set-row">
                                                <span className="set-words">{words}</span>
                                                <Switch
                                                    on={on}
                                                    words={words}
                                                    disabled={busy}
                                                    data-testid="right"
                                                    data-right={right}
                                                    onChange={(to) => void act(rooms.admin(handle, keeper.account, inOrder(to ? [...keeper.rights, right] : keeper.rights.filter((r: RoomRight) => r !== right))))}
                                                />
                                            </span>
                                        );
                                    })}
                                    <button type="button" className="text-btn danger" data-testid="admin-unmake" disabled={busy} onClick={() => void act(rooms.admin(handle, keeper.account, null))}>
                                        <UserMinus aria-hidden /> Remove as administrator
                                    </button>
                                </li>
                            )}
                        </Fragment>
                    );
                })}
                {!adding && <AddRow testid="admin-add" words="Add administrator" open={false} onPress={() => (setFilter(""), setAdding(true))} />}
            </Card>
            {adding && (
                <section className="card-section" data-testid="admin-adding">
                    <h2 className="section">Add administrator</h2>
                    <div className="card add-panel">
                        <div className="search-row">
                            <Search aria-hidden />
                            <FindField words="Search members" data-testid="admin-search" value={filter} onChange={(e) => setFilter(e.target.value)} />
                        </div>
                        <ul className="results picks" data-testid="admin-picks">
                            {others.map((member) => (
                                <Pick
                                    key={member.account}
                                    member={member}
                                    disabled={busy}
                                    onPick={() =>
                                        void act(rooms.admin(handle, member.account, STARTING_RIGHTS)).then((done) => {
                                            if (!done) return;
                                            setAdding(false);
                                            setOpen(member.account);
                                        })
                                    }
                                />
                            ))}
                        </ul>
                        {found && others.length === 0 && <p className="muted center">Nobody found.</p>}
                        <span className="acts panel-acts">
                            <button type="button" className="btn" data-testid="admin-add-cancel" onClick={() => setAdding(false)}>
                                Cancel
                            </button>
                        </span>
                    </div>
                </section>
            )}
        </>
    );
};

/**
 * WHO IS IN THE ROOM, those who keep it first, and a search of them. Somebody who may remove people is shown the way
 * to at each row it would work on: never at their own or the owner's, and at an administrator's only for the owner.
 */
const Members = ({ rooms, handle, info, busy, act }: { rooms: Rooms; handle: string; info: RoomInfo; busy: boolean; act: Act }) => {
    const { me } = useChat();
    const [filter, setFilter] = useState("");
    /** Whose "Remove" was pressed once: it takes a second press. */
    const [sure, setSure] = useState<string | null>(null);
    const people = useLive<RoomPeople>((tell) => rooms.people(handle, filter, tell), `people.${handle}.${filter}`, true);
    const removes = info.standing === "in" && info.rights.includes("remove");
    return (
        <section className="card-section">
            <h2 className="section">Members</h2>
            <div className="search-row">
                <Search aria-hidden />
                <FindField words="Search members" data-testid="members-search" value={filter} onChange={(e) => setFilter(e.target.value)} />
            </div>
            {people && people.members.length > 0 && (
                <ul className="card people" data-testid="room-members">
                    {people.members.map((member) => (
                        <PersonRow
                            key={member.account}
                            data-testid="room-member"
                            data-member={member.account}
                            account={member.account}
                            online={member.here}
                            words={member.name}
                            marks={[me(member.account) ? "You" : "", member.tag ?? ""].filter(Boolean)}
                            action={
                                removes &&
                                !me(member.account) &&
                                (member.tag === null || (info.tag === "owner" && member.tag !== "owner")) &&
                                (sure === member.account ? (
                                    <button type="button" className="btn danger solid" data-testid="member-remove-sure" disabled={busy} onClick={() => (setSure(null), void act(rooms.remove(handle, member.account)))}>
                                        Remove
                                    </button>
                                ) : (
                                    <button type="button" className="text-btn danger" data-testid="member-remove" aria-label={`Remove ${called(member)}`} onClick={() => setSure(member.account)}>
                                        <UserMinus aria-hidden /> Remove
                                    </button>
                                ))
                            }
                        />
                    ))}
                </ul>
            )}
            {people?.members.length === 0 && (
                <p className="muted center" data-testid="members-none">
                    Nobody found.
                </p>
            )}
        </section>
    );
};

const Sheet = ({ rooms, handle }: { rooms: Rooms; handle: string }) => {
    const navigate = useNavigate();
    const address = useHref(`/r/${handle}`);
    const info = useLive<RoomInfo | null>((tell) => rooms.room(handle, tell), `room.${handle}`);
    const people = useLive<RoomPeople>((tell) => rooms.people(handle, "", tell), `people.${handle}.`);
    const [editing, setEditing] = useState(false);
    const [copied, setCopied] = useState(false);
    const [leaving, setLeaving] = useState(false);
    const [error, setError] = useState("");
    const [busy, setBusy] = useState(false);
    const ownId = useId();
    const act: Act = (run) => {
        setError("");
        setBusy(true);
        return run
            .then(
                () => true,
                (e) => (setError(why(e)), false),
            )
            .finally(() => setBusy(false));
    };
    if (info === undefined) return <div className="sheet" data-testid="room-info" />;
    if (info === null)
        return (
            <div className="nothing" data-testid="room-missing">
                <p role="alert">There is no such room.</p>
                <Link to="/" className="btn">
                    Back to Chats
                </Link>
            </div>
        );
    const inside = info.standing === "in";
    const can = (right: RoomRight) => inside && info.rights.includes(right);
    const owner = info.tag === "owner";
    /** The room's address, as it can be given to somebody: handed to the device's clipboard. */
    const copy = () => {
        const link = new URL(address, window.location.href).href;
        void (navigator.clipboard ? navigator.clipboard.writeText(link) : Promise.reject(new Error("no clipboard"))).then(
            () => setCopied(true),
            () => setCopied(false),
        );
    };
    const gone = (run: Promise<unknown>) => void act(run).then((done) => done && navigate("/"));
    return (
        <div className="sheet" data-testid="room-info" data-room={handle}>
            <SheetHead title="Room info" back={`/r/${handle}`} words="Back to the room">
                {can("info") && !editing && (
                    <button type="button" className="text-btn" data-testid="room-edit" onClick={() => setEditing(true)}>
                        <Pencil aria-hidden /> Edit
                    </button>
                )}
            </SheetHead>
            <div className="sheet-body">
                {error && (
                    <p role="alert" className="error" data-testid="room-info-error">
                        {error}
                    </p>
                )}
                {editing && can("info") ? (
                    <Editing info={info} busy={busy} onCancel={() => setEditing(false)} onSave={(to) => void act(rooms.edit(handle, to)).then((done) => done && setEditing(false))} />
                ) : (
                    <div className="group-top">
                        <RoomFace room={info} size={PICTURE_SHOWN} />
                        <h2 className="group-title-words" data-testid="room-info-title">
                            {info.name}
                        </h2>
                        <button type="button" className="handle-copy" data-testid="handle-copy" aria-label={`Copy the link to @${info.handle}`} onClick={copy}>
                            <span className="handle">@{info.handle}</span>
                            {copied ? <Check aria-label="Copied" data-testid="handle-copied" /> : <Copy aria-hidden />}
                        </button>
                        {info.about && (
                            <p className="room-about-full" data-testid="room-info-about">
                                {info.about}
                            </p>
                        )}
                        <p className="group-under" data-testid="room-info-counts">
                            {countsOf(info)}
                        </p>
                    </div>
                )}
                {inside && (
                    <Card>
                        <li className="set-row">
                            <BellOff aria-hidden />
                            <span className="set-words">Mute</span>
                            <Switch on={info.muted} words="Mute" disabled={busy} data-testid="room-mute" onChange={(on) => void act(rooms.mute(handle, on))} />
                        </li>
                    </Card>
                )}
                {can("info") && (
                    <Card heading="Members can">
                        <li className="set-row">
                            <span className="set-words">Send messages</span>
                            <Switch on={!info.announce} words="Members can send messages" disabled={busy} data-testid="room-posting" onChange={(on) => void act(rooms.posting(handle, on))} />
                        </li>
                    </Card>
                )}
                {can("admins") && people && <Administrators rooms={rooms} handle={handle} keepers={people.members.filter((m) => m.tag !== null)} busy={busy} act={act} />}
                {can("remove") && people && people.removed.length > 0 && (
                    <Card heading="Removed people" data-testid="room-removed-people">
                        {people.removed.map((person) => (
                            <PersonRow
                                key={person.account}
                                data-testid="removed-person"
                                data-member={person.account}
                                account={person.account}
                                words={person.name}
                                action={
                                    <button type="button" className="text-btn" data-testid="let-back" disabled={busy} aria-label={`Let ${called(person)} back in`} onClick={() => void act(rooms.letBack(handle, person.account))}>
                                        <Undo2 aria-hidden /> Let back in
                                    </button>
                                }
                            />
                        ))}
                    </Card>
                )}
                {info.standing !== "removed" && <Members rooms={rooms} handle={handle} info={info} busy={busy} act={act} />}
                {inside && (
                    <section className="card-section leave">
                        {leaving ? (
                            <div className="card confirm" role="alertdialog" aria-label="Leave this room?" data-testid="room-leave-ask">
                                <p>
                                    <strong>Leave “{info.name}”?</strong>
                                </p>
                                <span className="acts">
                                    <button type="button" className="btn danger solid" data-testid="room-leave-sure" disabled={busy} onClick={() => gone(rooms.leave(handle))}>
                                        Leave room
                                    </button>
                                    <button type="button" className="btn" data-testid="room-leave-stay" onClick={() => setLeaving(false)}>
                                        Stay
                                    </button>
                                </span>
                            </div>
                        ) : (
                            <ul className="card">
                                <li>
                                    <button type="button" className="person row-danger" data-testid="room-leave" disabled={owner} aria-describedby={owner ? ownId : undefined} onClick={() => setLeaving(true)}>
                                        <LogOut aria-hidden /> Leave room
                                    </button>
                                </li>
                            </ul>
                        )}
                        {owner && (
                            <small id={ownId} className="why" data-testid="room-leave-why">
                                You own this room
                            </small>
                        )}
                    </section>
                )}
                {info.standing === "removed" && (
                    <section className="card-section leave">
                        <ul className="card">
                            <li>
                                <button type="button" className="person row-danger" data-testid="room-forget" disabled={busy} onClick={() => gone(rooms.forget(handle))}>
                                    <Trash2 aria-hidden /> Remove from my chats
                                </button>
                            </li>
                        </ul>
                    </section>
                )}
            </div>
        </div>
    );
};

export const RoomInfoPage = () => {
    const { handle } = useParams();
    const rooms = useGivenRooms();
    if (!handle) return <Nothing />;
    return <Sheet key={handle} rooms={rooms} handle={handle} />;
};
