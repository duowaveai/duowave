// Слова-активаторы дома одним списком (замечание 11 теста 19.11): какие стоят, какое включено, выбрать другое, «Только
// Алиса», убрать все. Слово — приложение с правом `call:system/activator` (magicplace/filters.ts) или своё слово
// персонажа из его пакета, которое слышит приложение-слово дома (0.44.0, src/plugins/words.rs); стоит оно у центра:
// у компьютера-помощника — у колонки (через проход), иначе у своего шлюза. Включено всегда одно: выбрать слово —
// включить его и выключить остальные; на Лайт 2 каждое включённое — ещё 8–14 МБ ОЗУ (docs/plans/wake-word-station.md).
// Выключенное останавливается сразу (ОЗУ свободно), файлы остаются — включается быстро; «Убрать» стирает и файлы.

import { useEffect, useState } from 'preact/hooks';

import { PackageView, api as here, can, installApi } from '../api';
import { ACTIVATOR } from '../magicplace/filters';
import { usePanel } from '../shell/context';
import { readAppVoice } from '../voice/app-voice';
import { onComputer } from '../voice-input';

export interface CallWord {
    /** Пакет, который включают, чтобы слово слушало: приложения-слова или персонажа, чьё оно. */
    id: string;
    /** Само слово: «Джарвис». */
    word: string;
    enabled: boolean;
    /** Слово персонажа: приложение, которое его слышит. */
    by?: string;
}

/**
 * Слово пакета: как говорит хаб, у хаба постарше — по названию «Слово «Джарвис» (демо)»; не слово — null. Слово
 * персонажа, которое здесь некому слышать, — тоже null. Включено ли — не важно.
 */
export function callWordOf(pkg: Pick<PackageView, 'id' | 'title' | 'permissions' | 'enabled' | 'kind' | 'word'>): CallWord | null {
    if (pkg.kind === 'character') return pkg.word?.by ? { id: pkg.id, word: pkg.word.title, enabled: pkg.word.listens, by: pkg.word.by } : null;
    if (pkg.word) return { id: pkg.id, word: pkg.word.title, enabled: pkg.word.listens };
    if (!(pkg.permissions ?? []).includes(ACTIVATOR)) return null;
    return { id: pkg.id, word: /«([^»]+)»/.exec(pkg.title)?.[1] ?? pkg.title, enabled: pkg.enabled };
}

/** Где стоят слова: ключ колонки у компьютера-помощника, иначе свой шлюз. */
export function useWordsHome(): string | undefined {
    const panel = usePanel();
    return panel.role.role === 'helper' ? panel.role.station?.key : undefined;
}

/** Слова дома и перечитать их; null — ещё читаем. */
export function useCallWords(): { words: CallWord[] | null; reload: () => void; station?: string } {
    const panel = usePanel();
    const station = useWordsHome();
    const [words, setWords] = useState<CallWord[] | null>(null);
    const [turn, setTurn] = useState(0);
    useEffect(() => {
        let alive = true;
        void installApi(station)
            .packages()
            .then((view) => alive && setWords(view.packages.map(callWordOf).filter((word): word is CallWord => word !== null)))
            .catch(() => alive && setWords([]));
        return () => {
            alive = false;
        };
    }, [station, panel.version, turn]);
    return { words, reload: () => setTurn((n) => n + 1), station };
}

const wordsOf = async (station: string | undefined): Promise<CallWord[]> =>
    (await installApi(station).packages()).packages.map(callWordOf).filter((word): word is CallWord => word !== null);

/**
 * Включить это слово: слушает одно. Прочие хаб укладывает сам — сначала их, чтобы хватило ОЗУ, — и помнит, что уступили
 * они ему: со своим персонажем слово вернётся. Выключенное отсюда по одному не вернулось бы — это уже «выключил человек».
 */
export async function chooseWord(station: string | undefined, id: string): Promise<void> {
    const api = installApi(station);
    await api.enablePackage(id);
    const others = (await wordsOf(station)).filter((word) => word.id !== id && word.enabled);
    if (others.length === 0) return;
    // Хаб постарше оставляет слушать все: уложить прочие и включить выбранное ещё раз, уже на свободном ОЗУ.
    for (const other of others) await api.disablePackage(other.id);
    await api.enablePackage(id);
}

/**
 * This word listens now, whatever stood before: the others go to rest, and on a computer its ear begins to wait for the
 * word. For a word that was put in or picked by its name; the hub's own list is read anew.
 */
export async function listenTo(station: string | undefined, id: string): Promise<void> {
    if ((await wordsOf(station)).some((word) => (word.id === id) !== word.enabled)) await chooseWord(station, id);
    if (station || !onComputer() || !can('station.mode')) return;
    await here.setTalkVoice({ word: true });
    await readAppVoice();
}

/** Выключить одно слово. После слова персонажа дом зовут как раньше: своим словом дома, у колонки — «Алиса». */
export async function restWord(station: string | undefined, id: string): Promise<void> {
    await installApi(station).disablePackage(id);
}

/** «Только Алиса»: все слова выключены, колонка откликается на «Алиса». Слово персонажа — вместе с приложением, что его слышит. */
export async function aliceOnly(station: string | undefined, words: CallWord[]): Promise<void> {
    const api = installApi(station);
    for (const word of words.filter((word) => word.enabled)) await api.disablePackage(word.by ?? word.id);
}

/** «Убрать все слова»: стереть их с колонки — и ОЗУ, и память (`/data`). Персонажи со своим словом остаются. */
export async function removeWords(station: string | undefined, words: CallWord[]): Promise<void> {
    const api = installApi(station);
    for (const word of words.filter((word) => !word.by)) await api.removePackage(word.id);
}
