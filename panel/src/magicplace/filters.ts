// Фильтры MagicPlace (docs/plans/magicplace.md): вид (персонажи, приложения, темы), у приложений — лицо (виджет, навык,
// окно) и где работает (в шлюзе, на компьютере, в сети), состояние (установлено, нет, есть обновление). Людям —
// «приложение»: плагин и приложение со своей программой — одно «Приложения», место говорит, где оно работает.

import type { CatalogEntry, CatalogFace, CatalogPlace } from '../api';
import { SOURCE_LANGUAGE, language, tr } from '../i18n';
import { isBlocked, isInstalled, onStationOnly } from '../screens/catalog';
import { offeredIn } from './speaks';

export type KindFilter = 'character' | 'app' | 'theme' | 'agent' | 'word' | 'set';
export type StateFilter = 'installed' | 'available' | 'update';

export interface Filters {
    kind: KindFilter | null;
    face: CatalogFace | null;
    place: CatalogPlace | null;
    state: StateFilter | null;
}

export const NO_FILTERS: Filters = { kind: null, face: null, place: null, state: null };

/** «Новое» — появилось в каталоге за столько дней. */
export const NEW_DAYS = 30;

const KINDS: KindFilter[] = ['character', 'app', 'theme', 'agent', 'word', 'set'];
const FACES: CatalogFace[] = ['widget', 'skill', 'window'];
const PLACES: CatalogPlace[] = ['gateway', 'computer', 'station', 'network'];
const STATES: StateFilter[] = ['installed', 'available', 'update'];

/** Право слова-активатора: колонка откликается на своё слово («Слово «Джарвис»»). */
export const ACTIVATOR = 'call:system/activator';

/**
 * Слово-активатор (проверка начисто 18.11, п. 65; владелец: «активаторы как приложения — нет»). Ставится парой к своему
 * персонажу — мастер берёт его `companions`, — и в «Приложениях» отдельной плиткой не показывается: ни в магазине, ни на
 * шаге MagicPlace первых шагов. Его приколка по хешу в главном каталоге — «доверяем коду», не совет людям.
 */
export function isCallWord(entry: Pick<CatalogEntry, 'permissions'>): boolean {
    return (entry.permissions ?? []).includes(ACTIVATOR);
}

/**
 * A character speaks the interface's language, or is installed here already: it is offered in the list. Characters in
 * other languages stand behind «На других языках» (owner, 01.12: Russian demos for a Russian home, others for English).
 * What it speaks is `offeredIn`'s to tell (speaks.ts).
 */
export function speaksHere(entry: Pick<CatalogEntry, 'kind' | 'languages' | 'speaks' | 'installed'>): boolean {
    return offeredIn(entry, language(), SOURCE_LANGUAGE);
}

/** Показывать пакет в магазине отдельно: всё, кроме слов-активаторов. */
export function shownAlone(entry: CatalogEntry): boolean {
    return !isCallWord(entry);
}

/** «Рекомендуем» у пакета: совет каталога, а не приколка слова, без которой его код не поставить. */
export function recommendedHere(entry: CatalogEntry): boolean {
    return !!entry.recommended && !isCallWord(entry);
}

/** Своё слово персонажа — из его пакета, а у прежних — у пары-слова, из названия: «Слово «Санчес» (демо)» → «Санчес». */
export function wordOfEntry(entry: CatalogEntry, packages: CatalogEntry[]): string | null {
    if (entry.word) return entry.word;
    for (const pair of entry.companions ?? []) {
        const word = packages.find((item) => item.id === pair.id);
        if (word && isCallWord(word)) return /«([^»]+)»/.exec(word.title)?.[1] ?? null;
    }
    return null;
}

/** Вид пакета для людей: плагин и приложение — оба «приложение». */
export function kindOf(entry: CatalogEntry): KindFilter {
    // Слово-активатор — своим видом: в магазине его видно только по фильтру «Слова» (замечание 11 теста 19.11).
    if (isCallWord(entry)) return 'word';
    // A set is its own shelf, «Наборы» (docs/plans/connections.md, §6): never one of the apps.
    if (entry.kind === 'set') return 'set';
    return entry.kind === 'character' ? 'character' : entry.kind === 'theme' ? 'theme' : entry.kind === 'agent' ? 'agent' : 'app';
}

