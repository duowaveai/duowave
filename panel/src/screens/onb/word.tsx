// One onboarding → «Ещё можно» → «Звать по слову» (docs/plans/simpler-hub.md, decisions 26 and 37). Only in the app on
// this computer, and only when a word is in the build, in the catalog, or already on. The card has a switch:
// - on with a word app here: it is chosen and the computer listens for it (`PUT /api/v1/talk/voice {word}`);
// - on with the word only in the catalog: it is installed, then the same (the card says what it downloads);
// - off: the computer stops listening for the word.
// In a new home the switch stands on by itself (the owner, 20.12), where the microphone is allowed already: the card says
// what it does, and «Дальше» does it. The word's name comes from its app: no word is written in the code or the texts.
// The card warns that the microphone stays on and carries the experiment mark.

import { useEffect, useState } from 'preact/hooks';

import { api, problemOf } from '../../api';
import { tr } from '../../i18n';
import { wordOf } from '../../magicplace/called';
import { sizeText } from '../../ui/needs';
import { readAppVoice, useAppVoice } from '../../voice/app-voice';
import { chooseWord, useCallWords } from '../call-words';
import { isBlocked } from '../catalog';
import { notePick, readRecord } from './record';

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
    /** The words beside the switch: «Включено», «Выключено» or what turning it on downloads. */
    state: string;
    problem: string | null;
    set: (on: boolean) => void;
    /** «Дальше»: a switch that stands on by itself does what it says. Once that failed it is off, and the next press goes on. */
    settle: () => Promise<void>;
}

const SETTLE_MS = 10 * 1000;

/** The switch of a new home stands on until the person moves it; one who walks the steps anew has it as they left it. */
function standsOn(): boolean {
    const record = readRecord();
    return !!record && !record.again && !record.picks?.some((pick) => pick.what === 'wake');
}

/** The word's switch; null when the card is not shown (not the app on this computer, or no word anywhere). */
export function useWord(): WordSwitch | null {
    const t = tr.onbHub.more;
    const voice = useAppVoice();
    const here = !!voice?.port && voice.here;
    const { words, reload } = useCallWords();
    const installed = words?.find((word) => word.enabled) ?? words?.find((word) => !word.by) ?? words?.[0];
    const catalog = useCatalogWord(here && words !== null && !installed && !voice?.word);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    /** Where the person, or «Дальше», moved the switch; null: nobody has. */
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
    const advised = standsOn() ? 'on' : undefined;
    const bring = async (): Promise<void> => {
        if (installed) await chooseWord(undefined, installed.id);
        // The card says that the microphone stays on: its access goes with the install.
        else if (catalog) await api.installPackage(catalog.id, undefined, true, true);
        await api.setTalkVoice({ word: true });
        notePick({ what: 'wake', advised, picked: installed?.id ?? catalog?.id });
    };
    const rest = async (): Promise<void> => {
        if (voice.word) await api.setTalkVoice({ word: false });
        notePick({ what: 'wake', advised, picked: 'off' });
    };
    // Where the microphone is not allowed, nothing asks for it unasked.
    const promised = !voice.word && wish === null && !!advised && (voice.access ?? 'granted') === 'granted';
    const on = busy ? wish === true : voice.word || promised;
    const set = (next: boolean): void => void move(next).catch((error) => setProblem(problemOf(error)));
    const settle = async (): Promise<void> => {
        // A slow network holds nobody here: the word comes in by itself then.
        if (promised) await Promise.race([move(true), new Promise<void>((resolve) => window.setTimeout(resolve, SETTLE_MS))]);
    };
    const downloads = !voice.word && !installed && catalog?.sizeMb ? t.wordDownloads(sizeText(catalog.sizeMb)) : null;
    return { name: installed?.word ?? catalog?.word ?? null, on, busy, state: downloads ?? (on ? t.switchOn : t.switchOff), problem, set, settle };
}
