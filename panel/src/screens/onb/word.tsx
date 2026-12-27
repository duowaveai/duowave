// One onboarding → «Ещё можно» → «Звать по слову» (docs/plans/simpler-hub.md, decisions 26 and 37). Only in the app on
// this computer, and only when a word is in the build, in the catalog, or already on. Its line has a switch:
// - on with a word app here: it is chosen and the computer listens for it (`PUT /api/v1/talk/voice {word}`);
// - on with the word only in the catalog: it is installed, then the same (the line says what it downloads);
// - off: the computer stops listening for the word.
// It is off until the person turns it on (owner, 26.12: an experiment, and it had come on by itself). The word's name
// comes from its app: no word is written in the code or the texts. The line warns that the microphone stays on and carries the experiment mark.

import { useEffect, useState } from 'preact/hooks';

import { api, problemOf } from '../../api';
import { tr } from '../../i18n';
import { wordOf } from '../../magicplace/called';
import { sizeText } from '../../ui/needs';
import { readAppVoice, useAppVoice } from '../../voice/app-voice';
import { chooseWord, useCallWords } from '../call-words';
import { isBlocked } from '../catalog';
import { notePick } from './record';

/** The home's word app in the catalog, in an older one the first word app: its id, its word and what it downloads. */
function useCatalogWord(wanted: boolean): { id: string; word: string; sizeMb: number | null } | null {
    const [found, setFound] = useState<{ id: string; word: string; sizeMb: number | null } | null>(null);
    useEffect(() => {
        if (!wanted) return;
        let alive = true;
        api.packagesCatalog().then(
            (view) => {
                const words = view.packages.filter((pkg) => !!wordOf(pkg) && !isBlocked(pkg));
                const entry = words.find((pkg) => pkg.characterWords) ?? words[0];
                if (alive && entry) setFound({ id: entry.id, word: wordOf(entry) ?? entry.title, sizeMb: entry.sizeMb ?? null });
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
    /** What turning it on downloads; null when the word is here already. */
    downloads: string | null;
    problem: string | null;
    set: (on: boolean) => void;
}

/** The word's switch; null when the line is not shown (not the app on this computer, or no word anywhere). */
export function useWord(): WordSwitch | null {
    const t = tr.onbHub.more;
    const voice = useAppVoice();
    const here = !!voice?.port && voice.here;
    const { words, reload } = useCallWords();
    const installed = words?.find((word) => word.enabled) ?? words?.find((word) => !word.by) ?? words?.[0];
    const catalog = useCatalogWord(here && words !== null && !installed && !voice?.word);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    /** Where the person moved the switch; null: nobody has. */
    const [wish, setWish] = useState<boolean | null>(null);
    if (!here || (!voice?.word && !installed && !catalog)) return null;
    const move = async (next: boolean): Promise<void> => {
        setWish(next);
        setBusy(true);
        setProblem(null);
        try {
            await (next ? bring() : rest());
            await readAppVoice();
            reload();
        } finally {
            setBusy(false);
        }
    };
    const bring = async (): Promise<void> => {
        if (installed) await chooseWord(undefined, installed.id);
        // The line says that the microphone stays on: its access goes with the install.
        else if (catalog) await api.installPackage(catalog.id, undefined, true, true);
        await api.setTalkVoice({ word: true });
        notePick({ what: 'wake', picked: installed?.id ?? catalog?.id });
    };
    const rest = async (): Promise<void> => {
        if (voice.word) await api.setTalkVoice({ word: false });
        notePick({ what: 'wake', picked: 'off' });
    };
    const on = busy ? wish === true : voice.word;
    const set = (next: boolean): void => void move(next).catch((error) => setProblem(problemOf(error)));
    const downloads = !voice.word && !installed && catalog?.sizeMb ? t.wordDownloads(sizeText(catalog.sizeMb)) : null;
    return { name: installed?.word ?? catalog?.word ?? null, on, busy, downloads, problem, set };
}
