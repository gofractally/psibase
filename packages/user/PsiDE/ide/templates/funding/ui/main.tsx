import { useEffect, useRef, useState } from "react";
import type { CSSProperties, FormEvent, ReactNode } from "react";
import { createRoot } from "react-dom/client";
import {
  ArrowLeft,
  ArrowUpRight,
  CheckCircle2,
  ChevronRight,
  Plus,
  X,
} from "lucide-react";
import { useFunding, useStory } from "./adapter";
import type { Page } from "./state";
import { brand } from "./config";
import "./style.css";

type Funding = ReturnType<typeof useFunding>;
type State = NonNullable<Funding["state"]>;
type Campaign = State["campaigns"][number];
type Step = "amount" | "review" | "success" | "close";

function Pine({
  x,
  y,
  s = 1,
  fill = "#104d42",
}: {
  x: number;
  y: number;
  s?: number;
  fill?: string;
}) {
  return (
    <g transform={`translate(${x} ${y}) scale(${s})`}>
      <path d="M0 0v-80" stroke="#204934" strokeWidth="6" />
      <path
        d="M0-126 -20-81 -12-82 -30-48 -20-50 -37-13 0-24 35-13 18-49 28-46 11-83 20-81Z"
        fill={fill}
      />
      <path
        d="M0-126 0-24 35-13 18-49 28-46 11-83 20-81Z"
        fill="#042e33"
        opacity=".25"
      />
    </g>
  );
}

function School() {
  return (
    <>
      <path d="M130 275V173h260v102" fill="#f5ae63" />
      <path d="M92 187l76-74h179l67 74z" fill="#c3432f" />
      {[0, 1, 2, 3, 4].map((n) => (
        <path
          key={n}
          d={`M${154 - 13 * n} ${126 + 13 * n}h203`}
          stroke="#e97145"
          strokeWidth="3"
        />
      ))}
      {[147, 184, 323, 360].map((x) => (
        <g key={x} transform={`translate(${x} 207)`}>
          <rect
            width="25"
            height="41"
            fill="#194249"
            stroke="#ffebb5"
            strokeWidth="5"
          />
          <path d="M13 0v41M0 15h25" stroke="#ffebb5" strokeWidth="3" />
        </g>
      ))}
      <path fill="#fbedc5" d="M213 278V158l52-44 52 44v120zM246 125V78h38v48" />
      <path fill="#183e40" d="M255 111V95a10 10 0 0 1 20 0v16z" />
      <path
        d="M237 79l28-27 28 27zM199 166l66-56 66 56h-17l-49-41-50 41z"
        fill="#9b3227"
      />
      <circle
        cx="265"
        cy="167"
        r="15"
        fill="#fff6db"
        stroke="#cd592c"
        strokeWidth="4"
      />
      <path d="M265 157v10l7 5" fill="none" stroke="#244944" strokeWidth="3" />
      <path d="M239 278v-76h52v76" fill="#15413e" />
      <path d="M265 208v69M239 227h52" stroke="#ffb363" strokeWidth="3" />
      <path d="M224 274h82l24 18H204z" fill="#e4ac71" />
      <path d="M265 55V23" stroke="#1a4c44" strokeWidth="3" />
      <path d="M266 23q18 0 36 9l-36 9" fill="#dc5231" />
      <path
        d="M227 291q5 16-64 39t-24 58h180q-69-22-33-40t15-57"
        fill="#f7cf84"
      />
    </>
  );
}

