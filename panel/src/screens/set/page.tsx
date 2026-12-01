// The shape of every settings page (docs/plans/one-interface.md, stage 6): the big light title, one line under it,
// then sections of rows. Pages that are not drawn on the canvas take the same shape.

import type { ComponentChildren } from 'preact';

import { tr } from '../../i18n';
import { PageHead } from '../../kit/parts';
import type { SetPageId } from './pages';

export function SetPage({ id, lead, end, children }: { id: SetPageId; lead?: ComponentChildren; end?: ComponentChildren; children: ComponentChildren }) {
    const text = tr.one.pages[id];
    return (
        <div class="k-page">
            <PageHead title={text.title} lead={lead ?? text.lead} end={end} />
            {children}
        </div>
    );
}
