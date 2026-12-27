// A result by its kind (docs/plans/task-threads.md, sections 5 and 6): its mark, its words, its sort in «Результаты».

import type { ResultSort, ResultView } from '../api';
import { tr } from '../i18n';
import { KApps, KBranch, KChat, KCode, KFile, KPage, KPicture, KPlay, KPlug, KSparkle, KTable, KWave, type KIcon } from '../kit/icons';

type Kinded = Pick<ResultView, 'kind' | 'file'>;

export function kindIcon({ kind, file }: Kinded): KIcon {
    switch (kind) {
        case 'page':
            return KPage;
        case 'card':
        case 'window':
            return KPlug;
        case 'message':
            return KChat;
        case 'skill':
            return KSparkle;
        case 'branch':
            return KBranch;
        case 'file':
            switch (file?.look) {
                case 'picture':
                    return KPicture;
                case 'table':
                    return KTable;
                case 'sound':
                    return KWave;
                case 'film':
                    return KPlay;
                default:
                    return KFile;
            }
        case 'app':
            return KCode;
        default:
            return KApps;
    }
}

/** «Таблица, XLSX», «Страница», «Карточка «Погода»». */
export function kindWords({ kind, file, from }: Kinded & Pick<ResultView, 'from'>): string {
    const t = tr.results;
    switch (kind) {
        case 'card':
            return from ? t.cardFrom(from) : t.kindCard;
        case 'window':
            return from ? t.windowFrom(from) : t.kindWindow;
        case 'file': {
            const ext = file?.ext.toUpperCase() ?? '';
            const word = fileWords(file);
            return ext && ext !== word ? `${word}, ${ext}` : word;
        }
        default:
            return t.kinds[kind];
    }
}

/** Kinds of files by how they open; one that opens in its own program only is named by what it is. */
const SLIDES = ['ppt', 'pptx', 'key', 'odp'];
const SHEETS = ['xls', 'numbers', 'ods'];

function fileWords(file: ResultView['file']): string {
    const looks = tr.results.looks;
    if (!file) return looks.none;
    if (file.look !== 'first' && file.look !== 'none') return looks[file.look];
    const ext = file.ext.toLowerCase();
    if (SLIDES.includes(ext)) return looks.slides;
    if (SHEETS.includes(ext)) return looks.table;
    return file.look === 'first' ? looks.document : looks.none;
}

/** The sorts of «Результаты», in the order they stand there: what was made and kept, the kinds, what the chat showed. */
export const SORTS: Array<{ id: ResultSort; icon?: KIcon }> = [
    { id: 'main' },
    { id: 'page', icon: KPage },
    { id: 'file', icon: KFile },
    { id: 'plug', icon: KPlug },
    { id: 'chat', icon: KChat },
    { id: 'apps', icon: KApps },
    { id: 'shown', icon: KPicture },
];

/** Why nothing is drawn, and what can be done: `opens` as the hub says of «Открыть в…», which a phone and an archive lack. */
export const noView = (opens: boolean) => (opens ? tr.results.noView : tr.results.noViewAway);