function Orchard() {
  return (
    <>
      <path d="M0 228Q180 144 600 245V360H0Z" fill="#edaf4b" />
      {[0, 1, 2, 3, 4, 5].map((i) => (
        <path
          key={i}
          d={`M${90 + i * 85} 390Q${140 + i * 70} 242 336 211`}
          stroke="#d78938"
          fill="none"
          strokeWidth="7"
        />
      ))}
      {[
        [430, 270, 0.83],
        [519, 277, 0.58],
        [235, 288, 1],
        [96, 316, 1.36],
      ].map(([x, y, s], i) => (
        <g key={x} transform={`translate(${x} ${y}) scale(${s})`}>
          <path d="M-4-90l21 95H-4L-12-90" fill="#583124" />
          <path
            d="M-18-51Q-83-40-70-102Q-102-142-54-156Q-45-211 3-191Q48-211 51-166Q96-139 67-103Q87-59 35-63Q18-35-18-51"
            fill={i % 2 ? "#145f43" : "#457f42"}
          />
          <path
            d="M4 0L-4-130M0-57l36-54M0-76l-36-44"
            stroke="#5d3d27"
            fill="none"
            strokeWidth="5"
          />
          {[
            [-42, -139],
            [13, -154],
            [-22, -81],
            [46, -88],
            [4, -111],
            [-54, -100],
            [45, -143],
            [-20, -165],
          ].map(([dx, dy]) => (
            <g key={dx}>
              <circle cx={dx} cy={dy} r="10" fill="#ff8845" />
              <circle cx={dx - 3} cy={dy - 3} r="4" fill="#ffda7a" />
            </g>
          ))}
        </g>
      ))}
    </>
  );
}

function Clinic() {
  return (
    <>
      <path d="M0 274Q251 232 600 295v65H0" fill="#e6b699" />
      <path
        d="M125 274Q451 278 339 337Q282 357 304 366h127Q489 287 600 303L600 359H0v-65"
        fill="#f9d798"
      />
      <g transform="translate(153 150)">
        <path d="M0 103V13Q0 0 15 0h145q15 0 15 15v100H0" fill="#fdf3d3" />
        <path d="M170 115V38h54l35 46v31z" fill="#f47949" />
        <path d="M183 49h35l20 30h-55z" fill="#23455a" />
        <path d="M0 90H258v10H0Z" fill="#14736a" />
        <path d="M68 18v19H49v22h19v19h23V59h19V37H91V18" fill="#d9453c" />
        {[44, 204].map((x) => (
          <g key={x}>
            <circle cx={x} cy="116" r="25" fill="#1d3941" />
            <circle cx={x} cy="116" r="12" fill="#d3ddd2" />
          </g>
        ))}
      </g>
    </>
  );
}

function Art({ title }: { title: string }) {
  const school = /school|roof|library|classroom/i.test(title);
  const clinic = /clinic|health|medical/i.test(title);
  return (
    <svg
      aria-hidden="true"
      className="poster"
      viewBox="0 0 600 360"
      preserveAspectRatio="xMidYMid slice"
    >
      <rect
        width="600"
        height="360"
        fill={clinic ? "#c8c6ff" : school ? "#ffce98" : "#abd6d8"}
      />
      <circle cx="429" cy="111" r="78" fill="#fff1ae" />
      <g fill="#fff9dc">
        <path d="M-20 79Q-5 57 19 63Q52 26 77 60Q112 41 126 70Q152 69 165 79Z" />
        <path d="M400 86q25-27 53-12q13-31 48-19q30-50 71 2q37-2 52 29" />
      </g>
      <path
        d="M0 157L134 71l130 112L411 99l127 45 62-66v183H0"
        fill={clinic ? "#8f78b5" : "#e79861"}
      />
      <path
        d="M0 136l96-28 193 113 108-73 52 14 53-46 98 54v90H0"
        fill={clinic ? "#596e96" : "#93a16b"}
      />
      <path d="M0 147q148 0 260 81Q454 169 600 148v133H0" fill="#407b6b" />
      <path d="M0 260Q176 200 600 240v120H0" fill="#b8c766" />
      <Pine x={71} y={252} s={1.2} />
      <Pine x={127} y={249} s={0.7} fill="#236959" />
      <Pine x={518} y={258} s={1.45} fill="#276853" />
      <Pine x={451} y={245} s={0.76} />
      {school ? <School /> : clinic ? <Clinic /> : <Orchard />}
      <g fill="none" stroke="#23483c" strokeWidth="3" strokeLinecap="round">
        <path d="M339 78q10-2 18 7q4-13 15-15M369 47q7-1 12 5q4-10 13-10M315 53q7-1 11 6q6-9 14-9" />
      </g>
      <path
        d="M0 302Q67 254 182 315Q104 337 94 360H0M600 239Q558 277 449 284Q335 291 301 360H600"
        fill="#588443"
      />
      <path
        d="M0 243Q47 212 75 264Q138 254 129 307Q196 309 192 363H0M600 230Q523 196 511 256Q450 234 439 295Q357 284 352 360H600"
        fill="#105242"
      />
      {[40, 77, 133, 432, 477, 510, 542, 571].map((x, i) => (
        <g
          key={x}
          transform={`translate(${x} ${i % 2 ? 320 : 358}) rotate(${i % 2 ? 17 : -13})`}
        >
          <path
            d="M0 0Q-4-34 4-60"
            fill="none"
            stroke="#a8be6d"
            strokeWidth="3"
          />
          <path
            d="M0-13Q-23-13-24-34Q-6-32 0-13M1-24Q20-24 24-50Q6-43 1-24"
            fill="#94b654"
          />
          {[0, 72, 144, 216, 288].map((a) => (
            <ellipse
              key={a}
              cx="3"
              cy="-63"
              rx="4.8"
              ry="8"
              transform={`rotate(${a} 3 -56)`}
              fill={i % 2 ? "#ffa44e" : "#fff2bb"}
            />
          ))}
          <circle cx="3" cy="-56" r="5" fill="#e36937" />
        </g>
      ))}
    </svg>
  );
}

