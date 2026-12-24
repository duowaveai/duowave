// The page of anything the catalog holds (docs/plans/app-windows.md): one component, whatever it is and whatever state
// it is in. It is opened from «Каталог», from «Мои», and by itself (host.tsx); each kind lays its page out in its own file.

import type { SetView } from '../api';
import { wordOf } from '../magicplace/called';
import { PackagePage } from './app';
import { CharacterPage } from './character';
import { type Given, usePage } from './model';
import { SetPage } from './set';
import { Reading } from './shared';
import { WordPage } from './word';

export interface AppPageProps {
    id: string;
    /** The home's centre it stands at, through this computer; none: this hub. */
    station?: string;
    /** Its name while nothing else is known. */
    title?: string;
    given?: Given;
    onClose: () => void;
    /** It was removed here: whoever opened the page from the list of what stands closes it. */
    onRemoved?: () => void;
}

const NOTHING: Given = {};

export function AppPage({ id, station, title, given = NOTHING, onClose, onRemoved }: AppPageProps) {
    const page = usePage({ id, station, given, title });
    const props = { page, onClose, onRemoved };
    const set: SetView | null = given.set ?? null;
    // A character of the hub itself has no package: its page asks the characters.
    if (page.kind === 'character' || given.character) return <CharacterPage {...props} />;
    if (!page.entry && !page.view && !set) return <Reading page={page} onClose={onClose} />;
    if (page.kind === 'set') return <SetPage {...props} home={set} />;
    const word = page.view?.word?.title ?? page.entry?.word;
    if (wordOf({ title: page.title, permissions: page.view?.permissions ?? page.entry?.permissions, word })) return <WordPage {...props} />;
    return <PackagePage {...props} />;
}
