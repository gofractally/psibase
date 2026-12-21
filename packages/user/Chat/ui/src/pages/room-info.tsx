// A ROOM'S SHEET: what the room is (its picture, name, handle, what it is
// for, how many are in it), and who is in it, those who keep it first.
import { useParams } from "react-router-dom";

import { Card, PersonRow } from "@/components/group-sheet";
import { RoomFace } from "@/components/room-parts";
import { useLive, useRooms } from "@/hooks/use-rooms";
import { useChat } from "@/hooks/use-chat";
import { SheetHead } from "@/pages/rooms";
import { Nothing } from "@/pages/shell";
import { type RoomInfo, type RoomPeople, type Rooms, countsOf } from "@/rooms";

const Sheet = ({ rooms, handle }: { rooms: Rooms; handle: string }) => {
    const { me } = useChat();
    const info = useLive<RoomInfo | null>((tell) => rooms.room(handle, tell), `room.${handle}`);
    const people = useLive<RoomPeople>((tell) => rooms.people(handle, "", tell), `people.${handle}.`);
    if (!info) return <div className="sheet" data-testid="room-info" />;
    return (
        <div className="sheet" data-testid="room-info" data-room={handle}>
            <SheetHead title="Room info" back={`/r/${handle}`} words="Back to the room" />
            <div className="sheet-body">
                <div className="group-top">
                    <RoomFace room={info} size={96} />
                    <h2 className="group-title-words" data-testid="room-info-title">
                        {info.name}
                    </h2>
                    <p className="group-under">
                        <span className="handle">@{info.handle}</span>
                    </p>
                    <p className="room-about">{info.about}</p>
                    <p className="group-under" data-testid="room-info-counts">
                        {countsOf(info)}
                    </p>
                </div>
                <Card heading="Members" data-testid="room-members">
                    {people?.members.map((member) => (
                        <PersonRow key={member.account} data-testid="room-member" data-member={member.account} account={member.account} online={member.here} words={member.name} marks={[me(member.account) ? "You" : "", member.tag ?? ""].filter(Boolean)} />
                    ))}
                </Card>
            </div>
        </div>
    );
};

export const RoomInfoPage = () => {
    const { handle } = useParams();
    const rooms = useRooms();
    if (!rooms || !handle) return <Nothing />;
    return <Sheet key={handle} rooms={rooms} handle={handle} />;
};
