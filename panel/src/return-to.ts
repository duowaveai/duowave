// Где был человек, когда задал первый пароль (docs/plans/onboarding-computer.md, часть K). После пароля шлюз
// перезапускается для домашней сети, окно приложения проходит заставку и открывает пульт заново, с главной. Пульт
// запоминает место до перезапуска и возвращается туда (владелец, 28.11: «окно закрылось, пришлось по новой настройки
// нажимать»). Подключается в main.tsx до пульта: место должно быть в адресе, когда пульт его прочтёт.

const KEY = 'duowave.return-to';
/** Перезапуск дольше не идёт: отметка старше — не от него. */
const FRESH_MS = 3 * 60_000;
/** Страница жива столько после пароля — перезапуска не было (адрес задан в .env): отметка больше не нужна. */
const NO_RESTART_MS = 30_000;

/** Запомнить место перед шагом, после которого шлюз перезапустится. */
export function rememberPlaceForRestart(): void {
    try {
        localStorage.setItem(KEY, JSON.stringify({ hash: location.hash, at: Date.now() }));
    } catch {
        // Хранилище закрыто: после перезапуска — главная, как раньше.
    }
}

/** Шаг не прошёл: перезапуска не будет, отметка не нужна. */
export function forgetPlace(): void {
    try {
        localStorage.removeItem(KEY);
    } catch {
        // нечего убирать
    }
}

/** Шаг прошёл: если страница переживёт перезапуск, которого не было, отметка уходит сама. */
export function forgetPlaceSoon(): void {
    window.setTimeout(forgetPlace, NO_RESTART_MS);
}

/** Пульт открыт с начала (без места в адресе) сразу после перезапуска: вернуть место, где был человек. */
function returnAfterRestart(): void {
    let saved: { hash?: unknown; at?: unknown } | null = null;
    try {
        const raw = localStorage.getItem(KEY);
        if (!raw) return;
        localStorage.removeItem(KEY);
        saved = JSON.parse(raw) as { hash?: unknown; at?: unknown };
    } catch {
        return;
    }
    if (!saved || typeof saved.hash !== 'string' || typeof saved.at !== 'number') return;
    if (!saved.hash || location.hash || Date.now() - saved.at > FRESH_MS) return;
    history.replaceState(history.state, '', `${location.pathname}${location.search}${saved.hash}`);
}

returnAfterRestart();
