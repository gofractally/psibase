import { type EventInfo, date } from "./lib/plugin";

// Original geometric posters. The same edition follows an event into the wallet.
export function Poster({ event: e }: { event: EventInfo }) {
    const edition = Number(e.id % 6n);
    return (
        <div className={"poster ink" + edition} aria-hidden="true">
            <svg viewBox="0 0 360 142" preserveAspectRatio="xMidYMid slice">
                {edition === 5 ? (
                    <g>
                        <circle cx="265" cy="51" r="38" fill="#ffcf75" />
                        <circle cx="282" cy="37" r="35" fill="#29246e" />
                        <path
                            fill="#7566cf"
                            d="M0 143L120 59L189 106L244 78L330 138L360 123V145H0Z"
                        />
                        <path
                            fill="#131656"
                            d="M-10 128L60 99Q144 152 239 111L305 74L370 105V159H-10Z"
                        />
                        {[
                            [118, 23],
                            [162, 41],
                            [219, 74],
                            [207, 14],
                            [325, 44],
                            [88, 83],
                            [182, 81],
                            [145, 105],
                            [332, 108],
                            [238, 125],
                        ].map(([x, y], i) => (
                            <path
                                key={i}
                                fill={i % 2 ? "#ff9272" : "#fff7cd"}
                                transform={
                                    "translate(" +
                                    x +
                                    " " +
                                    y +
                                    ") scale(" +
                                    (i % 3 === 0 ? 1 : 0.55) +
                                    ")"
                                }
                                d="M0 -12Q1 -1 10 0Q1 1 0 12Q-1 1 -10 0Q-1 -1 0 -12"
                            />
                        ))}
                    </g>
                ) : edition === 1 ? (
                    <g>
                        <circle cx="248" cy="74" r="59" fill="#ffb752" />
                        <path
                            d="M0 70 Q80 16 190 105 T410 46 V166 H0Z"
                            fill="#7298ff"
                        />
                        <path
                            d="M0 137 Q74 168 209 103 T390 80 V166 H0Z"
                            fill="#0e1d72"
                        />
                        {Array.from({ length: 8 }, (_, i) => (
                            <path
                                key={i}
                                d="M-20 94 Q40 57 185 128 T410 80"
                                transform={"translate(0 " + i * 6 + ")"}
                                fill="none"
                                stroke="#fff8e5"
                                strokeWidth="2.4"
                            />
                        ))}
                        <path
                            d="M141 12Q142 28 157 29Q142 31 141 46Q139 31 125 29Q139 28 141 12"
                            fill="#fff9ed"
                        />
                    </g>
                ) : edition === 2 ? (
                    <g transform="translate(252 71)">
                        {Array.from({ length: 12 }, (_, i) => (
                            <ellipse
                                key={i}
                                cx="0"
                                cy="-55"
                                rx="18"
                                ry="53"
                                transform={"rotate(" + i * 30 + ")"}
                                fill="#fc654b"
                            />
                        ))}
                        <circle r="42" fill="#282558" />
                        <circle r="26" fill="#ffcb48" />
                    </g>
                ) : edition === 3 ? (
                    <g fill="none" stroke="#acfcbb" strokeWidth="11">
                        {Array.from({ length: 9 }, (_, i) => (
                            <ellipse
                                key={i}
                                cx="232"
                                cy="72"
                                rx={12 + i * 15}
                                ry={8 + i * 8}
                                transform="rotate(-34 232 72)"
                            />
                        ))}
                        <circle
                            cx="310"
                            cy="85"
                            r="21"
                            fill="#f7a9e7"
                            stroke="none"
                        />
                    </g>
                ) : (
                    <g fill="#2e3898" transform="translate(249 72)">
                        {Array.from({ length: 18 }, (_, i) => (
                            <path
                                key={i}
                                transform={"rotate(" + i * 20 + ")"}
                                d="M-6 -16 L-7 -104H14L5 -16Z"
                            />
                        ))}
                        <circle r="35" fill="#ff603c" />
                    </g>
                )}
            </svg>
            <div className="calendar">
                {date(e, { month: "short" })}
                <b>{date(e, { day: "2-digit" })}</b>
            </div>
        </div>
    );
}
