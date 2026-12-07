// Значки встроенных приложений (packages/*, bundled.json; ключ — случайный id пакета): цветные плоские значки
// Fluent Emoji на стеклянной плитке (выбор владельца 07.12 — вместо нарисованных кодом логотипов). Набор и выбор
// значков — panel/scripts/app-icons.mjs, он пишет src/app-icons.ts. Своих приложений это не касается: у них — их
// картинка или буква (ui/app-icon.tsx).

import { APP_EMOJI, type AppEmoji } from '../app-icons';

/** Значок встроенного приложения по id пакета (с `package.` или без). */
function builtinEmoji(id: string): AppEmoji | undefined {
    const key = id.replace(/^package\./, '');
    return key.startsWith('p-') && Object.prototype.hasOwnProperty.call(APP_EMOJI, key) ? APP_EMOJI[key] : undefined;
}

/** Есть ли у приложения свой значок (встроенные приложения). */
export function hasBuiltinLogo(id: string): boolean {
    return builtinEmoji(id) !== undefined;
}

/** Цветной значок без плитки. Разметку значка проверил скрипт: только фигуры с заливкой. */
export function Emoji({ icon, size }: { icon: AppEmoji; size: number }) {
    // biome-ignore lint/security/noDangerouslySetInnerHtml: разметка из src/app-icons.ts, её проверил scripts/app-icons.mjs
    return <svg aria-hidden="true" viewBox={icon.viewBox} width={size} height={size} style={{ display: 'block' }} dangerouslySetInnerHTML={{ __html: icon.body }} />;
}

/** Значок встроенного приложения без плитки — для чужих плиток (строки списка, карточки каталога). */
export function BuiltinGlyph({ id, size }: { id: string; size: number }) {
    const icon = builtinEmoji(id);
    return icon ? <Emoji icon={icon} size={size} /> : null;
}

/** Значок встроенного приложения на стеклянной плитке — «Мои» и ярлык стола. */
export function BuiltinLogo({ id, size }: { id: string; size: number }) {
    const icon = builtinEmoji(id);
    if (!icon) return null;
    return (
        <span class="app-icon is-logo" style={{ width: `${size}px`, height: `${size}px` }} aria-hidden="true">
            <Emoji icon={icon} size={Math.round(size * 0.62)} />
        </span>
    );
}
