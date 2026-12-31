/// <reference types="vite/client" />
// Языки пульта (docs/plans/i18n.md): словарь текущего языка — `tr`, его смена без перезагрузки, выбор языка при первом
// запуске; плюралы, даты и числа по языку — format.ts.
//
// Как писать тексты:
//
//     import { tr } from '../i18n';
//     <h2>{tr.settings.languageTitle}</h2>
//     <p>{tr.stations.count(stations.length)}</p>
//
// `tr` — живая привязка модуля: после `setLanguage` она указывает на словарь нового языка, а корень пульта
// перерисовывается заново. Поэтому текст читают при отрисовке или в функции — **не в константе модуля**: константа
// запомнит язык, с которым модуль загрузился.
//
// Словари — `locales/<код>/`: русский — исходный и полный, остальные проверяются по его типу (`Translation`). В сборке
// только русский и английский; другой язык шлюз отдаёт модулем из языкового пакета (`/api/v1/language/panel/<код>.js`,
// docs/plans/panel-languages.md), а помощники словаря (`plural` и другие) модуль берёт у пульта через `globalThis`.

import { useEffect, useState } from 'preact/hooks';

import ru, { Messages } from './locales/ru';
import { FALLBACK_LANGUAGE, SOURCE_LANGUAGE, OfferedLanguage, baseOf, isBuiltIn, isSupported, languageInfo, offeredLanguage, setOffered } from './languages';
import { language, setCurrentLanguage } from './state';
import { fmt, formatDate, formatList, formatNumber, locale, pick, plural } from './format';
import { merged, onAMac } from './merge';
import { tellOwnOs, thisIsMac } from '../device-word';

export { LANGUAGES, languageInfo, baseOf, isSupported, isBuiltIn, panelLanguages, offeredLanguage, SOURCE_LANGUAGE, FALLBACK_LANGUAGE } from './languages';
export type { LanguageInfo, OfferedLanguage } from './languages';
export type { Messages } from './locales/ru';
export { language } from './state';
export { plural, fmt, locale, formatNumber, formatDate, formatList, pick } from './format';
export type { PluralForms } from './format';
export { merged } from './merge';

export type { Translation, PartialTranslation } from './types';
import type { PartialTranslation } from './types';

/** Выбор человека в этом браузере. */
const CHOICE_KEY = 'duowave-language';

/** Словари в сборке: английский грузится, когда выбран; исходный — уже в сборке. Черновики других языков не входят. */
const loaders = import.meta.glob<{ default: PartialTranslation<Messages> }>(['./locales/en/index.ts']);

/** Помощники для словаря из пакета: он собран без них и зовёт их отсюда (scripts/i18n/bundle-panel.mjs). */
(globalThis as Record<string, unknown>).__duowave_i18n = { plural, fmt, formatList, formatNumber, formatDate, locale, pick };

const loaded = new Map<string, Messages>([[SOURCE_LANGUAGE, ru]]);

/** The words speak of this computer by its own system (`<key>__mac`, device-word.ts): asked once, before any dictionary. */
let named = false;

function nameThisComputer(): void {
    if (named) return;
    named = true;
    if (!thisIsMac()) return;
    const words = onAMac(ru);
    loaded.set(SOURCE_LANGUAGE, words);
    if (language() === SOURCE_LANGUAGE) tr = words;
}

/** Словарь текущего языка. */
export let tr: Messages = ru;

const listeners = new Set<(code: string) => void>();

/** Ответ шлюза о языках (`GET /api/v1/language`, без входа); языки пакетов пульта запоминаются. Шлюз молчит — null. */
async function languageAnswer(): Promise<{ language?: string | null; panel?: OfferedLanguage[]; os?: string } | null> {
    try {
        const controller = new AbortController();
        const timer = setTimeout(() => controller.abort(), 1500);
        const response = await fetch('/api/v1/language', { headers: { Accept: 'application/json' }, signal: controller.signal });
        clearTimeout(timer);
        if (!response.ok) return null;
        const body = (await response.json()) as { message?: { language?: string | null; panel?: OfferedLanguage[]; os?: string } } | null;
        const answer = body?.message ?? null;
        if (answer?.panel) setOffered(answer.panel);
        return answer;
    } catch {
        return null;
    }
}

