// WHO TO WRITE TO (`people(filter)`): the account itself first ("Notes to
// self"), the people it talks to, narrowed by what is typed, and THE
// ACCOUNT WHOSE EXACT NAME IS TYPED, whatever it is. Chat's own service
// says which of three things a name is (Contacts is not needed for that),
// and each is said in plain words:
//
//   1. no such account: the network has no account of that name;
//   2. an account that EXISTS and never opened Chat: there is no key to
//      seal a message to yet. It can be written to all the same: the
//      message waits on this device and is sent the first time they open
//      Chat. (Into a group it can be put only after that.)
//   3. ready: nothing is said.
//
// With the names and pictures Profiles has.
//
// A NICKNAME OF THE PERSON'S CONTACTS is Contacts' to say, and Contacts
// asks the person, once, whether Chat may look names up. THAT QUESTION IS
// RAISED ONLY BY A PRESS HERE ("Search my contacts"), never by opening the
// sheet or by a key: `people` asks Contacts nothing until Chat is allowed,
// and from then it finds nicknames as they are typed, with no press. Why a
// press and not a search that asks by itself after a pause: in the dock
// Contacts' question is a sheet over this page, and a sheet that comes up
// while somebody types an account name they know takes the page from under
// their keys for something they did not ask for. After "Not now" nothing
// is offered again in this session (Contacts keeps that answer until it
// starts again, and would only refuse); a question that was closed without
// an answer can be asked again, by a button that says so.
//
// THE FIELD is a search field and a combobox over the results (components/fields.tsx says why it must not look
// like a sign-in's first field): the arrow keys move over the results that can be pressed, Enter presses the one
// the keys are on, Escape empties the field. What a person needs to be told at length is the helper line under
// the field, never the field's own words.
//
// IN A PICKER OF SEVERAL (a group's) the people chosen are chips above the results, each with its way out, and
// who is in the group already is shown as that: a row that cannot be pressed.
import { Check, Search, X } from "lucide-react";
import { type KeyboardEvent, useEffect, useId, useRef, useState } from "react";

import { Account } from "@/components/account";
import { Face } from "@/components/face";
import { SearchField } from "@/components/fields";
import { useChat } from "@/hooks/use-chat";
import { grantOf } from "@/identity";
import { type Person, why } from "@/plugin";

