// The drafts of «Мастерская» in groups (owner 19.12, sketch design-drafts/workshop-side-sketch, variant Б): «Сейчас» —
// what the agent does or did not finish, and the last ones touched; «Стоят» — installed; «В черновиках» — the rest.
// The newest first in each. No module here imports the API, so the panel's checks can run it.

import type { DraftStage, DraftView } from '../api';

export type DraftGroupId = 'now' | 'installed' | 'parked';

export interface DraftGroup {
    id: DraftGroupId;
    drafts: DraftView[];
}

/** Stages that want a look: the agent works, a try waits, or it did not come out. */
const LIVELY: ReadonlySet<DraftStage> = new Set(['working', 'ready', 'failed', 'unfinished', 'interrupted']);
/** How many of the last touched go to «Сейчас» whatever their stage. */
export const RECENT = 3;

/** The groups in their order, an empty one left out; `query` keeps the drafts whose name or request has it. */
export function draftGroups(drafts: DraftView[], query = ''): DraftGroup[] {
    const words = query.trim().toLowerCase();
    const shown = drafts.filter((draft) => !words || `${draft.title ?? draft.id} ${draft.meta.asked}`.toLowerCase().includes(words));
    const newest = [...shown].sort((a, b) => b.meta.updated - a.meta.updated);
    const recent = new Set(newest.slice(0, RECENT).map((draft) => draft.id));
    const now = newest.filter((draft) => LIVELY.has(draft.meta.stage) || recent.has(draft.id));
    const rest = newest.filter((draft) => !now.includes(draft));
    const groups: DraftGroup[] = [
        { id: 'now', drafts: now },
        { id: 'installed', drafts: rest.filter((draft) => draft.meta.stage === 'installed') },
        { id: 'parked', drafts: rest.filter((draft) => draft.meta.stage !== 'installed') },
    ];
    return groups.filter((group) => group.drafts.length > 0);
}
