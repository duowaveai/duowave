#!/usr/bin/env node
/**
 * Значки встроенных приложений и подключений без знака бренда: цветные плоские значки Fluent Emoji (Microsoft, MIT).
 * Скачивает закреплённый набор @iconify-json/fluent-emoji-flat, берёт из него только выбранные значки и пишет
 * src/app-icons.ts и тот же набор для шлюза — crates/duowave-apps/src/icons/app-icons.json (хаб отдаёт значок телефону
 * картинкой, docs/plans/mobile-app.md); те же входы всегда дают те же файлы: версия закреплена, в выводе нет дат.
 *
 *   node panel/scripts/app-icons.mjs                скачать и записать
 *   node panel/scripts/app-icons.mjs --cache DIR    скачанное — в DIR; в следующий раз оттуда, без сети
 *   node panel/scripts/app-icons.mjs --check        сравнить с файлом на диске и ничего не писать (код 1 — устарел)
 *
 * Без зависимостей: Node 20+. Скачанное — только данные: каждый значок проходит строгий разбор (только фигуры и
 * заливки, без ссылок, стилей и скриптов), прежде чем попасть в код, который пульт вставляет как разметку.
 */
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const PANEL = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const OUT = join(PANEL, 'src/app-icons.ts');
const OUT_JSON = join(PANEL, '../crates/duowave-apps/src/icons/app-icons.json');
const SOURCE = {
    title: 'Fluent Emoji (Flat)',
    pkg: '@iconify-json/fluent-emoji-flat',
    version: '1.2.6',
    license: 'MIT',
    home: 'https://github.com/microsoft/fluentui-emoji',
};

/** Приложение или подключение → значок. Ключ — id пакета (packages/bundled.json) или id подключения. */
const ICONS = [
    ['p-ad07a08e06e1', 'sun', 'Погода'],
    ['p-a2fd1d7eb8a4', 'radio', 'Радио'],
    ['p-d530e4cef817', 'newspaper', 'Новости'],
    ['p-e28975f15f73', 'coin', 'Курсы валют'],
    ['p-e59ba6aee1e0', 'compass', 'Что дальше'],
    ['p-e99d4491bc27', 'file-folder', 'Папки'],
    ['p-f6139e89b6b5', 'open-book', 'Сказки'],
    ['p-d31a99a7e5b1', 'shopping-cart', 'Список покупок'],
    ['p-8c4a0cef4bae', 'calendar', 'Календарь'],
    ['p-1d5783476a25', 'video-game', 'Игры'],
    ['p-19a3d37a21ff', 'headphone', 'Своя музыка'],
    ['p-53cd409ecea7', 'sunrise', 'Утреннее'],
    ['p-6d9f10977863', 'snake', 'Неон-змейка'],
    ['p-7334b3fd20b1', 'house', 'Умный дом'],
    ['weather', 'sun', 'подключение «Погода»'],
    ['agent', 'robot', 'агент без знака бренда'],
];

const args = process.argv.slice(2);
const check = args.includes('--check');
const cacheAt = args.indexOf('--cache');
const cache = cacheAt >= 0 ? resolve(args[cacheAt + 1]) : null;

async function loadSet() {
    const name = `${SOURCE.pkg.replace('/', '__')}@${SOURCE.version}.json`;
    if (cache && existsSync(join(cache, name))) return JSON.parse(readFileSync(join(cache, name), 'utf8'));
    const url = `https://cdn.jsdelivr.net/npm/${SOURCE.pkg}@${SOURCE.version}/icons.json`;
    const response = await fetch(url);
    if (!response.ok) throw new Error(`${url}: ${response.status}`);
    const text = await response.text();
    if (cache) {
        mkdirSync(cache, { recursive: true });
        writeFileSync(join(cache, name), text);
    }
    return JSON.parse(text);
}

const TAGS = new Set(['g', 'path', 'circle', 'ellipse', 'rect']);
const ATTRS = new Set(['d', 'fill', 'fill-rule', 'clip-rule', 'fill-opacity', 'opacity', 'cx', 'cy', 'r', 'rx', 'ry', 'x', 'y', 'width', 'height']);

