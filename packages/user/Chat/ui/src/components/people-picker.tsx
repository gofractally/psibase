// WHO TO WRITE TO (`people(filter)`): the people the account talks to,
// narrowed by what is typed; the account a typed nickname stands for in
// Contacts; and the account whose exact name is typed. With the names and
// pictures Profiles has. An account that has published no chat key cannot
// be written to yet, and is shown so.
import { Check, Search } from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { Account } from "@/components/account";
import { Face } from "@/components/face";
import { useChat } from "@/hooks/use-chat";
import { type Person, why } from "@/plugin";

export const PeoplePicker = ({
    chosen,
    onPick,
    exclude = [],
    full = false,
    label,
}: {
    /** The accounts ticked (a picker of several); undefined: a press picks one and that is all. */
    chosen?: string[];
    onPick: (person: Person) => void;
    /** Accounts not offered (the members a group already has, oneself). */
    exclude?: string[];
    /** No more may be ticked. */
    full?: boolean;
    label: string;
}) => {
    const { plugin, user } = useChat();
    const [filter, setFilter] = useState("");
    const [people, setPeople] = useState<Person[] | null>(null);
    const [error, setError] = useState("");
    const asked = useRef(0);
    useEffect(() => {
        const mine = ++asked.current;
        plugin.call("people", { filter: filter.trim() }).then(
            (list) => {
                if (mine !== asked.current) return;
                setPeople(list);
                setError("");
            },
            (failure) => mine === asked.current && setError(why(failure)),
        );
    }, [plugin, filter]);
    const hidden = new Set([user, ...exclude]);
    const rows = (people ?? []).filter((p) => !hidden.has(p.account));
    return (
        <div className="picker">
            <label className="search">
                <Search aria-hidden />
                <input
                    type="search"
                    data-testid="people-filter"
                    aria-label={label}
                    placeholder="A name, or an exact account name"
                    autoCapitalize="none"
                    autoCorrect="off"
                    spellCheck={false}
                    maxLength={64}
                    value={filter}
                    onChange={(e) => setFilter(e.target.value)}
                />
            </label>
            {error && (
                <p role="alert" className="error">
                    {error}
                </p>
            )}
            <ul className="people" data-testid="people">
                {rows.map((person) => {
                    const ticked = chosen?.includes(person.account) ?? false;
                    const off = !person.has_chat_key || (full && !ticked);
                    const words = person.nickname || person.name;
                    return (
                        <li key={person.account}>
                            <button
                                type="button"
                                className="person"
                                data-testid="person"
                                data-person={person.account}
                                disabled={off}
                                aria-pressed={chosen ? ticked : undefined}
                                onClick={() => onPick(person)}
                            >
                                <Face account={person.account} avatar={person.avatar} size={40} />
                                <span className="person-names">
                                    {words && <span className="person-name">{words}</span>}
                                    <Account name={person.account} />
                                    {!person.has_chat_key && <small className="muted">has not opened Chat yet</small>}
                                </span>
                                {ticked && <Check aria-hidden className="tick" />}
                            </button>
                        </li>
                    );
                })}
            </ul>
            {people !== null && rows.length === 0 && (
                <p className="muted pad" data-testid="people-none">
                    {filter.trim() ? `Nobody in your contacts matches "${filter.trim()}", and no account has exactly that name.` : "Nobody yet. Type a contact's nickname, or the exact account name of the person."}
                </p>
            )}
        </div>
    );
};
