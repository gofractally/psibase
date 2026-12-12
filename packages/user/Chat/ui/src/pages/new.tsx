// A NEW MESSAGE (pick one person: `open_dm`; one's own account is "Notes
// to self") and A NEW GROUP (a name and NONE to 31 others: `create_group`,
// then the group's own sheet). A group needs nobody else to be made: with
// only its maker it is a place to write, and people are added later from
// its sheet.
import { ArrowLeft } from "lucide-react";
import { useState } from "react";
import { Link, useNavigate } from "react-router-dom";

import { Account } from "@/components/account";
import { PeoplePicker } from "@/components/people-picker";
import { useChat } from "@/hooks/use-chat";
import { why } from "@/plugin";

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
    const { plugin } = useChat();
    const navigate = useNavigate();
    const [name, setName] = useState("");
    const [members, setMembers] = useState<string[]>([]);
    const [error, setError] = useState("");
    const [busy, setBusy] = useState(false);
    const create = () => {
        setBusy(true);
        setError("");
        plugin
            .call("create_group", { name: name.trim(), members })
            .then(
                (conv) => navigate(`/c/${conv}/info`),
                (e) => setError(why(e)),
            )
            .finally(() => setBusy(false));
    };
    return (
        <div className="sheet" data-testid="new-group">
            <Head title="New group" />
            <form
                className="form"
                onSubmit={(e) => {
                    e.preventDefault();
                    if (name.trim()) create();
                }}
            >
                <label>
                    <span>Name</span>
                    <input data-testid="group-name" value={name} maxLength={64} onChange={(e) => setName(e.target.value)} />
                </label>
                <p className="muted small" data-testid="group-count">
                    {members.length + 1} of {GROUP_CAP} members, you included.
                </p>
                {members.length === 0 && (
                    <p className="muted small" data-testid="group-alone">
                        You can create the group with only you in it and add people later.
                    </p>
                )}
                {members.length > 0 && (
                    <p className="chosen" data-testid="group-chosen">
                        {members.map((account) => (
                            <button key={account} type="button" className="chip" aria-label={`Leave out ${account}`} onClick={() => setMembers(members.filter((m) => m !== account))}>
                                <Account name={account} /> ×
                            </button>
                        ))}
                    </p>
                )}
                {error && (
                    <p role="alert" className="error">
                        {error}
                    </p>
                )}
                <button type="submit" className="btn primary" data-testid="group-create" disabled={busy || !name.trim()}>
                    {members.length === 0 ? "Create group with only me" : "Create group"}
                </button>
            </form>
            <PeoplePicker
                label="Members"
                chosen={members}
                full={members.length + 1 >= GROUP_CAP}
                onPick={(person) => setMembers(members.includes(person.account) ? members.filter((m) => m !== person.account) : [...members, person.account])}
            />
        </div>
    );
};
