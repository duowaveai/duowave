// An answer streamed into the chat, put together (chat/send.ts). A phrase comes cleaned for a voice (`text`) and, from
// a gateway that knows it, with the model's text it was cut from (`written`): line breaks, spaces and Markdown kept.
// The written pieces join as they are, so the chat draws the paragraphs, lists and code the model wrote; a phrase
// without one (an older gateway, a phrase said apart from the model's text) joins with a space, as before. No DOM
// here: scripts/panel-check.ts reads it with node.

/** The answer so far with the next phrase. */
export function withPhrase(answer: string, text: string, written?: string): string {
    if (written !== undefined) return answer + written;
    if (!answer) return text;
    return /\s$/.test(answer) ? answer + text : `${answer} ${text}`;
}

/** The whole answer when it is done: as written when the hub says so, else its spoken words, else what came. */
export function doneAnswer(answer: string, said?: string, written?: string): string {
    return written || said || answer;
}
