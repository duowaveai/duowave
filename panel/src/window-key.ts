// Ключ окна приложения (docs/plans/onboarding-computer.md, часть K): приложение DuoWave кладёт его скриптом окна, до
// любого скрипта пульта, и только в верхнюю страницу своего шлюза. Пульт берёт его здесь один раз — первым модулем
// main.tsx — и убирает из страницы: дальше он только в памяти этого модуля и уходит одним запросом, своему шлюзу, в
// своём заголовке (`api.windowSession`). Другие окна приложения (полоса, окна экрана) ключа не получают: им хватает
// сессии, которую получило главное окно.

declare global {
    interface Window {
        __duowaveWindowKey?: string;
    }
}

let key: string | null = null;

try {
    const given = window.__duowaveWindowKey;
    if (typeof given === 'string' && given.length >= 32 && window.top === window.self) key = given;
    delete window.__duowaveWindowKey;
} catch {
    key = null;
}

/** Ключ окна приложения; null — пульт открыт не в нём (браузер, телефон). */
export function windowKey(): string | null {
    return key;
}
