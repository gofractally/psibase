// A NEW MESSAGE (pick one person: `open_dm`; one's own account is "Notes
// to self") and A NEW GROUP (a name and its members: `create_group`, then
// the group's own sheet). THE MEMBER LIST STARTS WITH ITS MAKER ("You",
// who cannot be taken out) and "+" adds people from the same picker a new
// message has. One member is a group: it can be created as soon as it has
// a name, and people are added later from its sheet too. The cap (32) is
// said only when it is reached. ITS PICTURE is chosen at the top (the round
// one; components/picture-chooser.tsx) and can be changed later from the
// group's sheet; without one the group has its generated picture.
import { ArrowLeft, Plus, X } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { Link, useNavigate } from "react-router-dom";

import { Account } from "@/components/account";
import { Face } from "@/components/face";
import { PeoplePicker } from "@/components/people-picker";
import { NoPicture, PictureChooser } from "@/components/picture-chooser";
import { blobUrl } from "@/hooks/use-blob";
import { useChat } from "@/hooks/use-chat";
import type { SmallPicture } from "@/lib/group-picture";
import { type Person, toHex, why } from "@/plugin";

/** The most members a group has, its maker among them (../../../DESIGN.md, "Groups"). */
export const GROUP_CAP = 32;

const Head = ({ title }: { title: string }) => {
    const { narrow } = useChat();
    return (
        <header className="conv-head">
            {!narrow && (
                <Link to="/" className="icon-btn" aria-label="Close">
                    <ArrowLeft aria-hidden />
                </Link>
            )}
            <h1>{title}</h1>
        </header>
    );
};

export const NewMessage = () => {
    const { plugin } = useChat();
    const navigate = useNavigate();
    const [error, setError] = useState("");
    return (
        <div className="sheet" data-testid="new-message">
            <Head title="New message" />
            {error && (
                <p role="alert" className="error pad">
                    {error}
                </p>
            )}
            <PeoplePicker
                label="To"
                onPick={(person) => {
                    setError("");
                    plugin.call("open_dm", { account: person.account }).then(
                        (conv) => navigate(`/c/${conv}`),
                        (e) => setError(why(e)),
                    );
                }}
            />
        </div>
    );
};

export const NewGroup = () => {
    const { plugin, user, person } = useChat();
    const navigate = useNavigate();
    const [name, setName] = useState("");
    /** The others, in the order they were added (the maker is a member without being listed). */
    const [members, setMembers] = useState<Person[]>([]);
    const [adding, setAdding] = useState(false);
    const [picture, setPicture] = useState<SmallPicture | null>(null);
    const preview = useMemo(() => (picture ? blobUrl(picture.bytes, picture.mime) : null), [picture]);
    useEffect(() => () => void (preview && URL.revokeObjectURL(preview)), [preview]);
    const [error, setError] = useState("");
    const [busy, setBusy] = useState(false);
    const full = members.length + 1 >= GROUP_CAP;
    const ready = !busy && !!name.trim();
    const create = () => {
        if (!ready) return;
        setBusy(true);
        setError("");
        plugin
            .call("create_group", { name: name.trim(), members: members.map((m) => m.account), picture: picture && { mime: picture.mime, bytes: toHex(picture.bytes) } })
            .then(
                (conv) => navigate(`/c/${conv}/info`),
                (e) => setError(why(e)),
            )
            .finally(() => setBusy(false));
    };
    const drop = (account: string) => setMembers(members.filter((m) => m.account !== account));
    const me = person(user);
    return (
        <div className="sheet" data-testid="new-group">
            <Head title="New group" />
            <PictureChooser shown={preview} placeholder={<NoPicture />} busy={busy} onPick={setPicture} onRemove={() => setPicture(null)} />
            <form
                className="form"
                onSubmit={(e) => {
                    e.preventDefault();
                    create();
                }}
            >
                <label>
                    <span>Name</span>
                    <input data-testid="group-name" value={name} maxLength={64} onChange={(e) => setName(e.target.value)} />
                </label>
            </form>
            <h2 className="section">Members</h2>
            <ul className="people" data-testid="group-members">
                <li className="person" data-testid="group-member" data-member={user}>
                    <Face account={user} avatar={me?.avatar} size={40} />
                    <span className="person-names">
                        <span className="person-name">You</span>
                        <Account name={user} />
                    </span>
                </li>
                {members.map((member) => {
                    const words = member.nickname || member.name;
                    return (
                        <li key={member.account} className="person" data-testid="group-member" data-member={member.account}>
                            <Face account={member.account} avatar={member.avatar} size={40} />
                            <span className="person-names">
                                {words && <span className="person-name">{words}</span>}
                                <Account name={member.account} />
                            </span>
                            <button type="button" className="icon-btn" data-testid="group-member-remove" aria-label={`Remove @${member.account}`} onClick={() => drop(member.account)}>
                                <X aria-hidden />
                            </button>
                        </li>
                    );
                })}
                {!full && (
                    <li>
                        <button type="button" className="person add-row" data-testid="group-add" aria-expanded={adding} onClick={() => setAdding(!adding)}>
                            <span className="add-plus" aria-hidden>
                                <Plus />
                            </span>
                            <span className="person-name">Add people</span>
                        </button>
                    </li>
                )}
            </ul>
            {full && (
                <p className="muted small pad" data-testid="group-full">
                    A group has at most {GROUP_CAP} members, you included.
                </p>
            )}
            {adding && !full && (
                <PeoplePicker
                    label="Add people"
                    chosen={members.map((m) => m.account)}
                    onPick={(picked) => (members.some((m) => m.account === picked.account) ? drop(picked.account) : setMembers([...members, picked]))}
                />
            )}
            <div className="form">
                {error && (
                    <p role="alert" className="error">
                        {error}
                    </p>
                )}
                <button type="button" className="btn primary" data-testid="group-create" disabled={!ready} onClick={create}>
                    Create
                </button>
            </div>
        </div>
    );
};