/** Словарь из пакета на шлюзе: модуль, собранный из `locales/<код>/`. Пакета нет или он не читается — null. */
async function remoteDictionary(code: string): Promise<PartialTranslation<Messages> | null> {
    const offered = offeredLanguage(code);
    if (!offered?.here || typeof location === 'undefined') return null;
    try {
        const address = new URL(`/api/v1/language/panel/${code}.js?v=${offered.version ?? 0}`, location.href).href;
        const module = (await import(/* @vite-ignore */ address)) as { default?: PartialTranslation<Messages> };
        return module.default ?? null;
    } catch {
        return null;
    }
}

async function dictionary(code: string): Promise<Messages> {
    nameThisComputer();
    const ready = loaded.get(code);
    if (ready) return ready;
    const load = loaders[`./locales/${code}/index.ts`];
    const own = load ? (await load()).default : await remoteDictionary(code);
    if (!own) return code === FALLBACK_LANGUAGE ? loaded.get(SOURCE_LANGUAGE)! : dictionary(FALLBACK_LANGUAGE);
    // Неполный язык: пропуски — из английского, затем из русского.
    const base = code !== FALLBACK_LANGUAGE ? await dictionary(FALLBACK_LANGUAGE) : loaded.get(SOURCE_LANGUAGE)!;
    const full = merged(base, thisIsMac() ? onAMac(own) : own);
    loaded.set(code, full);
    return full;
}

function readChoice(): string | null {
    try {
        const stored = localStorage.getItem(CHOICE_KEY);
        return isSupported(stored) ? stored : null;
    } catch {
        return null;
    }
}

function writeChoice(code: string | null): void {
    try {
        if (code) localStorage.setItem(CHOICE_KEY, code);
        else localStorage.removeItem(CHOICE_KEY);
    } catch {
        // приватное окно: выбор живёт до перезагрузки
    }
}

/** Выбрал ли человек язык на этом устройстве сам. */
export function hasChoice(): boolean {
    return readChoice() !== null;
}

/**
 * The language at the first start: the system's main language if the panel has it, otherwise English. Only the first
 * system language counts: a German system with Russian second opens in English (owner, 01.12).
 */
export function detectLanguage(
    preferred: readonly string[] = typeof navigator !== 'undefined' ? (navigator.languages?.length ? navigator.languages : [navigator.language]) : [],
): string {
    const main = baseOf(preferred[0]);
    if (isSupported(main)) return main;
    return isSupported(FALLBACK_LANGUAGE) ? FALLBACK_LANGUAGE : SOURCE_LANGUAGE;
}

function apply(code: string, messages: Messages): void {
    setCurrentLanguage(code);
    tr = messages;
    if (typeof document !== 'undefined') {
        document.documentElement.lang = code;
        document.documentElement.dir = languageInfo(code)?.rtl ? 'rtl' : 'ltr';
    }
    for (const listener of listeners) listener(code);
}

/** Язык, чей пакет шлюз сейчас берёт с нашего сервера: «Загружаю язык…». */
let pending: string | null = null;
const pendingListeners = new Set<(code: string | null) => void>();

function setPending(code: string | null): void {
    pending = code;
    for (const listener of pendingListeners) listener(code);
}

/** Шлюз держит язык и берёт его пакеты; пульт спрашивает раз в две секунды, пока пакет не придёт (до двух минут). */
async function waitForPack(code: string): Promise<boolean> {
    setPending(code);
    try {
        await fetch('/api/v1/language/hold', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
            body: JSON.stringify({ language: code }),
        });
    } catch {
        // шлюз молчит: спросим ещё, вдруг пакет уже был
    }
    for (let tries = 0; tries < 60 && pending === code; tries++) {
        await languageAnswer();
        if (offeredLanguage(code)?.here) break;
        await new Promise((done) => setTimeout(done, 2000));
    }
    const came = pending === code && !!offeredLanguage(code)?.here;
    if (pending === code) setPending(null);
    return came;
}

/**
 * Сменить язык пульта. `remember` — это выбор человека на этом устройстве (по умолчанию да); без него язык меняется
 * до перезагрузки — так пульт берёт язык дома. Язык, чьего пакета на шлюзе ещё нет: шлюз берёт его с нашего сервера,
 * а пульт до тех пор говорит, как говорил, и показывает «Загружаю язык…».
 */
