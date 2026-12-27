// Языки пульта (docs/plans/i18n.md, docs/plans/panel-languages.md). Русский и английский — в сборке пульта; остальные
// приходят со шлюза языковым пакетом (`GET /api/v1/language` → `panel`), когда наш сервер его выложил. Новый язык —
// строка здесь и черновик в `locales/<код>/` (scripts/i18n/draft-panel.mjs); в сборку он не входит.

export interface LanguageInfo {
    /** Основной подтег BCP 47: `ru`, `en`, `de`… */
    code: string;
    /** Самоназвание: так язык подписан в выборе на любом языке пульта. */
    name: string;
    /** Название по-английски: для поиска и подсказок. */
    english: string;
    /** Письмо справа налево. */
    rtl?: boolean;
    /** Словарь в сборке пульта; иначе — пакет со шлюза. */
    builtIn?: boolean;
    /** Не предлагать, даже когда пакет есть: урду ждёт зеркальной панели (этап 7 плана). */
    hidden?: boolean;
}

/** In the order of every choice of a language: English first, Russian lower among the rest (owner, 25.12). */
export const LANGUAGES: LanguageInfo[] = [
    { code: 'en', name: 'English', english: 'English', builtIn: true },
    { code: 'de', name: 'Deutsch', english: 'German' },
    { code: 'es', name: 'Español', english: 'Spanish' },
    { code: 'fr', name: 'Français', english: 'French' },
    { code: 'pt', name: 'Português', english: 'Portuguese' },
    { code: 'ru', name: 'Русский', english: 'Russian', builtIn: true },
    { code: 'uk', name: 'Українська', english: 'Ukrainian' },
    { code: 'tr', name: 'Türkçe', english: 'Turkish' },
    { code: 'id', name: 'Bahasa Indonesia', english: 'Indonesian' },
    { code: 'tl', name: 'Tagalog', english: 'Tagalog' },
    { code: 'vi', name: 'Tiếng Việt', english: 'Vietnamese' },
    { code: 'hi', name: 'हिन्दी', english: 'Hindi' },
    { code: 'bn', name: 'বাংলা', english: 'Bengali' },
    { code: 'ur', name: 'اردو', english: 'Urdu', rtl: true, hidden: true },
];

/** Язык исходных текстов: его словарь полный и всегда в сборке. */
export const SOURCE_LANGUAGE = 'ru';

/** Язык, когда система человека говорит на языке, которого у пульта нет. */
export const FALLBACK_LANGUAGE = 'en';

/** Язык со шлюза: черновик ли он и есть ли его пакет на шлюзе уже (а не только на нашем сервере). */
export interface OfferedLanguage {
    code: string;
    status: 'draft' | 'checked';
    here: boolean;
    version?: number;
}

/** Языки, которые шлюз может дать пульту, кроме встроенных. */
let offered = new Map<string, OfferedLanguage>();

export function setOffered(languages: readonly OfferedLanguage[]): void {
    offered = new Map(languages.map((language) => [language.code, language]));
}

export function offeredLanguage(code: string): OfferedLanguage | undefined {
    return offered.get(code);
}

/** `en-GB` → `en`; не код языка — null. */
export function baseOf(tag: string | null | undefined): string | null {
    const base = (tag ?? '').trim().toLowerCase().split(/[-_]/)[0];
    return /^[a-z]{2,3}$/.test(base) ? base : null;
}

export function isBuiltIn(code: string | null | undefined): boolean {
    return !!code && LANGUAGES.some((language) => language.code === code && language.builtIn);
}

/** Язык, который пульт может показать: встроенный или с пакетом на шлюзе либо на нашем сервере; скрытый — нет. */
export function isSupported(code: string | null | undefined): code is string {
    const info = code ? languageInfo(code) : undefined;
    return !!info && !info.hidden && (!!info.builtIn || offered.has(info.code));
}

/** Языки для выбора: встроенные и те, что шлюз может дать. */
export function panelLanguages(): LanguageInfo[] {
    return LANGUAGES.filter((language) => isSupported(language.code));
}

export function languageInfo(code: string): LanguageInfo | undefined {
    return LANGUAGES.find((language) => language.code === code);
}
