import { relayQuery } from "@/generated/relay.pql";
import { useLiveQuery } from "@/hooks/use-live-query";
import { useSession } from "@/hooks/use-session";
import { countText, timeText } from "@/lib/words";

import { Failed, Hex, Info, NotLive } from "@/components/ui";

const NO_VARIABLES = {};

/**
 * THE RELAY: Ethereum as this network knows it. One live query, which the
 * plugin answers again as the relay's finality moves on and as it takes
 * each header. The live dot is shown only while every change is said (the
 * node tells the plugin, and the relay's own app is told each change);
 * otherwise the answer is as it was read, the mark says so, and a press
 * opens the query anew. NOTHING HERE READS BY ITSELF.
 */
export const RelayScreen = () => {
    const { plugin, times } = useSession();
    const live = useLiveQuery(plugin, "relay", relayQuery, NO_VARIABLES, null);
    const relay = live.data?.relay;
    const isLive = live.followed && relay?.current === true;
    return (
        <>
            <h2>
                <span>
                    {isLive && <span className="live" role="img" aria-label="Live" data-testid="live" />}
                    Ethereum, as this network knows it
                </span>
                <Info to="/about#relay" label="About the relay">
                    The relay follows Ethereum&apos;s own finality. A deposit is proved against one of these blocks.
                </Info>
                {!isLive && <NotLive onRead={live.retry} />}
            </h2>
            {live.error && <Failed words={live.error} onRead={live.retry} />}
            {!relay &&
                !live.error &&
                (live.data ? (
                    <p className="quiet" data-testid="no-relay">
                        The relay has said nothing yet.
                    </p>
                ) : (
                    <p className="quiet" aria-busy="true">
                        Reading the relay…
                    </p>
                ))}
            {relay && (
                <>
                    {relay.paused && (
                        <p className="note" role="status" data-testid="relay-stopped">
                            The relay is stopped: {relay.reason}
                        </p>
                    )}
                    <div className="stat" data-testid="relay-figures">
                        <div>
                            <small>Final slot</small>
                            <b data-testid="slot">{countText(relay.slot)}</b>
                        </div>
                        <div>
                            <small>Its time</small>
                            <b data-testid="slot-time">{timeText(relay.time, times)}</b>
                        </div>
                        <div>
                            <small>Blocks kept</small>
                            <b data-testid="kept">
                                {countText(relay.kept)} of {countText(relay.capacity)}
                            </b>
                        </div>
                        <div>
                            <small>Goes stale</small>
                            <b data-testid="stale-at">{timeText(relay.staleAt, times)}</b>
                        </div>
                    </div>
                    <h2>Blocks as they become final</h2>
                    <div className="card" data-testid="headers">
                        {relay.headers.map((header) => (
                            <div className="hdr" key={`${header.number}`} data-testid="header">
                                <b>{countText(header.number)}</b>
                                <Hex hex={header.hash} />
                            </div>
                        ))}
                        {relay.headers.length === 0 && (
                            <div className="hdr">
                                <small>None yet.</small>
                            </div>
                        )}
                    </div>
                </>
            )}
        </>
    );
};
