import { RotateCw } from "lucide-react";
import {
    type CSSProperties,
    type KeyboardEvent,
    type MouseEvent,
    type ReactNode,
    useEffect,
    useState,
} from "react";

import { Said } from "@/components/balance-groups";
import { TokenIcon } from "@/components/token-icon";

import { useCoin, useRedraw } from "@/hooks/use-coins";
import { useOwnName } from "@/hooks/use-token-list";
import {
    BACK,
    BACK_MS,
    type CoinHalf,
    FRONT,
    LARGE,
    LIST,
    type ShownCoin,
    coinSrc,
    discHue,
    halfLetter,
} from "@/lib/coins";
import { termsUrl } from "@/lib/issuer";

import { cn } from "@shared/lib/utils";
import {
    Dialog,
    DialogContent,
    DialogDescription,
    DialogHeader,
    DialogTitle,
} from "@shared/shadcn/ui/dialog";
import { toast } from "@shared/shadcn/ui/sonner";

// A TOKEN'S COIN, AS THE WALLET'S PAGE DRAWS IT (gofractally/psibase#2848,
// stage B). Two sides: the front is the token's own picture, the back its
// issuer's mark. Each is what the ISSUER'S client plugin drew, where it
// drew one and the wallet's plugin had it asked (lib/coins.ts says the
// rule's page half; the rule itself is the plugin's, client-plugin/src/
// coins.rs); else the wallet's own: the token's uploaded icon or its
// lettered disc in front, the issuer's lettered disc behind.
//
// WHAT HOLDS AN ISSUER'S DRAWING HERE:
// - It is shown ONLY as an image (`Drawing`: one `<img>`, its `src` the
//   drawing's bytes). It is never markup of this page: an SVG shown as an
//   image runs no script and loads nothing from outside itself.
// - THE BOX IS THE WALLET'S. Its size is said in wallet.css by the size's
//   name (`data-size`), the drawing is fitted into it and cut to its
//   circle, and nothing a drawing says of its own size moves anything
//   around it (e2e/coin-guard.mjs shows both, in two browser engines).
// - WHAT THE TOKEN IS, IS SAID BESIDE IT in the wallet's own words (its
//   unique name, always): an issuer WILL draw a coin that looks like
//   another token's, and a drawing's own lettering is in whatever fonts
//   the device has, so no meaning is carried by reading a coin.
//
// A coin that is turned shows its back for `BACK_MS` and then its front
// again: a matter of what is on screen, and nothing is read, asked or
// kept because that time passed.

/** The sizes a coin is drawn at; each is a rule of wallet.css. */
export type CoinSize = "mark" | "arrange" | "row" | "hero" | "large";

/** The size of the letter of the wallet's own disc, at each size. */
const LETTER: Record<CoinSize, string> = {
    mark: "text-[11px]",
    arrange: "text-[13px]",
    row: "text-[15px]",
    hero: "text-xl",
    large: "text-7xl",
};

/** An account an address can be made for: the host has a spelling for it. */
const spelled = (account: string) => account !== "" && !account.startsWith("#");

/**
 * AN ISSUER'S DRAWING, AS AN IMAGE AND NOTHING ELSE. (The attributes are
 * its size where no stylesheet came; wallet.css says its size.)
 */
const Drawing = ({ svg }: { svg: string }) => (
    <img
        src={coinSrc(svg)}
        alt=""
        width={40}
        height={40}
        decoding="async"
        draggable={false}
        data-testid="coin-image"
        className="coin-img"
    />
);

/**
 * ONE HALF OF A COIN THAT IS TWO OTHER TOKENS' (a pool's share): that
 * token's own coin where the wallet's plugin has it, cut to its half; else
 * the wallet's own plain half, in the token's colour, with its letter.
 */
const Half = ({ half, right }: { half: CoinHalf; right?: boolean }) => (
    <span
        className={cn("coin-half", right && "coin-half-right")}
        data-testid="coin-half"
        data-token={half.token}
    >
        {half.svg !== "" ? (
            <Drawing svg={half.svg} />
        ) : (
            <span
                aria-hidden
                className="coin-plain"
                style={{ backgroundColor: `hsl(${discHue(half.token)} 55% 40%)` }}
            >
                <span className="coin-letter">{halfLetter(half)}</span>
            </span>
        )}
    </span>
);

