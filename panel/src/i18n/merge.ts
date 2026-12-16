// Словарь поверх запасного (docs/plans/i18n.md, docs/plans/panel-languages.md): отдельно от index.ts, чтобы проверки
// пульта (scripts/panel-check.ts) брали его без сборщика.

function isObject(value: unknown): value is Record<string, unknown> {
    return !!value && typeof value === 'object' && !Array.isArray(value);
}

/**
 * Словарь с запасными: чего нет в `over`, берётся из `base`. Строка не того вида (функция вместо строки и наоборот) или
 * функция с другим числом параметров — тоже из `base`: пакет, сделанный под другую версию пульта, даёт английский, а
 * не неверную строку.
 */
export function merged<T>(base: T, over: unknown): T {
    if (!isObject(over) || !isObject(base)) return fits(base, over) ? (over as T) : base;
    const out: Record<string, unknown> = { ...base };
    for (const [key, value] of Object.entries(over)) {
        const was = out[key];
        if (isObject(value) && isObject(was)) out[key] = merged(was, value);
        else if (was === undefined ? value !== undefined && value !== null : fits(was, value)) out[key] = value;
    }
    return out as T;
}

function fits(base: unknown, over: unknown): boolean {
    if (over === undefined || over === null) return false;
    if (typeof base === 'function') return typeof over === 'function' && over.length === base.length;
    if (typeof base === 'string') return typeof over === 'string';
    if (isObject(base)) return isObject(over);
    return true;
}
