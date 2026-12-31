// «Дополнительно» (docs/plans/settings-simple.md): the one fold at the bottom of a settings page or a window. What people
// change stands above it; the rest is inside, and the grey line says what. A page has one fold, never two.

import { createContext, type ComponentChildren } from 'preact';
import { useContext, useEffect, useState } from 'preact/hooks';

import { tr } from '../i18n';
import { KDown } from './icons';
import { Chip } from './parts';
import { useUid } from './uid';
import './areas/more.css';

/** The address or the search asks for a row inside the fold of the page shown: the fold opens by itself. */
export const FoldAsked = createContext(false);

/** The folds a person opened stay open until the panel is loaded again: coming back to a page finds it as it was left. */
const opened = new Set<string>();

/**
 * `id` names the fold (the page's or the window's id), `inside` says what is in it, `changed` how many of its settings are not
 * as they came. `open`: the page itself wants it open (a setup inside is not finished).
 */
export function More({ id, inside, changed = 0, open = false, children }: { id: string; inside: string; changed?: number; open?: boolean; children: ComponentChildren }) {
    const asked = useContext(FoldAsked) || open;
    const [shown, setShown] = useState(asked || opened.has(id));
    const body = useUid();
    useEffect(() => {
        if (asked) setShown(true);
    }, [asked]);
    const flip = () => {
        if (shown) opened.delete(id);
        else opened.add(id);
        setShown(!shown);
    };
    return (
        <section class={`k-more${shown ? ' is-open' : ''}`}>
            <button type="button" class="k-more-head" aria-expanded={shown} aria-controls={body} onClick={flip}>
                <span class="k-more-words">
                    <span class="k-more-title">{tr.kit.fold}</span>
                    <span class="k-more-inside">{inside}</span>
                </span>
                {changed > 0 && <Chip>{tr.kit.foldChanged(changed)}</Chip>}
                <KDown size={16} class="k-more-chev" />
            </button>
            {shown && (
                <div id={body} class="k-more-body">
                    {children}
                </div>
            )}
        </section>
    );
}