/**
 * ONE SIDE OF A COIN: the issuer's drawing, or the two halves it named
 * (put together by the wallet, under the wallet's own rim), or `children`:
 * the wallet's own picture.
 */
export const CoinFace = ({
    coin,
    back,
    children,
}: {
    coin: ShownCoin | undefined;
    back?: boolean;
    children: ReactNode;
}) => {
    const drawn = coin !== undefined && coin.svg !== "";
    const halves = coin !== undefined && !drawn && coin.halves.length === 2;
    return (
        <span
            className={cn("coin-face", back && "coin-face-back")}
            data-testid={back ? "coin-back" : "coin-front"}
            data-drawn={drawn ? "issuer" : halves ? "halves" : "wallet"}
        >
            {drawn ? (
                <Drawing svg={coin.svg} />
            ) : halves ? (
                <span className="coin-halves">
                    <Half half={coin.halves[0]} />
                    <Half half={coin.halves[1]} right />
                </span>
            ) : (
                children
            )}
        </span>
    );
};

/**
 * The wallet's own mark of an issuer: a disc with the first letter of its
 * name. What a coin's back is, and a group's head, where the issuer's
 * plugin drew none (or was not asked).
 */
export const IssuerDisc = ({ issuer, size }: { issuer: string; size: CoinSize }) => {
    let hue = 0;
    for (const letter of issuer) hue = (hue * 31 + letter.charCodeAt(0)) % 360;
    return (
        <span
            aria-hidden
            className={cn(
                "flex size-full items-center justify-center rounded-full font-semibold text-white",
                LETTER[size],
            )}
            style={{ backgroundColor: `hsl(${hue} 45% 38%)` }}
        >
            {issuer.replace(/^#/, "").charAt(0)}
        </span>
    );
};

/** What a coin is drawn for: a token as the plugin gives it. */
type Token = { id: number; name: string; issuer: string; icon: string };

/** The wallet's own front: the token's uploaded icon, or its lettered disc. */
const OwnFront = ({
    token,
    accepted,
    size,
}: {
    token: Token;
    accepted: boolean;
    size: CoinSize;
}) => (
    <TokenIcon
        tokenId={token.id}
        icon={token.icon}
        accepted={accepted}
        className={cn("size-full", LETTER[size])}
    />
);

/**
 * A COIN THAT DOES NOT TURN: its front, in the wallet's box. (Where a
 * row is being arranged.)
 */
export const CoinFront = ({
    token,
    accepted,
    front,
    size,
    className,
}: {
    token: Token;
    accepted: boolean;
    front: ShownCoin | undefined;
    size: CoinSize;
    className?: string;
}) => (
    <span className={cn("coin", className)} data-testid="coin" data-size={size}>
        <CoinFace coin={front}>
            <OwnFront token={token} accepted={accepted} size={size} />
        </CoinFace>
    </span>
);

/**
 * AN ISSUER'S MARK at the head of its group: the back of one of its
 * coins where its plugin drew it, else the wallet's own disc.
 */
export const IssuerMark = ({
    issuer,
    back,
}: {
    issuer: string;
    back: ShownCoin | undefined;
}) => (
    <span className="coin" data-testid="issuer-mark" data-size="mark" aria-hidden>
        <CoinFace coin={back}>
            <IssuerDisc issuer={issuer} size="mark" />
        </CoinFace>
    </span>
);

/**
 * WHETHER A COIN SHOWS ITS BACK. Turned, it shows its front again after
 * `BACK_MS`: only what is on screen changes; nothing is read, asked or
 * kept because the time passed.
 */
const useTurn = () => {
    const [over, setOver] = useState(false);
    useEffect(() => {
        if (!over) return;
        const timer = window.setTimeout(() => setOver(false), BACK_MS);
        return () => window.clearTimeout(timer);
    }, [over]);
    return [over, setOver] as const;
};

/**
 * A COIN'S BACK, ASKED FOR WHEN THE COIN IS FIRST TURNED and only while
 * its back shows (a back nobody turned to is never asked for). What was
 * answered stays drawn while the coin turns to its front again.
 */
const useBack = (user: string, tokenId: number, detail: number, over: boolean) => {
    const answered = useCoin(over ? user : null, tokenId, BACK, detail);
    const [kept, setKept] = useState<ShownCoin>();
    useEffect(() => {
        if (answered) setKept(answered);
    }, [answered]);
    return answered ?? (kept?.token === tokenId ? kept : undefined);
};

/** A press, or Enter or the space bar, on what is drawn as a button. */
const pressed = (event: MouseEvent | KeyboardEvent) =>
    event.type === "click" ||
    (event as KeyboardEvent).key === "Enter" ||
    (event as KeyboardEvent).key === " ";

/**
 * A COIN IN A LIST: a press turns it to its issuer's side, where it is,
 * and it turns back by itself. (A press on the coin is not a press on the
 * row it is in.)
 */
export const Coin = ({
    user,
    token,
    accepted,
    front,
    size = "row",
    className,
}: {
    user: string;
    token: Token;
    /** The wallet's own picture may be the token's uploaded icon (`iconShownFor`). */
    accepted: boolean;
    /** The front, as the list's one query answered it; undefined: the wallet's own. */
    front: ShownCoin | undefined;
    size?: CoinSize;
    className?: string;
}) => {
    const [over, setOver] = useTurn();
    const back = useBack(user, token.id, LIST, over);
    const turn = (event: MouseEvent | KeyboardEvent) => {
        if (!pressed(event)) return;
        event.preventDefault();
        event.stopPropagation();
        setOver((was) => !was);
    };
    return (
        <span
            role="button"
            tabIndex={0}
            aria-pressed={over}
            aria-label={
                over
                    ? `Issued by @${token.issuer}. Turn the coin back`
                    : "Turn the coin over: who issued it"
            }
            title="Tap to see who issued it"
            data-testid="coin"
            data-size={size}
            data-over={over ? "" : undefined}
            className={cn("coin coin-turns", className)}
            onClick={turn}
            onKeyDown={turn}
        >
            <span className="coin-turn">
                <CoinFace coin={front}>
                    <OwnFront token={token} accepted={accepted} size={size} />
                </CoinFace>
                <CoinFace coin={back} back>
                    <IssuerDisc issuer={token.issuer} size={size} />
                </CoinFace>
            </span>
        </span>
    );
};

/** The address the issuer serves for this token (its terms page), as a link the person opens. */
const IssuerPage = ({ token }: { token: Token }) =>
    spelled(token.issuer) ? (
        <a
            href={termsUrl(token.issuer, token)}
            target="_blank"
            rel="noopener noreferrer"
            className="underline underline-offset-2"
            data-testid="coin-issuer-page"
        >
            <Said text={`@${token.issuer}'s page for this token`} names={[token.issuer]} />
        </a>
    ) : null;

/**
 * THE COIN, LARGE: what a press on the coin at the head of a token's
 * screen opens. The large drawings are asked for here and not before: the
 * front when this opens, the back when the coin is first turned. Under
 * the coin, in the wallet's own words: what the token is called (the
 * person's own name, and always its unique name), who issued it, the way
 * to the issuer's own page for it, and a press that has the coin drawn
 * again.
 */
const CoinView = ({
    user,
    token,
    accepted,
    unique,
    own,
}: {
    user: string;
    token: Token;
    accepted: boolean;
    unique: string;
    own: string;
}) => {
    const [over, setOver] = useTurn();
    const front = useCoin(user, token.id, FRONT, LARGE);
    const back = useBack(user, token.id, LARGE, over);
    const redraw = useRedraw(user);
    const [busy, setBusy] = useState(false);
    const turn = (event: MouseEvent | KeyboardEvent) => {
        if (!pressed(event)) return;
        event.preventDefault();
        setOver((was) => !was);
    };
    const again = () => {
        setBusy(true);
        setOver(false);
        redraw(token.id)
            .catch((error: unknown) =>
                toast.error(
                    error instanceof Error && error.message
                        ? error.message
                        : "The coin could not be drawn again.",
                ),
            )
            .finally(() => setBusy(false));
    };
    return (
        <div className="flex flex-col items-center gap-6 pt-4">
            <span
                role="button"
                tabIndex={0}
                aria-pressed={over}
                aria-label="Turn the coin over"
                data-testid="coin-large"
                data-size="large"
                data-over={over ? "" : undefined}
                className="coin coin-turns"
                // (The ring runs out in the time the back shows.)
                style={{ "--coin-back": `${BACK_MS}ms` } as CSSProperties}
                onClick={turn}
                onKeyDown={turn}
            >
                <span className="coin-turn">
                    <CoinFace coin={front}>
                        <OwnFront token={token} accepted={accepted} size="large" />
                    </CoinFace>
                    <CoinFace coin={back} back>
                        <IssuerDisc issuer={token.issuer} size="large" />
                    </CoinFace>
                </span>
                {/* How long the back still shows: drawn, never counted by the page. */}
                <svg className="coin-ring" viewBox="0 0 100 100" aria-hidden>
                    <circle cx="50" cy="50" r="49" pathLength="100" />
                </svg>
            </span>
            <div className="min-h-24 max-w-sm text-center" data-testid="coin-caption">
                {over ? (
                    <div className="text-lg font-semibold">
                        Issued by{" "}
                        <Said text={`@${token.issuer}`} names={[token.issuer]} />
                    </div>
                ) : (
                    <>
                        <div className="break-words text-lg font-semibold">{own || unique}</div>
                        {own !== "" && (
                            <div className="text-muted-foreground break-all text-[13px]">
                                {unique}
                            </div>
                        )}
                    </>
                )}
                <div className="text-muted-foreground mt-1.5 text-[13.5px]">
                    <IssuerPage token={token} />
                </div>
                <div className="text-muted-foreground mt-3 text-xs">
                    {over
                        ? `Turns back by itself in ${BACK_MS / 1000} seconds`
                        : "Tap the coin to see who issued it"}
                </div>
            </div>
            <button
                type="button"
                disabled={busy}
                title="Asks the issuer's app to draw this coin again"
                data-testid="coin-redraw"
                onClick={again}
                className="text-muted-foreground hover:text-foreground inline-flex items-center gap-1.5 text-xs disabled:opacity-50"
            >
                <RotateCw aria-hidden className="size-3" />
                Draw again
            </button>
        </div>
    );
};

/**
 * THE COIN AT THE HEAD OF A TOKEN'S SCREEN: its front, and a press that
 * opens it large (`CoinView`), where it turns.
 */
export const HeroCoin = ({
    user,
    token,
    accepted,
    unique,
    className,
}: {
    user: string;
    token: Token;
    accepted: boolean;
    /** The token's unique name, as text. */
    unique: string;
    className?: string;
}) => {
    const [open, setOpen] = useState(false);
    const front = useCoin(user, token.id, FRONT, LIST);
    // (The person's own name for it, as the screen's head has it; empty: none.)
    const own = useOwnName(user, token.id).data ?? "";
    return (
        <>
            <button
                type="button"
                aria-label="Look at the coin"
                title="Look at the coin"
                data-testid="coin-open"
                onClick={() => setOpen(true)}
                className={cn(
                    "focus-visible:ring-ring block shrink-0 rounded-full focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-offset-2",
                    className,
                )}
            >
                <span className="coin" data-testid="coin" data-size="hero">
                    <CoinFace coin={front}>
                        <OwnFront token={token} accepted={accepted} size="hero" />
                    </CoinFace>
                </span>
            </button>
            <Dialog open={open} onOpenChange={setOpen}>
                <DialogContent className="sm:max-w-md" data-testid="coin-view">
                    <DialogHeader className="sr-only">
                        <DialogTitle>The coin of {unique}</DialogTitle>
                        <DialogDescription>
                            Its front is the token's own picture, its back its issuer's mark.
                        </DialogDescription>
                    </DialogHeader>
                    {/* (Nothing of the large coin is asked for before it is opened.) */}
                    {open && (
                        <CoinView
                            user={user}
                            token={token}
                            accepted={accepted}
                            unique={unique}
                            own={own}
                        />
                    )}
                </DialogContent>
            </Dialog>
        </>
    );
};
