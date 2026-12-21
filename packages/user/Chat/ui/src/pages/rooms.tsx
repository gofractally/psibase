// FIND ROOMS: the public rooms there are, the largest first, and a search
// of them by name or handle. A row says what a room is before it is
// opened: its picture, name and handle, a line of what it is for, how many
// are in it and how many of them are here now. Pressing a row opens the
// room, where its messages can be read before joining.
//
// A NEW ROOM: its picture, and three fields of one width under it: its
// title, its handle (made lower case as it is typed; whether it is free is
// said in the field's own box) and what it is for. "Create" can be pressed
// only where the room would be made, and what is in the way is said once:
// by the handle where it is the handle, beside the button otherwise.
import { ArrowLeft, Check, Search } from "lucide-react";
import { type KeyboardEvent, type ReactNode, useEffect, useId, useMemo, useState } from "react";
import { Link, useNavigate, useSearchParams } from "react-router-dom";

import { AboutField, FindField, HandleField, LineField } from "@/components/fields";
import { NoPicture, PictureChooser } from "@/components/picture-chooser";
import { FoundRoom } from "@/components/room-parts";
import { blobUrl } from "@/hooks/use-blob";
import { useChat } from "@/hooks/use-chat";
import { useGivenRooms, useLive } from "@/hooks/use-rooms";
import type { SmallPicture } from "@/lib/group-picture";
import { why } from "@/plugin";
import { HANDLE_MOST, type HandleIs, ROOM_ABOUT_MOST, ROOM_TITLE_MOST, type RoomLine, type Rooms, asHandle } from "@/rooms";

/** The head of a room's sheet: the way back (null: the frame has one of its own), what the sheet is, and what can be done to all of it. */
export const SheetHead = ({ title, back, words, children }: { title: string; back: string | null; words: string; children?: ReactNode }) => (
    <header className="conv-head">
        {back !== null && (
            <Link to={back} className="icon-btn" aria-label={words} data-testid="sheet-back">
                <ArrowLeft aria-hidden />
            </Link>
        )}
        <h1>{title}</h1>
        {children && (
            <>
                <span className="grow" />
                {children}
            </>
        )}
    </header>
);

/** A picture that was picked and is not kept anywhere yet, as an address it can be drawn from for as long as it is shown. */
export const usePicked = (picture: SmallPicture | null | undefined): string | null => {
    const address = useMemo(() => (picture ? blobUrl(picture.bytes, picture.mime) : null), [picture]);
    useEffect(() => () => void (address && URL.revokeObjectURL(address)), [address]);
    return address;
};

const Find = ({ rooms }: { rooms: Rooms }) => {
    // (What is searched for is in the address: a search can be opened as it stands.)
    const [params, setParams] = useSearchParams();
    const filter = params.get("q") ?? "";
    const found = useLive<RoomLine[]>((tell) => rooms.found(filter, tell), `found.${filter}`);
    return (
        <div className="sheet" data-testid="find-rooms">
            <SheetHead title="Find rooms" back="/" words="Back to Chats" />
            <div className="sheet-body">
                <div className="search-row">
                    <Search aria-hidden />
                    <FindField words="Search rooms" data-testid="rooms-search" value={filter} onChange={(e) => setParams(e.target.value ? { q: e.target.value } : {}, { replace: true })} />
                </div>
                <ul className="results" data-testid="rooms-found">
                    {found?.map((room) => <FoundRoom key={room.handle} room={room} />)}
                </ul>
                {found?.length === 0 && (
                    <p className="muted center" data-testid="rooms-none">
                        No rooms found.
                    </p>
                )}
            </div>
        </div>
    );
};

export const FindRooms = () => <Find rooms={useGivenRooms()} />;

const New = ({ rooms }: { rooms: Rooms }) => {
    const { narrow } = useChat();
    const navigate = useNavigate();
    const [name, setName] = useState("");
    const [handle, setHandle] = useState("");
    const [about, setAbout] = useState("");
    const [picture, setPicture] = useState<SmallPicture | null>(null);
    const preview = usePicked(picture);
    const [error, setError] = useState("");
    const [busy, setBusy] = useState(false);
    // WHETHER THE HANDLE IS FREE is asked as it is typed, and said for the handle as it stands now only.
    const is = useLive<HandleIs>((tell) => rooms.handle(handle, tell), `handle.${handle}`);
    const title = name.trim();
    /** What is in the way that no field says itself. */
    const lacks = !title ? "Add a title" : !handle ? "Add a handle" : "";
    const ready = !busy && !!title && !!handle && is?.is === "free";
    const whyId = useId();
    const isId = useId();
    const create = () => {
        if (!ready) return;
        setBusy(true);
        setError("");
        rooms
            .create({ name: title, handle, about: about.trim(), picture })
            .then(
                (made) => navigate(`/r/${made}`),
                (e) => setError(why(e)),
            )
            .finally(() => setBusy(false));
    };
    const onEnter = (e: KeyboardEvent) => {
        if (e.key !== "Enter" || e.nativeEvent.isComposing) return;
        e.preventDefault();
        create();
    };
    return (
        <div className="sheet" data-testid="new-room">
            <SheetHead title="New room" back={narrow ? null : "/"} words="Close" />
            <div className="sheet-body">
                <div className="group-top">
                    <PictureChooser of="room" cap="" shown={preview} placeholder={<NoPicture />} busy={busy} onPick={setPicture} onRemove={() => setPicture(null)} />
                </div>
                <div className="form-grid">
                    <div className="field-box">
                        <LineField words="Room title" data-testid="new-room-title" maxLength={ROOM_TITLE_MOST} value={name} onChange={(e) => setName(e.target.value)} onKeyDown={onEnter} />
                    </div>
                    <div className="field-box">
                        <span className="field-prefix" aria-hidden>
                            @
                        </span>
                        <HandleField words="Handle" data-testid="new-room-handle" maxLength={HANDLE_MOST} value={handle} onChange={(e) => setHandle(asHandle(e.target.value))} onKeyDown={onEnter} />
                        {handle && (
                            <span id={isId} className="handle-is" role="status" data-testid="handle-is" data-is={is?.is ?? "asked"}>
                                {!is ? (
                                    "…"
                                ) : is.is === "free" ? (
                                    <>
                                        <Check aria-hidden /> Available
                                    </>
                                ) : is.is === "taken" ? (
                                    "Taken"
                                ) : (
                                    is.why
                                )}
                            </span>
                        )}
                    </div>
                    <div className="field-box tall">
                        <AboutField words="Description" data-testid="new-room-about" rows={3} maxLength={ROOM_ABOUT_MOST} value={about} onChange={(e) => setAbout(e.target.value)} />
                    </div>
                    {error && (
                        <p role="alert" className="error" data-testid="new-room-error">
                            {error}
                        </p>
                    )}
                    <button type="button" className="btn primary wide-btn" data-testid="new-room-create" disabled={!ready} aria-describedby={lacks ? whyId : handle && is?.is !== "free" ? isId : undefined} onClick={create}>
                        Create
                    </button>
                    {lacks && (
                        <small id={whyId} className="why" data-testid="new-room-why">
                            {lacks}
                        </small>
                    )}
                </div>
            </div>
        </div>
    );
};

export const NewRoom = () => <New rooms={useGivenRooms()} />;