function units(raw: string, precision: number) {
  const parts = raw.trim().match(/^(\d+)(?:\.(\d+))?$/);
  if (!parts || (parts[2]?.length || 0) > precision) return 0;
  const amount = Number(parts[1] + (parts[2] || "").padEnd(precision, "0"));
  return Number.isSafeInteger(amount) ? amount : 0;
}
function number(amount: number, p: number) {
  return (amount / 10 ** p).toLocaleString("en-US", {
    maximumFractionDigits: p,
  });
}
function money(amount: number, p: number) {
  return number(amount, p) + " PSI";
}
function Meter({ c, p }: { c: Campaign; p: number }) {
  const ratio = Math.min(100, Math.floor((c.raised * 100) / c.goal));
  return (
    <div className="meter">
      <div className="money">
        <strong>{money(c.raised, p)}</strong>
        <span>of {money(c.goal, p)}</span>
      </div>
      <div
        className="track"
        role="progressbar"
        aria-label="Funding"
        aria-valuenow={ratio}
        aria-valuemin={0}
        aria-valuemax={100}
      >
        <i style={{ width: ratio + "%" }} />
      </div>
      <div className="line">
        <span>{ratio}% funded</span>
        <span>
          {c.raised >= c.goal
            ? "Goal met"
            : c.closed
              ? "Closed"
              : money(c.goal - c.raised, p) + " to go"}
        </span>
      </div>
    </div>
  );
}

function Dialog({
  children,
  dismiss,
  busy,
}: {
  children: ReactNode;
  dismiss: () => void;
  busy: boolean;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const el = ref.current!;
    el.showModal();
    return () => el.close();
  }, []);
  return (
    <dialog
      ref={ref}
      aria-labelledby="action-heading"
      onCancel={(e) => {
        e.preventDefault();
        if (!busy) dismiss();
      }}
    >
      <button
        className="dismiss ghost"
        disabled={busy}
        onClick={dismiss}
        aria-label="Dismiss"
      >
        <X />
      </button>
      {children}
    </dialog>
  );
}

