// Choosing a unit: the built-in units, as the plugin's `units` gives them, the common ones first and the rest
// behind a field that filters. A UNIT IS ITS CODE. What is typed in the field is never read as a unit: it only
// narrows the list, by a unit's letters or its name, and what is picked is a row of the table.
//
// Nothing here asks anything of the plugin: the table is handed in, and the pick leaves through a callback.
import { type KeyboardEvent, useId, useState } from "react";

import { type Tie, type Unit } from "./picture";
import { quietProps } from "./quiet";

/** The unit a sheet opens on, PSI by its code: the unit an invite's favor is recorded in (the plugin's `INVITE_UNIT`). */
export const OPENS_ON = 1002;

/** The units offered first, after those the account has ties in: USD, EUR, PSI, BTC, ETH, gold, silver, the hour. By code. */
export const COMMON_UNITS: readonly number[] = [840, 978, 1002, 1000, 1001, 959, 961, 1003];

/** How many rows are shown of what typing found; how many more there are is said, and typing more finds them. */
export const MOST_FOUND = 12;

/** What a sheet says where no unit was chosen. */
export const NO_UNIT = "Choose a unit.";

const byLetters = (a: Unit, b: Unit) => (a.letters < b.letters ? -1 : a.letters > b.letters ? 1 : a.code - b.code);

/** The rows offered before anything is typed: the units the account has ties in (by letters), then the common ones; none twice, and none the table does not have. */
export function firstUnits(units: ReadonlyMap<number, Unit>, ties: readonly Pick<Tie, "unit">[] = []): Unit[] {
    const own = [...new Set(ties.map((tie) => tie.unit))].flatMap((code) => units.get(code) ?? []).sort(byLetters);
    const seen = new Set(own.map((unit) => unit.code));
    return [...own, ...COMMON_UNITS.filter((code) => !seen.has(code)).flatMap((code) => units.get(code) ?? [])];
}

/** Letters as they are compared: no case, no accents. */
const plain = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

/**
 * The rows that what was typed finds, the nearest first: the unit whose letters are exactly that, those whose
 * letters begin with it, those with a word of the name that begins with it, then those that have it anywhere in
 * the letters or the name. Among equals the rows offered first come first, then by letters. Nothing typed: the
 * rows offered first. TYPING ONLY FILTERS: no text is ever turned into a unit.
 */
export function unitsFound(units: ReadonlyMap<number, Unit>, first: readonly Unit[], text: string): Unit[] {
    const asked = plain(text.trim());
    if (!asked) return [...first];
    const place = new Map(first.map((unit, at) => [unit.code, at]));
    const nearness = (unit: Unit): number => {
        const letters = plain(unit.letters);
        const name = plain(unit.name);
        if (letters === asked) return 0;
        if (letters.startsWith(asked)) return 1;
        if (name.startsWith(asked) || name.split(/[^a-z0-9]+/).some((word) => word.startsWith(asked))) return 2;
        return letters.includes(asked) || name.includes(asked) ? 3 : -1;
    };
    return [...units.values()]
        .map((unit) => ({ unit, near: nearness(unit) }))
        .filter(({ near }) => near >= 0)
        .sort((a, b) => a.near - b.near || (place.get(a.unit.code) ?? Infinity) - (place.get(b.unit.code) ?? Infinity) || byLetters(a.unit, b.unit))
        .map(({ unit }) => unit);
}

/** What the picker shows for what was typed: the rows, and one line under them where there is more to say. */
export function unitsShown(units: ReadonlyMap<number, Unit>, first: readonly Unit[], text: string): { rows: Unit[]; said: string } {
    const found = unitsFound(units, first, text);
    const asked = text.trim();
    if (!asked) return { rows: found, said: units.size > found.length ? `${units.size - found.length} more: type to find one.` : "" };
    if (found.length === 0) return { rows: [], said: `No unit has “${asked}” in its letters or name.` };
    const rows = found.slice(0, MOST_FOUND);
    return { rows, said: found.length > rows.length ? `${found.length - rows.length} more match: type more.` : "" };
}

