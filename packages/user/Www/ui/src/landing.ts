// The landing page's moving parts (gofractally/psibase#2422): the stories
// that take turns at the top, the example of an app asking and the user
// deciding, and the parts that arrive as they are scrolled to. Nothing here
// asks the node for anything or keeps anything: the buttons of the example
// change the picture and nothing else.
//
// The page's content policy allows no inline script, so this is the script
// the design carried in its own file, moved here as it was.

const all = <T extends Element = HTMLElement>(selector: string, within: ParentNode = document) =>
    [...within.querySelectorAll<T>(selector)];

/** What the reader has asked of the system: no turning by itself, nothing sliding in. */
const motion = window.matchMedia("(prefers-reduced-motion: reduce)");

// ---------------------------------------------------------------------
// "They ask. You decide.": one tab per app, and under each the questions
// that app would put, each with its answers.

const permissionExample = (landing: HTMLElement) => {
    const tabs = all(".signing-demo-tab", landing);
    const panels = all(".signing-demo-panel", landing);
    const showExample = (index: number, focusTab = false) => {
        tabs.forEach((tab, i) => {
            tab.setAttribute("aria-selected", String(i === index));
            tab.tabIndex = i === index ? 0 : -1;
        });
        panels.forEach((panel, i) => {
            panel.hidden = i !== index;
        });
        if (focusTab) tabs[index].focus();
    };
    tabs.forEach((tab, index) => {
        tab.addEventListener("click", () => showExample(index));
        tab.addEventListener("keydown", (event) => {
            let next = index;
            if (event.key === "ArrowRight") next = (index + 1) % tabs.length;
            else if (event.key === "ArrowLeft") next = (index + tabs.length - 1) % tabs.length;
            else if (event.key === "Home") next = 0;
            else if (event.key === "End") next = tabs.length - 1;
            else return;
            event.preventDefault();
            showExample(next, true);
        });
    });
    for (const grant of all(".signing-grant", landing)) {
        const buttons = all("[data-grant]", grant);
        const status = grant.querySelector<HTMLElement>(".signing-grant-status");
        const revoke = grant.querySelector<HTMLElement>(".signing-revoke");
        if (!status || !revoke) continue;
        for (const button of buttons)
            button.addEventListener("click", () => {
                for (const candidate of buttons) candidate.setAttribute("aria-pressed", String(candidate === button));
                if (button.dataset.grant === "once") status.textContent = "Allowed for one read. No other access.";
                else if (button.dataset.grant === "ongoing") status.textContent = "Allowed until revoked. Read-only access.";
                else status.textContent = "Denied. No data shared.";
                revoke.hidden = button.dataset.grant !== "ongoing";
            });
        revoke.addEventListener("click", () => {
            status.textContent = "Revoked. No data shared.";
            revoke.hidden = true;
            for (const button of buttons) button.setAttribute("aria-pressed", "false");
        });
    }
};

// ---------------------------------------------------------------------
// The stories: one shows at a time and the next takes its place after
// TURN ms. They stand still while the reader has asked for less motion,
// has pressed Pause, has the keyboard in them, has scrolled them away or
// has the tab in the background.

const TURN = 14000;
const LABELS = [
    "The interface is the smart contract",
    "Decentralized interface for decentralized contracts",
    "Your chat app can’t become your wallet",
    "Practical privacy",
    "Go viral, not bankrupt",
    "New life for beloved apps",
    "Use the feature, don’t inherit the code",
];