export const PeoplePicker = ({
    chosen,
    onPick,
    onDrop,
    exclude = [],
    full = false,
    hint = "Type a nickname from your contacts, or somebody’s exact @account.",
}: {
    /** The accounts ticked (a picker of several); undefined: a press picks one and that is all. */
    chosen?: string[];
    onPick: (person: Person) => void;
    /** With it, the chosen are chips above the results, and this takes one out. */
    onDrop?: (account: string) => void;
    /** Accounts that are in already (the members a group has): shown as that, and not to be pressed. */
    exclude?: string[];
    /** No more may be ticked. */
    full?: boolean;
    /** The helper line under the field. */
    hint?: string;
}) => {
    const { plugin, user, lookup, setLookup, proceed } = useChat();
    const [filter, setFilter] = useState("");
    const [people, setPeople] = useState<Person[] | null>(null);
    const [error, setError] = useState("");
    const [searching, setSearching] = useState(false);
    const asked = useRef(0);
    // Whether a nickname is found as it is typed: asked once a session, of the plugin, which asks the person nothing.
    const known = lookup.kind !== "unknown";
    useEffect(() => {
        if (known) return;
        void plugin.call("contacts_lookup", {}).then(
            (allowed) => setLookup({ kind: allowed ? "allowed" : "ask" }),
            () => setLookup({ kind: "ask" }),
        );
    }, [plugin, known, setLookup]);
    /** THE PRESS: Contacts is asked what the text stands for, and asks the person first where they have not decided. */
    const searchContacts = () => {
        const mine = ++asked.current;
        setSearching(true);
        setError("");
        plugin
            .call("people_in_contacts", { filter: filter.trim() })
            .then(
                (list) => {
                    setLookup({ kind: "allowed" });
                    if (mine === asked.current) setPeople(list);
                },
                (failure) => {
                    const need = grantOf(failure);
                    if (need) setLookup({ kind: "put-off", ...need });
                    else if (why(failure).startsWith("declined")) setLookup({ kind: "declined" });
                    else setError(why(failure));
                },
            )
            .finally(() => setSearching(false));
    };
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
    // (A picker of several is a group's: the account itself is in it already, so it is not offered there.)
    const several = chosen !== undefined;
    const inside = new Set(exclude);
    const rows = (people ?? []).filter((p) => p.state !== "no-account" && !(several && p.account === user));
    /** Whether a row cannot be pressed: in already; nobody is put in a group before they have a chat key; no room. */
    const offOf = (p: Person) => inside.has(p.account) || (several && p.state === "no-key") || (full && !(chosen?.includes(p.account) ?? false));
    const list = useId();
    const optionId = (account: string) => `${list}-${account}`;
    /** The result the keys are on (an account); it holds only while that result is there and can be pressed. */
    const [onKeys, setOnKeys] = useState("");
    const reachable = rows.filter((p) => !offOf(p));
    const active = reachable.find((p) => p.account === onKeys);
    const keys = (e: KeyboardEvent<HTMLInputElement>) => {
        if (e.nativeEvent.isComposing) return;
        if (e.key === "ArrowDown" || e.key === "ArrowUp") {
            if (!reachable.length) return;
            e.preventDefault();
            const at = active ? reachable.indexOf(active) : -1;
            const next = e.key === "ArrowDown" ? (at + 1) % reachable.length : (at <= 0 ? reachable.length : at) - 1;
            setOnKeys(reachable[next].account);
        } else if (e.key === "Enter" && active) {
            e.preventDefault();
            onPick(active);
        } else if (e.key === "Escape" && (filter || onKeys)) {
            e.preventDefault();
            setFilter("");
            setOnKeys("");
        }
    };
    const gone = (people ?? []).find((p) => p.state === "no-account");
    const typed = filter.trim();
    return (
        <div className="picker">
            {onDrop && chosen && chosen.length > 0 && (
                <ul className="chips" data-testid="people-chosen" aria-label="Chosen">
                    {chosen.map((account) => (
                        <li key={account} className="person-chip" data-testid="person-chip" data-person={account}>
                            <Account name={account} />
                            <button type="button" className="chip-x" aria-label={`Take out @${account}`} onClick={() => onDrop(account)}>
                                <X aria-hidden />
                            </button>
                        </li>
                    ))}
                </ul>
            )}
            <div className="search-row" data-search-row>
                <Search aria-hidden />
                <SearchField
                    data-testid="people-filter"
                    words="Search people"
                    controls={list}
                    expanded={rows.length > 0}
                    active={active ? optionId(active.account) : undefined}
                    maxLength={64}
                    value={filter}
                    onChange={(e) => setFilter(e.target.value)}
                    onKeyDown={keys}
                />
            </div>
            <p className="helper" data-testid="people-hint">
                {hint}
            </p>
            {error && (
                <p role="alert" className="error">
                    {error}
                </p>
            )}
            {typed && lookup.kind === "ask" && (
                <div className="contacts-ask">
                    <button type="button" className="btn" data-testid="contacts-search" disabled={searching} onClick={searchContacts}>
                        <Search aria-hidden /> Search my contacts for “{typed}”
                    </button>
                    <small className="muted">Contacts asks you first, once, whether Chat may look up names.</small>
                </div>
            )}
            {lookup.kind === "declined" && (
                <p className="helper" data-testid="contacts-refused">
                    Names are not looked up in your contacts: you answered “Not now” in Contacts. Type the exact account name of the person.
                </p>
            )}
            {lookup.kind === "put-off" && (
                <div className="contacts-ask" data-testid="contacts-refused">
                    <small className="muted">Names are not looked up in your contacts yet. Contacts says: {lookup.sentence}. You can type the exact account name of the person instead.</small>
                    {lookup.hop ? (
                        <button type="button" className="btn" data-testid="contacts-proceed" onClick={() => proceed(lookup.hop)}>
                            Continue in Contacts
                        </button>
                    ) : (
                        typed && (
                            <button type="button" className="btn" data-testid="contacts-again" disabled={searching} onClick={searchContacts}>
                                <Search aria-hidden /> Ask me again, and search for “{typed}”
                            </button>
                        )
                    )}
                </div>
            )}
            <ul className="people results" data-testid="people" role="listbox" id={list} aria-label="People" aria-multiselectable={several || undefined}>
                {rows.map((person) => {
                    const ticked = chosen?.includes(person.account) ?? false;
                    const unopened = person.state === "no-key";
                    const already = inside.has(person.account);
                    const off = offOf(person);
                    const words = person.me ? "Notes to self" : person.nickname || person.name;
                    return (
                        <li
                            key={person.account}
                            id={optionId(person.account)}
                            role="option"
                            className="person option"
                            data-testid="person"
                            data-person={person.account}
                            data-state={person.me ? "me" : already ? "in" : person.state}
                            data-on-keys={active?.account === person.account ? "1" : undefined}
                            aria-selected={several ? ticked : active?.account === person.account}
                            aria-disabled={off || undefined}
                            onClick={() => !off && onPick(person)}
                        >
                            <Face account={person.account} avatar={person.avatar} size={40} />
                            <span className="person-names">
                                {words && <span className="person-name">{words}</span>}
                                <Account name={person.account} />
                                {person.me && <small className="muted">For you alone, kept on this device</small>}
                                {already && <small className="muted">Already in this group</small>}
                                {unopened && !already && several && <small className="muted">Has not opened Chat yet: can be added after they do</small>}
                                {unopened && !several && (
                                    <small className="muted person-note" data-testid="person-waits">
                                        <Account name={person.account} /> has not opened Chat yet, so there is no key to seal a message to. You can write now: the message waits on this device and is sent the first time they open Chat.
                                    </small>
                                )}
                            </span>
                            {ticked && <Check aria-hidden className="tick" />}
                        </li>
                    );
                })}
            </ul>
            {gone && (
                <p className="helper" data-testid="person-gone">
                    No such account: nobody on this network has the account name “{gone.account}”. Check the spelling; an account name is typed exactly.
                </p>
            )}
            {people !== null && rows.length === 0 && !gone && typed && (
                <p className="helper" data-testid="people-none">
                    {lookup.kind === "allowed" ? `Nobody in your contacts matches "${typed}", and "${typed}" cannot be an account name.` : `"${typed}" cannot be an account name, and nobody you talk to matches it.`}
                </p>
            )}
        </div>
    );
};
