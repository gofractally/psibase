// WHO A MESSAGE IS FOR: the people chosen so far as chips, and a field that suggests as the person types.
//
// What is suggested while typing comes from the plugin's `people`: accounts written with before, and the account
// of exactly that name. CONTACTS IS ASKED ONLY WHEN THE PERSON PRESSES "Look in Contacts" (Contacts may then put
// its own question to them): nothing here reads their contacts as they type.
import { BookUser, X } from "lucide-react";
import { type KeyboardEvent, useEffect, useId, useRef, useState } from "react";

import { Face } from "@/components/face";
import { PersonField } from "@/components/fields";
import { type MailPlugin, type Person, why } from "@/plugin";

/** What a refused recipient is told, by the plugin's word for it. */
export const refusal = (why: string): string =>
    ({
        "no-account": "is not an account on this network",
        "other-network": "is on another network: mail between networks is not built yet",
        "not-an-address": "is not something mail can be sent to",
        "no-keys": "cannot be written to yet",
    })[why] ?? "cannot be written to";

export const PeopleField = ({ plugin, label, value, onChange, bad, autoFocus }: { plugin: MailPlugin; label: string; value: string[]; onChange: (next: string[]) => void; bad?: Record<string, string>; autoFocus?: boolean }) => {
    const [text, setText] = useState("");
    const [found, setFound] = useState<Person[]>([]);
    const [at, setAt] = useState(0);
    const [note, setNote] = useState("");
    const [looking, setLooking] = useState(false);
    const list = useId();
    const asked = useRef(0);

    useEffect(() => {
        const filter = text.trim();
        setNote("");
        if (!filter) return setFound([]);
        const mine = ++asked.current;
        const timer = setTimeout(() => {
            void plugin.call("people", { filter }).then(
                (people) => mine === asked.current && (setFound(people.filter((p) => !value.includes(p.account))), setAt(0)),
                () => undefined,
            );
        }, 150);
        return () => clearTimeout(timer);
    }, [plugin, text, value]);

    const add = (who: string) => {
        const clean = who.trim().replace(/[,;]+$/, "");
        if (clean && !value.includes(clean)) onChange([...value, clean]);
        setText("");
        setFound([]);
    };
    const key = (event: KeyboardEvent<HTMLInputElement>) => {
        if (event.key === "ArrowDown" && found.length) return event.preventDefault(), setAt((at + 1) % found.length);
        if (event.key === "ArrowUp" && found.length) return event.preventDefault(), setAt((at + found.length - 1) % found.length);
        if (event.key === "Enter" || event.key === "," || event.key === ";" || (event.key === " " && text.trim()) || (event.key === "Tab" && text.trim())) {
            if (!text.trim()) return;
            event.preventDefault();
            return add(event.key === "Enter" && found[at] ? found[at].account : text);
        }
        if (event.key === "Backspace" && !text && value.length) onChange(value.slice(0, -1));
        if (event.key === "Escape") setFound([]);
    };
    const contacts = () => {
        const filter = text.trim();
        if (!filter || looking) return;
        setLooking(true);
        asked.current++;
        void plugin
            .call("people_in_contacts", { filter })
            .then(
                (people) => {
                    setFound(people.filter((p) => !value.includes(p.account)));
                    setAt(0);
                    if (!people.some((p) => p.nickname)) setNote(`Nobody in your contacts is called “${filter}”.`);
                },
                (error) => setNote(why(error)),
            )
            .finally(() => setLooking(false));
    };

    return (
        <div className="people" data-people={label}>
            <span className="people-label">{label}</span>
            <div className="people-box">
                {value.map((who) => (
                    <span key={who} className={`chip${bad?.[who] ? " bad" : ""}`} title={bad?.[who] ? `${who} ${refusal(bad[who])}` : who}>
                        {who}
                        <button type="button" aria-label={`Remove ${who}`} onClick={() => onChange(value.filter((other) => other !== who))}>
                            <X size={14} />
                        </button>
                    </span>
                ))}
                <PersonField words={label} controls={list} expanded={found.length > 0} active={found[at] ? `${list}-${at}` : undefined} value={text} autoFocus={autoFocus} onChange={(event) => setText(event.target.value)} onKeyDown={key} onBlur={() => text.trim() && add(text)} />
                {text.trim() && (
                    <button type="button" className="quiet contacts" onMouseDown={(event) => event.preventDefault()} onClick={contacts} disabled={looking} title="Ask Contacts who you call this">
                        <BookUser size={16} /> Look in Contacts
                    </button>
                )}
            </div>
            <ul id={list} role="listbox" className="suggest" hidden={found.length === 0}>
                {found.map((person, n) => (
                    <li key={person.account} id={`${list}-${n}`} role="option" aria-selected={n === at} className={n === at ? "on" : ""} onMouseDown={(event) => (event.preventDefault(), add(person.account))}>
                        <Face account={person.account} avatar={person.avatar} size={28} />
                        <span className="who">
                            <b>{person.nickname || person.name || person.account}</b>
                            <small>
                                {person.account}
                                {person.nickname && " · in your contacts"}
                                {person.state === "no-keys" && " · has not set up mail yet: they will be told you want to write"}
                            </small>
                        </span>
                    </li>
                ))}
            </ul>
            {note && <p className="hint">{note}</p>}
            {value.filter((who) => bad?.[who]).map((who) => (
                <p key={who} className="hint bad" role="alert">
                    {who} {refusal(bad![who])}.
                </p>
            ))}
        </div>
    );
};