/** Только фигуры с заливкой: всё остальное останавливает скрипт, а не теряется молча. */
function checked(body, where) {
    for (const [, close, tag, rest] of body.matchAll(/<(\/?)([a-zA-Z][\w:-]*)\b([^>]*)>/g)) {
        if (!TAGS.has(tag)) throw new Error(`${where}: тег <${tag}> не ждали`);
        if (close) continue;
        const left = rest.replace(/\/\s*$/, '').replace(/([\w:-]+)\s*=\s*"([^"]*)"/g, (_, key, value) => {
            if (!ATTRS.has(key)) throw new Error(`${where}: атрибут ${key} не ждали`);
            if (key === 'fill' && !/^(none|#[\da-f]{3,8})$/i.test(value)) throw new Error(`${where}: заливка «${value}»`);
            if (key !== 'fill' && !/^[\d\s.,+\-a-zA-Z]*$/.test(value)) throw new Error(`${where}: ${key}=«${value}»`);
            return '';
        });
        if (left.trim()) throw new Error(`${where}: лишнее в теге <${tag}>: ${left.trim()}`);
    }
    if (/<!|&/.test(body)) throw new Error(`${where}: сущности и комментарии не ждали`);
    return body;
}

const set = await loadSet();
const used = [...new Set(ICONS.map(([, icon]) => icon))];
const shapes = used.map((icon) => {
    const entry = set.icons?.[icon];
    if (!entry) throw new Error(`${SOURCE.pkg}@${SOURCE.version}: нет значка «${icon}»`);
    const width = entry.width ?? set.width ?? 16;
    const height = entry.height ?? set.height ?? 16;
    return { icon, viewBox: `0 0 ${width} ${height}`, body: checked(entry.body, icon) };
});

const lines = [
    '// Сгенерировано скриптом panel/scripts/app-icons.mjs — руками не править: поправьте скрипт и запустите его снова.',
    '//',
    `// Источник, версия закреплена: ${SOURCE.title} — npm ${SOURCE.pkg}@${SOURCE.version}, ${SOURCE.license}, ${SOURCE.home}.`,
    '// Лицензия и уведомление — panel/THIRD_PARTY.md. Значки цветные и рисуются как есть, на стеклянной плитке.',
    '',
    'export interface AppEmoji {',
    '    viewBox: string;',
    '    /** Разметка значка: только фигуры с заливкой, её проверил скрипт. */',
    '    body: string;',
    '}',
    '',
    'const SHAPES: Record<string, AppEmoji> = {',
    ...shapes.map((shape) => `    ${JSON.stringify(shape.icon)}: { viewBox: ${JSON.stringify(shape.viewBox)}, body: ${JSON.stringify(shape.body)} },`),
    '};',
    '',
    '/** Значок по id встроенного приложения или подключения. */',
    'export const APP_EMOJI: Record<string, AppEmoji> = {',
    ...ICONS.map(([id, icon, title]) => `    ${JSON.stringify(id)}: SHAPES[${JSON.stringify(icon)}], // ${title}`),
    '};',
    '',
];
const text = lines.join('\n');
// Для шлюза: рисунки и какой значок у какого id, без комментариев.
const json = `${JSON.stringify(
    {
        source: `${SOURCE.pkg}@${SOURCE.version}`,
        shapes: Object.fromEntries(shapes.map((shape) => [shape.icon, { viewBox: shape.viewBox, body: shape.body }])),
        icons: Object.fromEntries(ICONS.map(([id, icon]) => [id, icon])),
    },
    null,
    1,
)}\n`;
const files = [
    [OUT, text],
    [OUT_JSON, json],
];

if (check) {
    const stale = files.filter(([file, want]) => (existsSync(file) ? readFileSync(file, 'utf8') : '') !== want);
    for (const [file] of stale) console.error(`${file} устарел: запустите node panel/scripts/app-icons.mjs`);
    if (stale.length) process.exit(1);
    console.log('src/app-icons.ts и app-icons.json шлюза в порядке');
} else {
    for (const [file, want] of files) writeFileSync(file, want);
    console.log(`src/app-icons.ts: ${ICONS.length} значков, ${shapes.length} рисунков, ${text.length} байт; app-icons.json шлюза: ${json.length} байт`);
}