export async function setLanguage(code: string, remember = true): Promise<void> {
    // A language of the list the gateway has not named yet (its packs had not come at the start): ask it again.
    if (!isSupported(code) && languageInfo(code) && !languageInfo(code)?.hidden) await languageAnswer();
    const next = isSupported(code) ? code : FALLBACK_LANGUAGE;
    if (remember) writeChoice(next);
    if (pending !== null && pending !== next) setPending(null);
    if (next === language()) return;
    if (!isBuiltIn(next) && !offeredLanguage(next)?.here && !(await waitForPack(next))) return;
    apply(next, await dictionary(next));
}

/**
 * The language of an app's window: the panel's, and the pack it comes from as the panel knows it. The window has no
 * network to ask the gateway which packs it has, and spoke English in the twelve languages of the packs (24.12). The app
 * speaks the panel's language even where the panel's own words are not to be had: only those are English then.
 */
export async function setWindowLanguage(code: string, pack?: OfferedLanguage | null): Promise<void> {
    if (pack) setOffered([pack]);
    nameThisComputer();
    const next = languageInfo(code) ? code : FALLBACK_LANGUAGE;
    if (next !== language()) apply(next, await dictionary(next));
}

/** Язык, который сейчас загружается, как состояние компонента. */
export function usePendingLanguage(): string | null {
    const [code, setCode] = useState(pending);
    useEffect(() => {
        pendingListeners.add(setCode);
        return () => void pendingListeners.delete(setCode);
    }, []);
    return code;
}

/** Языки пакетов со шлюза заново: для выбора языка. */
export async function refreshLanguages(): Promise<void> {
    await languageAnswer();
}

/**
 * Язык при запуске: выбор на этом устройстве, иначе язык дома со шлюза, иначе язык системы. Словарь загружается до
 * первой отрисовки; языки пакетов шлюз называет тем же ответом.
 */
export async function initLanguage(): Promise<string> {
    const answer = await languageAnswer();
    tellOwnOs(answer?.os);
    nameThisComputer();
    const household = answer?.language;
    const code = readChoice() ?? (isSupported(household) ? household : null) ?? detectLanguage();
    if (code !== language()) apply(code, await dictionary(code));
    else if (typeof document !== 'undefined') document.documentElement.lang = code;
    // The home's or the system's language whose pack the gateway had not named yet (a first start: the packs come from
    // our server a moment later): the panel opens in English and turns to it once the pack is here. A German computer
    // stayed in English for good when the gateway was slower than 1.5 s (22.12).
    const wanted = readChoice() ? null : (household ?? systemLanguage());
    if (wanted && wanted !== code && languageInfo(wanted) && !languageInfo(wanted)?.hidden) void setLanguage(wanted, false);
    return code;
}

/** The system's main language if it is one of DuoWave's (`LANGUAGES`, a hidden one too), else null. */
function systemLanguage(
    preferred: readonly string[] = typeof navigator !== 'undefined' ? (navigator.languages?.length ? navigator.languages : [navigator.language]) : [],
): string | null {
    const main = baseOf(preferred[0]);
    return main && languageInfo(main) ? main : null;
}

/**
 * The language to keep as the home's when the panel sets it (the first setup, «This computer»): the one chosen on this
 * device, also while its pack is on the way; with no choice, the one the home has (`household`); a home with none, the
 * system's when DuoWave speaks it, though its pack has not come yet or its panel is not shown (Urdu), else the panel's
 * own. The panel's English of a first start is not the home's language.
 *
 * The home's own goes before the window's: on macOS the window names the language the app kept for itself from the last
 * home, and a new English home on an English Mac became Russian after an old Russian one (25.12).
 */
export function homeLanguage(household?: string | null): string {
    return readChoice() ?? household ?? systemLanguage() ?? language();
}

// A choice made in another window of the app (the island over every program, a device's window) reaches this one: the
// island stayed in Russian after the main window was switched to English (owner's hand check 01.12).
if (typeof window !== 'undefined') {
    window.addEventListener('storage', (event) => {
        if (event.key !== CHOICE_KEY) return;
        const code = isSupported(event.newValue) ? event.newValue : null;
        if (code && code !== language()) void dictionary(code).then((messages) => apply(code, messages));
    });
}

/** Подписка на смену языка; возвращает отписку. */
export function onLanguageChange(listener: (code: string) => void): () => void {
    listeners.add(listener);
    return () => listeners.delete(listener);
}

/** Текущий язык как состояние компонента: перерисовка при смене. */
export function useLanguage(): string {
    const [code, setCode] = useState(language());
    useEffect(() => onLanguageChange(setCode), []);
    return code;
}
