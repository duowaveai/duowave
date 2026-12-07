// Who builds apps (docs/plans/widgets-apps.md, section 10), without the DOM: whether a builder is busy, who builds now,
// and which builder a work of the Workshop belongs to. The screens are connectors.tsx, workshop.tsx and work.tsx.

import type { BuilderView, BuildersView } from '../api';

/** Builds at once that a builder may be given here. */
export const BUILD_PLACES = [1, 2, 3, 4];

/** Busy: every place taken, or not ready (its computer is off, its plan's limit, its program missing). */
export const builderBusy = (builder: BuilderView): boolean => !builder.ready || builder.going >= builder.places;

/** The builder of «Кто строит», when one is picked and still listed. */
export function pickedBuilder(view: BuildersView | null): BuilderView | undefined {
    return view?.builds ? view.builders.find((builder) => builder.id === view.builds) : undefined;
}

/** Whose window shows «Что поручать …?» for apps: a listed builder whose mode is set here (not the Workshop). */
export function buildChoiceOf(view: BuildersView | null, id: string | undefined): BuilderView | undefined {
    const builder = id ? view?.builders.find((entry) => entry.id === id) : undefined;
    return builder && !builder.fixed && builder.kind !== 'workshop' ? builder : undefined;
}

/** The title of a build's builder: an app work keeps it in `system`; none is the Workshop's own. */
export function builderTitleOf(system: string | undefined, view: BuildersView | null, workshop: string): string {
    if (!system || system === 'workshop') return workshop;
    return view?.builders.find((builder) => builder.id === system)?.title ?? system;
}
