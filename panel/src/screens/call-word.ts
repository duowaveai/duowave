// Слово, которым персонажа зовут на деле (проверка начисто 18.11, п. 54): примеры «Алиса, как дела?» звали Алису, а
// отвечал выбранный персонаж, и стояло слово «Джарвис». Источник тот же, что у списка слов (call-words.ts): то, которое
// сейчас слушает, — приложения-слова или персонажа.
// Нет такого — null, и примеры говорят прежнее слово («Алиса» у колонки, «ДиВи» у компьютера).

import { useEffect, useState } from 'preact/hooks';

import { installApi } from '../api';
import { usePanel } from '../shell/context';
import { callWordOf } from './call-words';

/** Слово дома сейчас: у компьютера-помощника — у центра (там стоит слово), иначе у своего шлюза. */
export function useCallWord(): string | null {
    const panel = usePanel();
    const station = panel.role.role === 'helper' ? panel.role.station?.key : undefined;
    const [word, setWord] = useState<string | null>(null);
    useEffect(() => {
        let alive = true;
        void installApi(station)
            .packages()
            .then((view) => alive && setWord(view.packages.map(callWordOf).find((word) => word?.enabled)?.word ?? null))
            .catch(() => undefined);
        return () => {
            alive = false;
        };
    }, [station, panel.version]);
    return word;
}
