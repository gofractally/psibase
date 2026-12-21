// FIND ROOMS: the public rooms there are, the largest first, and a search
// of them by name or handle. A row says what a room is before it is
// opened: its picture, name and handle, a line of what it is for, how many
// are in it and how many of them are here now. Pressing a row opens the
// room, where its messages can be read before joining.
import { ArrowLeft, Search } from "lucide-react";
import { Link, useSearchParams } from "react-router-dom";

import { FindField } from "@/components/fields";
import { FoundRoom } from "@/components/room-parts";
import { useLive, useRooms } from "@/hooks/use-rooms";
import { Nothing } from "@/pages/shell";
import type { RoomLine, Rooms } from "@/rooms";

/** The head of a room's sheet: the way back, and what the sheet is. */
export const SheetHead = ({ title, back, words }: { title: string; back: string; words: string }) => (
    <header className="conv-head">
        <Link to={back} className="icon-btn" aria-label={words} data-testid="sheet-back">
            <ArrowLeft aria-hidden />
        </Link>
        <h1>{title}</h1>
    </header>
);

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

export const FindRooms = () => {
    const rooms = useRooms();
    return rooms ? <Find rooms={rooms} /> : <Nothing />;
};

/** (Made with the room's sheet: the next piece of this work.) */
export const NewRoom = () => <Nothing />;