function Editor({
  fund,
  back,
  created,
}: {
  fund: Funding;
  back: () => void;
  created: () => void;
}) {
  const [title, setTitle] = useState(""),
    [story, setStory] = useState(""),
    [goal, setGoal] = useState("");
  const [problem, setProblem] = useState(""),
    [busy, setBusy] = useState(false);
  const state = fund.state!;
  const bytes = new TextEncoder().encode(story.trim()).length;
  async function submit(e: FormEvent) {
    e.preventDefault();
    if (busy || fund.pending) return;
    const p = state.precision,
      amount = units(goal, p);
    if (!title.trim() || new TextEncoder().encode(title.trim()).length > 80)
      return setProblem("Give your campaign a title of up to 80 bytes.");
    if (!story.trim() || bytes > 2000)
      return setProblem("Tell your story in up to 2,000 bytes.");
    if (!amount || amount < 0.01 * 10 ** p || amount > 1e6 * 10 ** p)
      return setProblem(
        "Set a goal between 0.01 and 1,000,000 PSI with up to " +
          p +
          " decimal places.",
      );
    setBusy(true);
    setProblem("");
    try {
      await fund.create(title.trim(), story.trim(), amount);
      created();
    } catch (err) {
      setProblem(
        err instanceof Error
          ? err.message
          : "The campaign could not be created.",
      );
    } finally {
      setBusy(false);
    }
  }
  return (
    <section className="editor">
      <p className="kicker">By @{state.user}</p>
      <h1>Start a campaign</h1>
      <p>
        {state.preview
          ? "This local campaign uses test funds. Switch accounts to see how other donors use it."
          : "Your campaign and its story will be public. Leave out private details."}
      </p>
      <form onSubmit={submit}>
        <fieldset disabled={busy || fund.pending}>
          <label>
            Campaign title
            <input
              id="title"
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              maxLength={80}
              required
              placeholder="A playground for Mill Street"
            />
          </label>
          <label>
            Funding goal in PSI
            <input
              id="goal"
              inputMode="decimal"
              value={goal}
              onChange={(e) => setGoal(e.target.value)}
              maxLength={24}
              required
              placeholder="500"
            />
          </label>
          <label>
            Story
            <textarea
              id="story"
              rows={6}
              value={story}
              onChange={(e) => setStory(e.target.value)}
              maxLength={2000}
              required
              placeholder="Who will benefit? What will the funds pay for?"
            />
          </label>
          <small>{bytes.toLocaleString("en-US")} of 2,000 bytes</small>
          {problem && (
            <p className="error" role="alert">
              {problem}
            </p>
          )}
          <div className="actions">
            <button id="create">
              {busy
                ? "Creating…"
                : state.preview
                  ? "Create in preview"
                  : "Create campaign"}
            </button>
            <button type="button" className="ghost" onClick={back}>
              Cancel
            </button>
          </div>
        </fieldset>
      </form>
    </section>
  );
}

