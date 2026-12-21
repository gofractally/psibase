// WHERE A GROUP'S PICTURE IS CHOSEN (and a public room's: `of`): the New
// group form and the group's sheet, at the top and in the middle. The round picture is the button
// (and there is one in words under it); what is picked is made small on
// this device first
// (lib/group-picture.ts: a 128 px square, up to 8 KB), and only that
// is handed on. "Remove" where there is one.
import { Camera } from "lucide-react";
import { type ReactNode, useRef, useState } from "react";

import { PICTURE_WORDS, type SmallPicture, shrink } from "@/lib/group-picture";
import { why } from "@/plugin";

export const PICTURE_SHOWN = 96;

export const PictureChooser = ({
    shown,
    placeholder,
    busy = false,
    of = "group",
    cap = PICTURE_WORDS,
    onPick,
    onRemove,
}: {
    /** The address of the picture as it is; null: there is none. */
    shown: string | null;
    /** What is drawn where there is none (the generated one, or an empty round). */
    placeholder: ReactNode;
    busy?: boolean;
    /** Whose picture it is, as the buttons say it to a screen reader. */
    of?: string;
    /** What is said under the buttons of how the picture is kept ("": nothing). */
    cap?: string;
    onPick: (picture: SmallPicture) => void | Promise<void>;
    /** null: there is nothing to remove, or it is not this person's to. */
    onRemove: (() => void) | null;
}) => {
    const input = useRef<HTMLInputElement>(null);
    const [working, setWorking] = useState(false);
    const [error, setError] = useState("");
    const off = busy || working;
    const open = () => input.current?.click();
    const picked = (file: File | undefined) => {
        if (!file) return;
        setWorking(true);
        setError("");
        shrink(file)
            .then(onPick)
            .catch((e) => setError(why(e)))
            .finally(() => setWorking(false));
    };
    return (
        <div className="picture-chooser" data-testid="picture-chooser">
            <button type="button" className="picture-btn" data-testid="picture-pick" aria-label={shown ? `Change the ${of}’s picture` : `Choose a picture for the ${of}`} disabled={off} onClick={open}>
                {shown ? <img src={shown} alt="" width={PICTURE_SHOWN} height={PICTURE_SHOWN} className="face group-face" data-testid="picture-preview" /> : placeholder}
                <span className="picture-badge" aria-hidden>
                    <Camera />
                </span>
            </button>
            <input
                ref={input}
                type="file"
                accept="image/*"
                hidden
                data-testid="picture-input"
                onChange={(e) => {
                    picked(e.target.files?.[0]);
                    e.target.value = "";
                }}
            />
            <span className="picture-words">
                <span className="acts">
                    <button type="button" className="text-btn" data-testid="picture-choose" disabled={off} onClick={open}>
                        {shown ? "Change picture" : "Choose picture"}
                    </button>
                    {shown && onRemove && (
                        <button type="button" className="text-btn danger" data-testid="picture-remove" disabled={off} onClick={onRemove}>
                            Remove picture
                        </button>
                    )}
                </span>
                {cap && (
                    <small className="muted" data-testid="picture-cap">
                        {cap}
                    </small>
                )}
                {error && (
                    <p role="alert" className="error" data-testid="picture-error">
                        {error}
                    </p>
                )}
            </span>
        </div>
    );
};

/** The empty round of a group that is not made yet. */
export const NoPicture = () => <span className="face group-face picture-empty" aria-hidden style={{ width: PICTURE_SHOWN, height: PICTURE_SHOWN }} />;