const stories = (landing: HTMLElement) => {
    const slides = all(".story-slide", landing);
    const tabs = all(".story-tab", landing);
    const tabList = landing.querySelector<HTMLElement>(".story-tabs");
    const carousel = landing.querySelector<HTMLElement>("#story");
    const shell = landing.querySelector<HTMLElement>(".story-shell");
    const progress = landing.querySelector<HTMLElement>(".story-progress");
    const announcement = landing.querySelector<HTMLElement>("#story-announcement");
    const pauseButton = landing.querySelector<HTMLElement>("#pause-story");
    if (!slides.length || !tabList || !carousel || !shell || !progress || !announcement || !pauseButton) return;

    let current = 0;
    let timer: ReturnType<typeof setInterval> | undefined;
    let userPaused = false;
    let focusPaused = false;
    let inView = true;

    const stopTimer = () => {
        if (timer) clearInterval(timer);
        timer = undefined;
        progress.classList.remove("playing");
    };
    const startTimer = () => {
        stopTimer();
        const paused = userPaused || focusPaused;
        pauseButton.textContent = paused ? "Play" : "Pause";
        pauseButton.setAttribute("aria-pressed", String(paused));
        // Showing on the page only: the home view has this one hidden.
        if (paused || !inView || motion.matches || document.hidden || !carousel.offsetParent) return;
        void progress.offsetWidth; // the bar starts over
        progress.classList.add("playing");
        timer = setInterval(() => show((current + 1) % slides.length), TURN);
    };
    const show = (index: number, announce = false, focusTab = false) => {
        current = (index + slides.length) % slides.length;
        slides.forEach((slide, i) => {
            slide.hidden = i !== current;
            slide.classList.toggle("is-active", i === current);
        });
        tabs.forEach((tab, i) => {
            tab.setAttribute("aria-selected", String(i === current));
            tab.tabIndex = i === current ? 0 : -1;
        });
        const tabBounds = tabs[current].getBoundingClientRect();
        const listBounds = tabList.getBoundingClientRect();
        if (tabBounds.left < listBounds.left) tabList.scrollBy({ left: tabBounds.left - listBounds.left - 6, behavior: "smooth" });
        else if (tabBounds.right > listBounds.right) tabList.scrollBy({ left: tabBounds.right - listBounds.right + 6, behavior: "smooth" });
        if (announce) announcement.textContent = LABELS[current];
        if (focusTab) tabs[current].focus();
        startTimer();
    };

    for (const tab of tabs) tab.addEventListener("click", () => show(Number(tab.dataset.index), true, true));
    landing.querySelector("#prev-story")?.addEventListener("click", () => show(current - 1, true));
    landing.querySelector("#next-story")?.addEventListener("click", () => show(current + 1, true));
    pauseButton.addEventListener("click", () => {
        if (userPaused || focusPaused) {
            userPaused = false;
            focusPaused = false;
        } else userPaused = true;
        startTimer();
    });
    carousel.addEventListener("focusin", (event) => {
        if (event.target !== pauseButton) {
            focusPaused = true;
            startTimer();
        }
    });
    carousel.addEventListener("focusout", (event) => {
        if (!carousel.contains(event.relatedTarget as Node | null)) {
            focusPaused = false;
            startTimer();
        }
    });
    document.addEventListener("visibilitychange", startTimer);
    motion.addEventListener("change", startTimer);
    tabList.addEventListener("keydown", (event) => {
        if (event.key === "ArrowRight") {
            event.preventDefault();
            show(current + 1, true, true);
        }
        if (event.key === "ArrowLeft") {
            event.preventDefault();
            show(current - 1, true, true);
        }
    });
    if ("IntersectionObserver" in window)
        // Also told when the view is changed: a hidden view is not in sight.
        new IntersectionObserver(
            ([entry]) => {
                inView = entry.isIntersecting;
                startTimer();
            },
            { threshold: 0.2 },
        ).observe(shell);
    startTimer();
};

// ---------------------------------------------------------------------
// Parts arrive as they are scrolled to; for a reader who asked for less
// motion they are simply there.

const arrivals = (landing: HTMLElement) => {
    const parts = all(".reveal", landing);
    if (!("IntersectionObserver" in window) || motion.matches) {
        for (const el of parts) el.classList.add("visible");
        return;
    }
    const seen = new IntersectionObserver(
        (entries) => {
            for (const entry of entries) {
                if (!entry.isIntersecting) continue;
                entry.target.classList.add("visible");
                seen.unobserve(entry.target);
            }
        },
        { threshold: 0.12 },
    );
    for (const el of parts) seen.observe(el);
};

export const landingPage = () => {
    const landing = document.getElementById("landing");
    if (!landing) return;
    permissionExample(landing);
    stories(landing);
    arrivals(landing);
};
