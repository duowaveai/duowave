// One onboarding → «Ещё можно» → «Звать по слову» (docs/plans/simpler-hub.md, decisions 26 and 37). Only in the app on
// this computer, and only when a word is in the build, in the catalog, or already on. The card has a switch:
// - on with a word app here: it is chosen and the computer listens for it (`PUT /api/v1/talk/voice {word}`);
// - on with the word only in the catalog: it is installed, then the same (the card says what it downloads);
// - off: the computer stops listening for the word.
// The word's name comes from its app: no word is written in the code or the texts. The card warns that the
// microphone stays on and carries the experiment mark.

import { useEffect, useState } from 'preact/hooks';

import { api, problemOf } from '../../api';
import { tr } from '../../i18n';
import { ACTIVATOR } from '../../magicplace/filters';
import { sizeText } from '../../ui/needs';
import { readAppVoice, useAppVoice } from '../../voice/app-voice';
import { chooseWord, useCallWords } from '../call-words';
import { notePick } from './record';

/** The first word app in the catalog: its id, its word and what it downloads. */
function useCatalogWord(wanted: boolean): { id: string; word: string; sizeMb: number | null } | null {
    const [found, setFound] = useState<{ id: string; word: string; sizeMb: number | null } | null>(null);
    useEffect(() => {
        if (!wanted) return;
        let alive = true;
        api.packagesCatalog().then(
            (view) => {
                const entry = view.packages.find((pkg) => (pkg.permissions ?? []).includes(ACTIVATOR));
                if (alive && entry) setFound({ id: entry.id, word: /«([^»]+)»/.exec(entry.title)?.[1] ?? entry.title, sizeMb: entry.sizeMb ?? null });
            },
            () => undefined,
        );
        return () => {
            alive = false;
        };
    }, [wanted]);
    return found;
}

export interface WordSwitch {
    /** The word's name, from its app. */
    name: string | null;
    on: boolean;
    busy: boolean;
    /** The words beside the switch: «Включено», «Выключено» or what turning it on downloads. */
    state: string;
    problem: string | null;
    set: (on: boolean) => void;
}

/** The word's switch; null when the card is not shown (not the app on this computer, or no word anywhere). */
export function useWord(): WordSwitch | null {
    const t = tr.onbHub.more;
    const voice = useAppVoice();
    const here = !!voice?.port && voice.here;
    const { words, reload } = useCallWords();
    const installed = (words ?? [])[0];
    const catalog = useCatalogWord(here && words !== null && !installed && !voice?.word);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    if (!here || (!voice?.word && !installed && !catalog)) return null;
    const run = async (work: () => Promise<unknown>) => {
        setBusy(true);
        setProblem(null);
        try {
            await work();
            await readAppVoice();
            reload();
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(false);
        }
    };
    const on = !!voice?.word;
    const set = (next: boolean): void => {
        if (!next)
            void run(async () => {
                await api.setTalkVoice({ word: false });
                notePick({ what: 'wake', picked: 'off' });
            });
        else if (installed)
            void run(async () => {
                await chooseWord(undefined, words ?? [], installed.id);
                await api.setTalkVoice({ word: true });
                notePick({ what: 'wake', picked: installed.id });
            });
        else if (catalog)
            void run(async () => {
                await api.installPackage(catalog.id, undefined, true);
                await api.setTalkVoice({ word: true });
                notePick({ what: 'wake', picked: catalog.id });
            });
    };
    const state = on ? t.switchOn : !installed && catalog?.sizeMb ? t.wordDownloads(sizeText(catalog.sizeMb)) : t.switchOff;
    return { name: installed?.word ?? catalog?.word ?? null, on, busy, state, problem, set };
}