function Workspace({
  fund,
  page,
  navigate,
  cursor,
  newer,
  older,
}: {
  fund: Funding;
  page: Page;
  navigate: (page: Page) => void;
  cursor: number;
  newer: () => void;
  older: (id: number) => void;
}) {
  const state = fund.state!,
    { user, preview, balance, precision: p, campaigns, receipts } = state;
  const [selection, setSelection] = useState<Campaign | null>(null);
  const [step, setStep] = useState<Step>("amount"),
    [gift, setGift] = useState("5");
  const [busy, setBusy] = useState(false),
    [problem, setProblem] = useState(""),
    [notice, setNotice] = useState("");
  const waiting = busy || fund.pending;
  const find = (id: number) => campaigns.find((c) => c.id === id);
  const detail = typeof page === "number" ? find(page) : null;
  const story = useStory(detail?.id);
  const selectedStory =
    detail && "story" in detail && typeof detail.story === "string"
      ? detail.story
      : story;
  const campaign = selection && (find(selection.id) ?? selection);
  const value = units(gift, p);
  const shown =
    preview && page === "My campaigns"
      ? campaigns.filter((c) => c.owner === user)
      : campaigns;
  const donations = preview
    ? receipts.filter((r) => r.donor === user)
    : receipts;
  const visibleRows = page === "Receipts" ? donations : shown;
  function visit(to: Page) {
    navigate(to);
    setNotice("");
    setSelection(null);
    window.scrollTo(0, 0);
  }
  function open(c: Campaign, mode: Step) {
    setProblem("");
    setSelection(c);
    setStep(mode);
    const initial = Math.min(
      5 * 10 ** p,
      c.goal - c.raised,
      balance ?? Infinity,
    );
    setGift(initial > 0 ? number(initial, p).replace(/,/g, "") : "");
  }
  function invalid(c: Campaign) {
    if (!find(c.id) || c.closed || c.raised >= c.goal)
      return "This campaign is closed.";
    if (c.owner !== selection?.owner || c.title !== selection?.title)
      return "The campaign changed. Please open it again.";
    if (!user) return "Sign in to give.";
    if (step === "close")
      return user === c.owner
        ? ""
        : "Only the organizer can close this campaign.";
    if (c.owner === user) return "You cannot donate to your own campaign.";
    if (!value || value > 1e6 * 10 ** p)
      return (
        "Enter a positive amount up to 1,000,000 PSI with at most " +
        p +
        " decimal places."
      );
    if (value > c.goal - c.raised)
      return (
        "Choose up to " + money(c.goal - c.raised, p) + " to meet this goal."
      );
    if (balance !== null && value > balance)
      return "This amount exceeds your available balance.";
    return "";
  }
  async function act() {
    if (!campaign || waiting) return;
    const reason = invalid(campaign);
    setProblem(reason);
    if (reason) return;
    if (step === "amount") {
      setStep("review");
      return;
    }
    setBusy(true);
    try {
      if (step === "close") {
        await fund.close(campaign.id);
        setSelection(null);
        setNotice("Campaign closed.");
      } else if (step === "review") {
        await fund.donate(campaign.id, value);
        setStep("success");
      }
    } catch (err) {
      setProblem(
        err instanceof Error
          ? err.message
          : "The request did not complete. Check your receipts before retrying.",
      );
    } finally {
      setBusy(false);
    }
  }
  function actions(c: Campaign, showLink = true) {
    const active = !c.closed && c.raised < c.goal;
    return (
      <div className="actions">
        {active && user && user !== c.owner && (
          <button
            id={"give-" + c.id}
            disabled={waiting}
            onClick={() => open(c, "amount")}
          >
            Donate <ArrowUpRight />
          </button>
        )}
        {showLink && (
          <button
            id={"view-" + c.id}
            className={active && user && user !== c.owner ? "ghost" : ""}
            onClick={() => visit(c.id)}
          >
            Read story <ChevronRight />
          </button>
        )}
        {active && user === c.owner && (
          <button
            id={"close-" + c.id}
            className="ghost warning"
            disabled={waiting}
            onClick={() => open(c, "close")}
          >
            Close campaign
          </button>
        )}
        {active && !user && <small>Sign in through Home to give.</small>}
      </div>
    );
  }
  function card(c: Campaign, featured: boolean) {
    return (
      <article
        className={featured ? "campaign feature" : "campaign"}
        key={c.id}
      >
        <button
          className="picture"
          aria-label={"Read about " + c.title}
          onClick={() => visit(c.id)}
        >
          <Art title={c.title} />
          {featured && (
            <span className="badge">{c.closed ? "Closed" : "In focus"}</span>
          )}
        </button>
        <div className="copy">
          <p className="kicker">By @{c.owner}</p>
          <h2>{c.title}</h2>

          <Meter c={c} p={p} />
          {actions(c)}
        </div>
      </article>
    );
  }
  const tab = (title: Page) => (
    <button
      className="tab"
      key={title}
      aria-current={page === title ? "page" : undefined}
      id={
        title === "Discover"
          ? "discover"
          : title === "Receipts"
            ? "receipts"
            : "mine"
      }
      onClick={() => visit(title)}
    >
      {title}
    </button>
  );
  const start = (
    <button id="new" disabled={waiting || !user} onClick={() => visit("Start")}>
      <Plus /> Start a campaign
    </button>
  );
  return (
    <>
      {preview && (
        <div className="preview">
          <div className="wrap">
            <span id="mode">Local preview</span>
            <div role="group" aria-label="Test account">
              {["alice", "bob"].map((who) => (
                <button
                  key={who}
                  id={"switch-" + who}
                  disabled={waiting}
                  aria-pressed={who === user}
                  onClick={() => who !== user && fund.switchAccount(who)}
                >
                  @<span id={who === user ? "account" : undefined}>{who}</span>
                </button>
              ))}
            </div>
            <span
              className="balance"
              data-value={balance === null ? "" : money(balance, p)}
            >
              {balance === null
                ? "Test funds"
                : money(balance, p) + " test balance"}
            </span>
          </div>
        </div>
      )}
      <header>
        <div className="wrap">
          <nav aria-label="Campaigns">
            {tab("Discover")}
            {tab("My campaigns")}
            {tab("Receipts")}
          </nav>
          {page !== "Start" && start}
        </div>
      </header>
      <main className="wrap">
        {fund.error && (
          <p className="error" role="alert">
            {fund.error}
          </p>
        )}
        {notice && (
          <p className="notice" role="status">
            {notice}
          </p>
        )}
        {page === "Start" ? (
          <Editor
            fund={fund}
            back={() => visit("Discover")}
            created={() => {
              visit("My campaigns");
              setNotice("Campaign submitted.");
            }}
          />
        ) : typeof page === "number" ? (
          <>
            <button
              className="back ghost"
              id="back"
              onClick={() => visit("Discover")}
            >
              <ArrowLeft /> All campaigns
            </button>
            {detail ? (
              <article className="detail">
                <div className="picture">
                  <Art title={detail.title} />
                </div>
                <aside>
                  <p className="kicker">By @{detail.owner}</p>
                  <h1>{detail.title}</h1>
                  <Meter c={detail} p={p} />
                  {actions(detail, false)}
                </aside>
                <div className="story">
                  <h2>The story</h2>
                  <p>{selectedStory}</p>
                </div>
              </article>
            ) : (
              <p>Campaign unavailable.</p>
            )}
          </>
        ) : page === "Receipts" ? (
          <>
            <h1 className="intro">My receipts</h1>
            {donations.length ? (
              <ul className="rows">
                {donations.map((r) => (
                  <li key={r.id}>
                    <button className="row" onClick={() => visit(r.campaign)}>
                      <div>
                        <small>
                          Receipt #{r.id} {preview ? "· Test gift" : ""}
                        </small>
                        <h3>
                          {r.title ??
                            find(r.campaign)?.title ??
                            "Campaign #" + r.campaign}
                        </h3>
                      </div>
                      <strong>{money(r.amount, p)}</strong>
                      <ChevronRight />
                    </button>
                  </li>
                ))}
              </ul>
            ) : (
              <p className="empty">No receipts on this page.</p>
            )}
          </>
        ) : (
          <>
            <h1 className="intro" id="mission">
              {page === "Discover" ? brand.tagline : "My campaigns"}
            </h1>
            {!shown.length ? (
              <p className="empty">
                {cursor > 0
                  ? "No older campaigns."
                  : page === "My campaigns"
                    ? "You haven’t started a campaign yet."
                    : "No campaigns yet. Start the first one."}
              </p>
            ) : (
              <>
                {card(shown[0], true)}
                {shown.length > 1 && (
                  <>
                    <h2 className="more">
                      {page === "Discover"
                        ? "More campaigns"
                        : "Your other campaigns"}
                    </h2>
                    <div className="grid">
                      {shown.slice(1).map((c) => card(c, false))}
                    </div>
                  </>
                )}
              </>
            )}
          </>
        )}
        {typeof page !== "number" &&
          page !== "Start" &&
          !preview &&
          (cursor > 0 || visibleRows.length === 64) && (
            <nav className="actions" aria-label="Result pages">
              {cursor > 0 && (
                <button className="ghost" id="newer" onClick={newer}>
                  Newer
                </button>
              )}
              {visibleRows.length === 64 && visibleRows[63].id > 1 && (
                <button id="older" onClick={() => older(visibleRows[63].id)}>
                  Older
                </button>
              )}
            </nav>
          )}
      </main>
      {campaign && (
        <Dialog dismiss={() => setSelection(null)} busy={waiting}>
          <p className="kicker">
            {preview ? "Test funds" : "PSI"} · @{user}
          </p>
          {step === "success" ? (
            <>
              <CheckCircle2 className="check" />
              <h2 id="action-heading">
                <span id="success">Donation submitted</span>
              </h2>
              <p>
                {money(value, p)} for {campaign.title}.{" "}
                {preview
                  ? "This gift used test funds only."
                  : "Check Receipts for the recorded payment."}
              </p>
              <div className="actions">
                <button id="done" onClick={() => setSelection(null)}>
                  Done
                </button>
                <button className="ghost" onClick={() => visit("Receipts")}>
                  My receipts
                </button>
              </div>
            </>
          ) : (
            <>
              <h2 id="action-heading">
                {step === "close"
                  ? "Close campaign?"
                  : step === "review"
                    ? "Review donation"
                    : "Your donation"}
              </h2>
              <p>
                {campaign.title} · @{campaign.owner}
              </p>
              {step === "amount" ? (
                <form
                  onSubmit={(e) => {
                    e.preventDefault();
                    act();
                  }}
                >
                  <fieldset disabled={waiting}>
                    <label>
                      Amount in PSI
                      <input
                        id="amount"
                        inputMode="decimal"
                        maxLength={24}
                        value={gift}
                        onChange={(e) => {
                          setProblem("");
                          setGift(e.target.value);
                        }}
                      />
                    </label>
                    <div className="choices">
                      {brand.gifts.map((n) => (
                        <button
                          type="button"
                          className="ghost"
                          key={n}
                          aria-pressed={value === n * 10 ** p}
                          disabled={
                            n * 10 ** p >
                            Math.min(
                              campaign.goal - campaign.raised,
                              balance ?? Infinity,
                            )
                          }
                          onClick={() => {
                            setGift(String(n));
                            setProblem("");
                          }}
                        >
                          {n}
                        </button>
                      ))}
                    </div>
                    <small>
                      {money(campaign.goal - campaign.raised, p)} left to raise
                      {balance !== null &&
                        " · " + money(balance, p) + " available"}
                    </small>
                    {problem && (
                      <p role="alert" className="error">
                        {problem}
                      </p>
                    )}
                    <div className="actions">
                      <button id="review">Review donation</button>
                      <button
                        className="ghost"
                        type="button"
                        onClick={() => setSelection(null)}
                      >
                        Cancel
                      </button>
                    </div>
                  </fieldset>
                </form>
              ) : (
                <>
                  {step === "review" ? (
                    <>
                      <strong id="total">{money(value, p)}</strong>
                      <p>
                        {preview
                          ? "Only the local test balance will change."
                          : "Your account and gift amount will appear on a public receipt. Your wallet will process the payment."}
                      </p>
                    </>
                  ) : (
                    <p>New donations will stop. This cannot be undone.</p>
                  )}
                  {problem && (
                    <p role="alert" className="error">
                      {problem}
                    </p>
                  )}
                  <div className="actions">
                    <button id="confirm" disabled={waiting} onClick={act}>
                      {busy
                        ? "Submitting…"
                        : step === "close"
                          ? "Confirm closure"
                          : preview
                            ? "Confirm test gift"
                            : "Confirm donation"}
                    </button>
                    <button
                      id="cancel"
                      className="ghost"
                      disabled={waiting}
                      onClick={() => setSelection(null)}
                    >
                      Cancel
                    </button>
                  </div>
                </>
              )}
            </>
          )}
        </Dialog>
      )}
    </>
  );
}

