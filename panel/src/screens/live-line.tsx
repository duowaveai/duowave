// The live line (docs/plans/chat-flow.md, section 1): one line that says what is done now and changes in place. It
// stands where the answer will be, then under the words said so far; a task's row says its own the same way.

import type { ComponentChildren } from 'preact';
import { useEffect, useLayoutEffect, useRef, useState } from 'preact/hooks';

import type { Doing } from '../api';
import { LONG_MS, nextMove, wordOfDoing } from '../chat/doing';
import { tr } from '../i18n';
import { KEdit, KFile, KGlobe, KPage, KPlug, KTable, KTasks, type KIcon } from '../kit/icons';
import { tookFor } from '../shell/spans';

/** What stands in the line stays at least this long: a tool that took a moment does not flash by. */
const STEADY_MS = 700;
/** How long the one before is on its way out, as in kit/areas/chat.css. */
const LEAVES_MS = 200;

/** No icon: three dots, for a thought and for what has no word of its own. */
const ICONS: Partial<Record<Doing['kind'], KIcon>> = {
    search: KGlobe,
    fetch: KPage,
    read: KFile,
    edit: KEdit,
    execute: KTable,
    connection: KPlug,
    plan: KTasks,
    write: KEdit,
};

export function doingWords(doing: Doing | undefined, passed: number): string {
    const said = wordOfDoing(doing, passed);
    const words = tr.tasks.doing;
    return said.word === 'fetch' || said.word === 'connection' ? words[said.word](said.of) : words[said.word];
}

/** How long something goes since `since` (this device's clock), drawn again only when the line shows another time. */
export function usePassed(since: number): number {
    const [, draw] = useState(0);
    const passed = Math.max(0, Date.now() - since);
    useEffect(() => {
        const timer = window.setTimeout(() => draw((count) => count + 1), nextMove(passed) + 5);
        return () => window.clearTimeout(timer);
    });
    return passed;
}

/** The newest of a quick row of values, each for `STEADY_MS` at least; the last one always comes. */
function useSteady<T>(value: T, id: string): T {
    const [, draw] = useState(0);
    const shown = useRef({ value, id, at: Date.now() });
    const left = shown.current.id === id ? 0 : shown.current.at + STEADY_MS - Date.now();
    if (left <= 0) shown.current = { value, id, at: shown.current.id === id ? shown.current.at : Date.now() };
    useEffect(() => {
        if (left <= 0) return;
        const timer = window.setTimeout(() => draw((count) => count + 1), left);
        return () => window.clearTimeout(timer);
    });
    return shown.current.value;
}

/** What changes in place: the new one comes while the one before leaves. */
export function Swap({ id, class: cls, children }: { id: string; class: string; children: ComponentChildren }) {
    const now = useRef({ id, children });
    const [gone, setGone] = useState<{ id: string; children: ComponentChildren } | null>(null);
    useLayoutEffect(() => {
        const before = now.current;
        now.current = { id, children };
        if (before.id === id) return;
        setGone(before);
        const timer = window.setTimeout(() => setGone(null), LEAVES_MS);
        return () => window.clearTimeout(timer);
    }, [id]);
    // The same one drawn anew; the one before keeps what it said till it is gone.
    if (now.current.id === id) now.current.children = children;
    return (
        <span class={cls}>
            {gone && gone.id !== id && (
                <span key={`-${gone.id}`} class="is-gone" aria-hidden="true">
                    {gone.children}
                </span>
            )}
            <span key={id}>{children}</span>
        </span>
    );
}

/** The line of an answer that is being made. `since`: when its phrase was sent. */
export function LiveLine({ doing, since }: { doing: Doing | undefined; since: number }) {
    const passed = usePassed(since);
    const kind = doing?.kind ?? 'other';
    const shown = useSteady(doing, `${kind} ${doing?.site ?? ''} ${doing?.name ?? ''}`);
    const Icon = shown && ICONS[shown.kind];
    const words = doingWords(shown, passed);
    return (
        <div class="k-live" role="status">
            <Swap class="k-live-ic" id={Icon ? shown.kind : 'dots'}>
                {Icon ? (
                    <Icon size={18} />
                ) : (
                    <span class="k-live-dots">
                        <i />
                        <i />
                        <i />
                    </span>
                )}
            </Swap>
            <Swap class="k-live-w" id={words}>
                <em>{words}</em>
            </Swap>
            {passed >= LONG_MS && (
                <span class="k-live-t" aria-hidden="true">
                    {tookFor(passed)}
                </span>
            )}
        </div>
    );
}
