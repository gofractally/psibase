import { clientPlugin } from "@psibase/common-lib";

type Decisions = {
    child_question: { args: { id: string }; result: string };
    answer_child: { args: { id: string; allow: boolean }; result: null };
};

/** The caller can choose no words or identities in the approval frame. */
export async function childApproval(page: HTMLElement, id: string) {
    const plugin = clientPlugin<Decisions, Record<string, never>>();
    const title = document.createElement("h1");
    title.textContent = "New child account";
    const text = document.createElement("p");
    const actions = document.createElement("p");
    page.replaceChildren(title, text, actions);
    const failed = () => {
        text.textContent = "This request is unavailable. Close this window and ask again in the app.";
        actions.replaceChildren();
    };
    try {
        text.textContent = await plugin.call("child_question", { id });
        for (const allow of [false, true]) {
            const button = document.createElement("button");
            button.type = "button";
            button.textContent = allow ? "Create child" : "Cancel";
            button.onclick = async () => {
                actions.replaceChildren();
                try {
                    await plugin.call("answer_child", { id, allow });
                    text.textContent = "Return to the app.";
                } catch {
                    failed();
                }
            };
            actions.append(button);
        }
    } catch {
        failed();
    }
}