/** Состояние пакета для фильтра. */
export function stateOf(entry: CatalogEntry): StateFilter {
    if (entry.state === 'update') return 'update';
    return isInstalled(entry) ? 'installed' : 'available';
}

/** Где работает: от шлюза, а у шлюза постарше — по виду и движку. */
export function placeOfEntry(entry: CatalogEntry): CatalogPlace | null {
    if (entry.place) return entry.place;
    if (entry.kind === 'plugin') return entry.runtime === 'mcp' ? 'network' : 'gateway';
    if (entry.kind === 'app') return onStationOnly(entry.runs) ? 'station' : 'computer';
    return null;
}

/** Подходит ли пакет к фильтрам. */
export function passes(entry: CatalogEntry, filters: Filters): boolean {
    // Персонаж со своим словом в пакете — тоже ответ тому, кто ищет слово.
    const brings = filters.kind === 'word' && entry.kind === 'character' && !!entry.word;
    if (filters.kind && kindOf(entry) !== filters.kind && !brings) return false;
    if (filters.face && !(entry.faces ?? []).includes(filters.face)) return false;
    if (filters.place && placeOfEntry(entry) !== filters.place) return false;
    if (filters.state && stateOf(entry) !== filters.state) return false;
    return true;
}

/** Есть ли хоть один фильтр. */
export function filtering(filters: Filters): boolean {
    return !!(filters.kind || filters.face || filters.place || filters.state);
}

/** Появился ли пакет в каталоге за последние `NEW_DAYS` дней. */
export function isNew(entry: CatalogEntry, now = Date.now()): boolean {
    if (!entry.addedAt) return false;
    const at = Date.parse(entry.addedAt);
    return Number.isFinite(at) && now - at <= NEW_DAYS * 24 * 60 * 60 * 1000;
}

/** Встанет ли пакет здесь: не «не пойдёт здесь» и не «нужна подпись» (или он уже стоит). */
export function goesHere(entry: CatalogEntry): boolean {
    return isInstalled(entry) || !isBlocked(entry);
}

/** Фильтры из ссылки: `#/magicplace/store?kind=character&face=widget`. */
export function filtersFrom(query: Record<string, string>): Filters {
    const pick = <T extends string>(value: string | undefined, allowed: T[]): T | null =>
        value && (allowed as string[]).includes(value) ? (value as T) : null;
    return {
        kind: pick(query.kind, KINDS),
        face: pick(query.face, FACES),
        place: pick(query.place, PLACES),
        state: pick(query.state, STATES),
    };
}

/** Слова вида, лица и места пакета на языке пульта — по ним тоже ищут («виджет», «персонаж»). */
export function filterWords(entry: CatalogEntry): string[] {
    const words: string[] = [kindTitle(kindOf(entry))];
    for (const face of entry.faces ?? []) words.push(faceTitle(face));
    const place = placeOfEntry(entry);
    if (place) words.push(placeTitle(place));
    return words;
}

export function kindTitle(kind: KindFilter): string {
    if (kind === 'agent') return tr.magicplace.kindAgents;
    if (kind === 'word') return tr.magicplace.kindWords;
    if (kind === 'set') return tr.magicplace.kindSets;
    return kind === 'character' ? tr.magicplace.kindCharacters : kind === 'theme' ? tr.magicplace.kindThemes : tr.magicplace.kindApps;
}

export function faceTitle(face: CatalogFace): string {
    switch (face) {
        case 'widget':
            return tr.magicplace.faceWidget;
        case 'skill':
            return tr.magicplace.faceSkill;
        case 'window':
            return tr.magicplace.faceWindow;
        default:
            return tr.magicplace.faceSchedule;
    }
}

export function placeTitle(place: CatalogPlace): string {
    if (place === 'gateway') return tr.magicplace.placeGateway;
    if (place === 'network') return tr.magicplace.placeNetwork;
    if (place === 'station') return tr.magicplace.placeStation;
    return tr.magicplace.placeComputer;
}


export function stateTitle(state: StateFilter): string {
    return state === 'installed' ? tr.magicplace.stateInstalled : state === 'update' ? tr.magicplace.stateUpdate : tr.magicplace.stateNotInstalled;
}

export const kindFilters = (): KindFilter[] => KINDS;
export const faceFilters = (): CatalogFace[] => FACES;
export const placeFilters = (): CatalogPlace[] => PLACES;
export const stateFilters = (): StateFilter[] => STATES;
