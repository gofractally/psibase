// WHAT THE VIEWS OF A PUBLIC ROOM ARE MADE OF (../rooms.ts): the room's
// picture, its row in the list and in what a search finds, what is said
// beside somebody who keeps the room, and a switch.
//
// A ROOM IS TOLD FROM A PERSON AND FROM A GROUP BY ITS PICTURE'S SHAPE: a
// person's is a rounded square, a private group's is round, and a room's is
// round with a globe at its edge (a megaphone where only those who keep the
// room write in it).
import { BellOff, Globe, Megaphone } from "lucide-react";
import { Link } from "react-router-dom";

import { Account } from "@/components/account";
import { hueOf } from "@/lib/identicon";
import { listTime } from "@/lib/format";
import { type RoomLine, type RoomPerson, type RoomTag, countsOf } from "@/rooms";

/** The letters a room without a picture is drawn by: the first of its first two words. */
const lettersOf = (name: string) =>
    name
        .trim()
        .split(/\s+/)
        .slice(0, 2)
        .map((word) => Array.from(word)[0]?.toUpperCase() ?? "")
        .join("");

export const RoomFace = ({ room, size, plain = false }: { room: Pick<RoomLine, "handle" | "name" | "picture" | "announce">; size: number; /** Without the glyph: where the picture is being chosen. */ plain?: boolean }) => {
    const hue = hueOf(room.handle);
    return (
        <span className="face-box" style={{ width: size, height: size }} data-testid="room-face">
            {room.picture ? (
                <img src={room.picture} alt="" width={size} height={size} className="face room-face" />
            ) : (
                <span className="face room-face" aria-hidden style={{ width: size, height: size, background: `linear-gradient(140deg, hsl(${hue} 62% 54%), hsl(${(hue + 38) % 360} 58% 38%))`, fontSize: size * 0.36 }}>
                    {lettersOf(room.name)}
                </span>
            )}
            {!plain && (
                <i className="room-glyph" role="img" aria-label={room.announce ? "Announcement room" : "Public room"} data-testid="room-glyph">
                    {room.announce ? <Megaphone aria-hidden /> : <Globe aria-hidden />}
                </i>
            )}
        </span>
    );
};

/** Who wrote something, as a room says it: the name they go by, or the account where they go by none. */
export const Writer = ({ person }: { person: RoomPerson }) => (person.name ? <span className="writer">{person.name}</span> : <Account name={person.account} />);

/** What is said beside somebody who keeps the room. */
export const Tag = ({ tag }: { tag: RoomTag | null }) =>
    tag ? (
        <span className="tag" data-testid="tag" data-tag={tag}>
            {tag}
        </span>
    ) : null;

/** A room the person is in (or was removed from), in the list of conversations. */
export const RoomRow = ({ room, open }: { room: RoomLine; open: boolean }) => (
    <li>
        <Link to={`/r/${room.handle}`} className="row" data-testid="room-row" data-room={room.handle} aria-current={open ? "page" : undefined}>
            <RoomFace room={room} size={46} />
            <span className="row-text">
                <span className="row-top">
                    <span className="row-title">
                        <span className="title-words">{room.name}</span>
                        {room.muted && <BellOff className="muted-mark" role="img" aria-label="Muted" />}
                    </span>
                    <time className="row-time">{room.last ? listTime(room.last.at) : ""}</time>
                </span>
                <span className="row-bottom">
                    <span className="row-last" data-testid="room-last">
                        {room.standing === "removed" ? (
                            "You were removed"
                        ) : room.last ? (
                            <>
                                <span className="row-writer">{room.last.mine ? "You" : room.last.name}:</span> {room.last.text}
                            </>
                        ) : (
                            ""
                        )}
                    </span>
                    {room.unread > 0 && (
                        <span className={room.muted ? "unread quiet" : "unread"} data-testid="unread" aria-label={`${room.unread} unread`}>
                            {room.unread > 99 ? "99+" : room.unread}
                        </span>
                    )}
                </span>
            </span>
        </Link>
    </li>
);

/** A public room as a search finds it: its picture, name and handle, what it is for, and how many are in it. */
export const FoundRoom = ({ room }: { room: RoomLine }) => (
    <li>
        <Link to={`/r/${room.handle}`} className="person found-room" data-testid="found-room" data-room={room.handle}>
            <RoomFace room={room} size={46} />
            <span className="person-names">
                <span className="person-line">
                    <span className="person-name">{room.name}</span>
                    <span className="handle">@{room.handle}</span>
                </span>
                <span className="room-about">{room.about}</span>
                <small className="muted" data-testid="found-counts">
                    {countsOf(room)}
                </small>
            </span>
        </Link>
    </li>
);

/** A switch: what it is for is said by the row it is in (`words`, for a screen reader). */
export const Switch = ({ on, words, disabled, onChange, ...rest }: { on: boolean; words: string; disabled?: boolean; onChange: (on: boolean) => void } & Record<`data-${string}`, string>) => (
    <button type="button" role="switch" className="switch" aria-checked={on} aria-label={words} disabled={disabled} onClick={() => onChange(!on)} {...rest}>
        <i aria-hidden />
    </button>
);
