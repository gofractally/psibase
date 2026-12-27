// HOME · THE STAGE UNDER A PANEL OF THE BAR. While a panel of the bar is open (the network's, the account's menu, the
// introduction's) what is under it takes no key and is not read aloud: the stage ITSELF is `inert`, one attribute,
// so the Tab key goes through the bar and the open panel and nowhere else, and a screen reader is given those two and
// nothing of the home screen or of the app beneath. When the panel is put away the attribute goes, and the stage
// answers again.
//
// ONE RULE, CALLED BY BOTH PAGES: Home's page (main.ts `drawPanels`) and the dummy-hooks page (launcher-mock.tsx
// `drawPanel`). In both the bar, what dims the page and the panels stand BEFORE the stage and not inside it: they
// are not made inert by this, and a press beside the panel still puts it away.
//
// It is the stage's own attribute. What makes the stage's CHILDREN inert (a window of the dock's over an app, a sheet
// of the dock's own) is another rule, and is left as it is: a child is reached again only when neither holds.

/** The stage under the bar's panels: inert while one of them is open (`open`), and not while none is. */
export const stageUnderPanel = (stage: HTMLElement, open: boolean): void => {
    stage.toggleAttribute("inert", open);
};