/** What the filter says to a browser: an example of what is typed, and nothing a password manager takes for a sign-in. */
const FILTER_WORDS = { example: "USD, euro, gold" };

export type UnitPickerProps = {
    /** The built-in units, by code: the plugin's `units`. */
    units: ReadonlyMap<number, Unit>;
    /** Your ties: their units are offered first. */
    ties?: readonly Pick<Tie, "unit">[];
    /** The code of the unit chosen; null: none yet. */
    value: number | null;
    /** A row was picked. */
    onPick: (unit: Unit) => void;
    label?: string;
};

/**
 * THE UNIT PICKER: a field that filters and, under it, the rows to pick from. A press or a tap on a row picks it.
 * From the field, the arrows up and down move the mark from row to row and Enter picks the marked row; Enter
 * there never sends the sheet the picker is in. The unit chosen is named beside the label and marked in the
 * list; one found by typing stays at the head of the rows offered first.
 */
export function UnitPicker({ units, ties, value, onPick, label = "Unit" }: UnitPickerProps) {
    const [text, setText] = useState("");
    // Where the mark is among the rows shown; null: not moved since the last pick, so it is on the unit chosen.
    const [at, setAt] = useState<number | null>(null);
    const id = useId();
    const chosen = value === null ? null : (units.get(value) ?? null);
    const common = firstUnits(units, ties);
    const first = chosen && !common.some((unit) => unit.code === chosen.code) ? [chosen, ...common] : common;
    const { rows, said } = unitsShown(units, first, text);
    const marked =
        rows.length === 0
            ? -1
            : Math.min(
                  at ??
                      Math.max(
                          0,
                          rows.findIndex((unit) => unit.code === value),
                      ),
                  rows.length - 1,
              );
    const pick = (unit: Unit) => {
        onPick(unit);
        setText("");
        setAt(null);
    };
    const key = (event: KeyboardEvent<HTMLInputElement>) => {
        if (event.key === "ArrowDown" || event.key === "ArrowUp") {
            event.preventDefault();
            if (marked < 0) return;
            const to = Math.max(0, Math.min(rows.length - 1, marked + (event.key === "ArrowDown" ? 1 : -1)));
            setAt(to);
            document.getElementById(`${id}-${rows[to].code}`)?.scrollIntoView({ block: "nearest" });
        } else if (event.key === "Enter") {
            // Enter in this field is the picker's: it picks the marked row, and never sends the sheet.
            event.preventDefault();
            if (marked >= 0) pick(rows[marked]);
        }
    };
    return (
        <div className="fs-units" data-testid="unit-picker" data-unit={chosen ? chosen.code : ""}>
            <label className="field">
                <span className="field-label">
                    {label}{" "}
                    <b className="fs-unit-chosen" data-testid="unit-chosen">
                        {chosen ? `${chosen.letters} · ${chosen.name}` : "none chosen"}
                    </b>
                </span>
                <input
                    role="combobox"
                    aria-expanded="true"
                    aria-controls={`${id}-list`}
                    aria-autocomplete="list"
                    aria-activedescendant={marked >= 0 ? `${id}-${rows[marked].code}` : undefined}
                    value={text}
                    onChange={(event) => {
                        setText(event.target.value);
                        setAt(0);
                    }}
                    onKeyDown={key}
                    enterKeyHint="done"
                    data-testid="unit-filter"
                    {...quietProps(FILTER_WORDS)}
                />
            </label>
            <ul className="fs-unit-list" role="listbox" id={`${id}-list`} aria-label={label}>
                {rows.map((unit, n) => (
                    <li
                        key={unit.code}
                        id={`${id}-${unit.code}`}
                        role="option"
                        aria-selected={unit.code === value}
                        className={n === marked ? "fs-unit-row fs-at" : "fs-unit-row"}
                        onClick={() => pick(unit)}
                        data-testid="unit-option"
                        data-code={unit.code}
                    >
                        <b>{unit.letters}</b>
                        <span>{unit.name}</span>
                    </li>
                ))}
            </ul>
            {said && (
                <p className="quiet" role="status" data-testid="unit-said">
                    {said}
                </p>
            )}
        </div>
    );
}