function App() {
  const [page, setPage] = useState<Page>("Discover");
  const [cursors, setCursors] = useState<number[]>([0]);
  const cursor = cursors[cursors.length - 1];
  const fund = useFunding(page, cursor);
  const previousUser = useRef<string | undefined>(undefined);
  const user = fund.state?.user;
  useEffect(() => {
    if (user === undefined) return;
    if (previousUser.current !== undefined && previousUser.current !== user) {
      setPage("Discover");
      setCursors([0]);
    }
    previousUser.current = user;
  }, [user]);
  const navigate = (to: Page) => {
    setPage(to);
    setCursors([0]);
  };
  const newer = () => {
    setCursors((c) => c.slice(0, -1));
    window.scrollTo(0, 0);
  };
  const older = (id: number) => {
    setCursors((c) => [...c, id]);
    window.scrollTo(0, 0);
  };
  return (
    <div style={{ "--accent": brand.accent } as CSSProperties}>
      {fund.state ? (
        <Workspace
          fund={fund}
          key={fund.state.user}
          page={page}
          navigate={navigate}
          cursor={cursor}
          newer={newer}
          older={older}
        />
      ) : (
        <main className="wrap empty">
          <p role="status">{fund.error || "Loading campaigns…"}</p>
        </main>
      )}
    </div>
  );
}

createRoot(document.getElementById("root")!).render(<App />);
