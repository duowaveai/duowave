// The gathered marks of a talk leave for the hub all together (docs/plans/file-marks.md, sections 2 and 3): their small
// pictures first, then one phrase with all of them. What did not go comes back into the list (chat/send.ts).

import { useState } from 'preact/hooks';

import { uploadTalkFile, type TalkAt } from '../api';
import { shotOf, takeDrafts } from '../marks/drafts';
import type { Draft, MarkSent } from '../marks/model';
import { sendLine } from './send';

/** So many pictures go at a time. */
const AT_ONCE = 4;

async function withShots(marks: Array<{ n: number; draft: Draft }>): Promise<MarkSent[]> {
    const sent: MarkSent[] = marks.map(({ draft }) => ({ result: draft.result, version: draft.version, place: draft.place, words: draft.words, answer: draft.answer }));
    const waits = marks.map((_, at) => at);
    const carry = async () => {
        for (let at = waits.shift(); at !== undefined; at = waits.shift()) {
            const shot = shotOf(marks[at].draft.key);
            if (!shot) continue;
            // A picture that did not go costs the mark nothing but itself.
            const held = await uploadTalkFile(new File([shot], `${marks[at].n}.jpg`, { type: 'image/jpeg' }), () => undefined).catch(() => null);
            if (held) sent[at].shot = held.id;
        }
    };
    await Promise.all(Array.from({ length: AT_ONCE }, carry));
    return sent;
}

/** `send`: the marks of `talk` with the general words of the line; what began, by its key in `usePending`. */
export function useSendMarks(talk: string, at: TalkAt): { busy: boolean; send: (marks: Array<{ n: number; draft: Draft }>, general: string) => Promise<number | null> } {
    const [busy, setBusy] = useState(false);
    return {
        busy,
        send: async (marks, general) => {
            if (busy || marks.length === 0) return null;
            setBusy(true);
            try {
                const sent = await withShots(marks);
                takeDrafts(
                    talk,
                    marks.map(({ draft }) => draft.key),
                );
                return sendLine(general, { thread: at.thread, task: at.task }, { marks: { talk, sent, drafts: marks } });
            } finally {
                setBusy(false);
            }
        },
    };
}
