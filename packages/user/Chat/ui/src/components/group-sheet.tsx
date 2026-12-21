// WHAT A GROUP'S SHEET AND THE NEW-GROUP FORM ARE BOTH MADE OF, so that the two look alike: the top (the round
// picture, which is the button that changes it; the group's title, edited in place; a line under it), a card of
// rows, a person's row, and the row that opens the search for people.
import { Plus } from "lucide-react";
import type { ReactNode } from "react";

import { Account } from "@/components/account";
import { Face } from "@/components/face";
import { LineField } from "@/components/fields";

/** The most characters of a group's title (chat-core `MAX_GROUP_NAME`). */
export const TITLE_CAP = 64;

/**
 * THE TOP: `picture` (a `PictureChooser`, or the face alone where it is not this person's to change), the title
 * as a field that reads as the title until it is pressed (`onTitle` absent: as words), and what is said under it.
 */
export const GroupTop = ({ picture, title, onTitle, onEnter, under, children }: { picture: ReactNode; title: string; onTitle?: (title: string) => void; onEnter?: () => void; under?: ReactNode; children?: ReactNode }) => (
    <div className="group-top">
        {picture}
        {onTitle ? (
            <LineField
                className="group-title-field"
                data-testid="group-name"
                words="Group title"
                maxLength={TITLE_CAP}
                value={title}
                onChange={(e) => onTitle(e.target.value)}
                onKeyDown={(e) => {
                    if (e.key !== "Enter" || e.nativeEvent.isComposing) return;
                    e.preventDefault();
                    onEnter?.();
                }}
            />
        ) : (
            <h2 className="group-title-words" data-testid="group-title">
                {title}
            </h2>
        )}
        {under && <p className="group-under">{under}</p>}
        {children}
    </div>
);

/** A card: rows with a hairline between them, under an optional heading. */
export const Card = ({ heading, children, ...rest }: { heading?: ReactNode; children: ReactNode } & Record<`data-${string}`, string>) => (
    <section className="card-section">
        {heading && <h2 className="section">{heading}</h2>}
        <ul className="card people" {...rest}>
            {children}
        </ul>
    </section>
);

/** A PERSON'S ROW: the face, the words they are known by (or "You"), the account, marks, and what can be done. */
export const PersonRow = ({
    account,
    avatar,
    online,
    words,
    marks = [],
    action,
    ...rest
}: {
    account: string;
    avatar?: string;
    online?: boolean;
    words?: string;
    /** Short marks after the account ("You", "Admin"). */
    marks?: string[];
    action?: ReactNode;
} & Record<`data-${string}`, string>) => (
    <li className="person" {...rest}>
        <Face account={account} avatar={avatar} size={40} online={online} />
        <span className="person-names">
            {words && <span className="person-name">{words}</span>}
            <span className="person-line">
                <Account name={account} />
                {marks.map((mark) => (
                    <span key={mark} className="mark" data-testid="member-mark">
                        {mark}
                    </span>
                ))}
            </span>
        </span>
        {action}
    </li>
);

/** THE ROW THAT OPENS THE SEARCH FOR PEOPLE: a "+" where a face would be. */
export const AddRow = ({ open, disabled, onPress, testid, words = "Add people" }: { open: boolean; disabled?: boolean; onPress: () => void; testid: string; words?: string }) => (
    <li>
        <button type="button" className="person add-row" data-testid={testid} aria-expanded={open} disabled={disabled} onClick={onPress}>
            <span className="add-plus" aria-hidden>
                <Plus />
            </span>
            <span className="person-name">{words}</span>
        </button>
    </li>
);
