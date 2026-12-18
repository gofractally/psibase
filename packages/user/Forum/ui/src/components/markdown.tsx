// A POST'S TEXT, AS THE PLUGIN DREW IT. The text is Markdown somebody else wrote; it is read and cleaned in the
// plugin (client-plugin/src/markdown.rs: pulldown-cmark, then ammonia with a short list of what a post may use), and
// what comes back is put here as it is. NOTHING IS PARSED IN THIS PAGE, and no other text is ever set as HTML.
import { memo } from "react";

/**
 * `html`: the plugin's `render` of the post's text (../lib/rendered.ts), and nothing else.
 * `of`: the post it is the text of: words selected in it can be quoted (../lib/quote.ts `chosen`).
 */
export const Markdown = memo(({ html, of }: { html: string; of?: { number: number; author: string } }) => (
    <div className="md" data-quotable={of?.number} data-author={of?.author} dangerouslySetInnerHTML={{ __html: html }} />
));
Markdown.displayName = "Markdown";
