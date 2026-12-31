// Картинки и звук пакетов: аватар персонажа, превью каталога, фразы-пробники. Шлюз отдаёт их по ключу входа, а
// `<img src>` и `<audio src>` ключ не передают — поэтому fetch в blob (api.media), один раз на адрес за жизнь страницы.

import { useEffect, useState } from 'preact/hooks';

import { api } from '../api';
import { useAudio } from '../audio';
import { tr } from '../i18n';
import { Mark } from '../kit/frame';
import { KPlay, KStop } from '../kit/icons';
import { useUid } from '../kit/uid';
import '../kit/areas/windows.css';

const cache = new Map<string, Promise<string | null>>();
/** The pictures that are here already: one drawn again stands at once. */
const here = new Map<string, string>();

/** The file of an address on the gateway as one for `<img src>`, asked for once. */
export function load(url: string): Promise<string | null> {
    let entry = cache.get(url);
    if (!entry) {
        entry = api
            .media(url)
            .then((blob) => {
                const made = URL.createObjectURL(blob);
                here.set(url, made);
                return made;
            })
            .catch(() => {
                cache.delete(url); // не вышло — попробуем при следующем показе
                return null;
            });
        cache.set(url, entry);
    }
    return entry;
}

/** Адрес картинки шлюза, годный для `<img src>`; null — пока грузится, не загрузилась или адреса нет. */
export function useMediaUrl(url?: string | null): string | null {
    return useMedia(url).src;
}

/** The same, and whether it is still on its way. */
export function useMedia(url?: string | null): { src: string | null; coming: boolean } {
    const [got, setGot] = useState<{ url: string; src: string | null } | null>(null);
    useEffect(() => {
        if (!url || here.has(url)) return;
        let alive = true;
        void load(url).then((src) => alive && setGot({ url, src }));
        return () => {
            alive = false;
        };
    }, [url]);
    if (!url) return { src: null, coming: false };
    const src = here.get(url) ?? null;
    return { src, coming: !src && got?.url !== url };
}

/** Цвет из пакета — только #RGB…#RRGGBBAA: значение идёт в стиль. */
export const safeColor = (color?: string | null): string | undefined => (color && /^#[0-9a-f]{3,8}$/i.test(color) ? color : undefined);

/**
 * Знак голосового помощника самой колонки (режим «Алиса»: отвечает она, а не DuoWave): звуковая волна — пять скруглённых столбиков
 * на градиенте от пурпурного к фиолетовому. Свой рисунок, не логотип Яндекса: их знаки пульт не рисует (THIRD_PARTY.md).
 */
export function VoiceMark() {
    const id = useUid();
    return (
        <svg class="k-win-x-mark" viewBox="0 0 96 96" aria-hidden="true">
            <defs>
                <linearGradient id={id} x1="0.15" y1="0.95" x2="0.85" y2="0.1">
                    <stop offset="0" stop-color="#D02CF2" />
                    <stop offset="0.55" stop-color="#7A2CFF" />
                    <stop offset="1" stop-color="#4A2BFF" />
                </linearGradient>
            </defs>
            <circle cx="48" cy="48" r="48" fill={`url(#${id})`} />
            <g fill="#FFFFFF">
                <rect x="23" y="40" width="8" height="16" rx="4" />
                <rect x="35" y="31" width="8" height="34" rx="4" />
                <rect x="47" y="24" width="8" height="48" rx="4" />
                <rect x="59" y="33" width="8" height="30" rx="4" />
                <rect x="71" y="41" width="8" height="14" rx="4" />
            </g>
        </svg>
    );
}

/**
 * Аватар: картинка пакета, а без неё — знак ДиВи у встроенного персонажа (builtin) или первая буква имени в цвете персонажа, в белом круге с
 * тонким кольцом, как значок в шапке окна на досках (docs/plans/one-interface.md, stage 9).
 */
export function Avatar({
    src,
    title,
    color,
    size = 'md',
    builtin,
}: {
    src?: string | null;
    title: string;
    color?: string | null;
    size?: 'sm' | 'md' | 'lg';
    builtin?: boolean;
}) {
    const url = useMediaUrl(src);
    const tint = safeColor(color);
    const cls = `k-win-x-avatar${size === 'sm' ? ' is-sm' : size === 'lg' ? ' is-lg' : ''}${!url && builtin ? ' is-mark' : ''}`;
    return (
        <span class={cls} style={tint ? { '--char-color': tint } : undefined} aria-hidden="true">
            {url ? <img src={url} alt="" /> : builtin ? <Mark size={size === 'sm' ? 40 : size === 'lg' ? 96 : 64} /> : (title.trim()[0] ?? '?').toUpperCase()}
        </span>
    );
}

/** ▶ послушать фразу-пробник: слышно до установки и без модели. Звучит одно за раз. `className` — для экранов, что
 *  ещё ставят свой вид. */
export function PlayButton({ id, url, label, className = 'k-win-x-play' }: { id: string; url?: string | null; label: string; className?: string }) {
    const audio = useAudio();
    if (!url) return null;
    const key = `media:${id}:${url}`;
    const playing = audio.playing === key;
    return (
        <button
            type="button"
            class={className}
            aria-pressed={playing}
            aria-label={playing ? tr.ui.stop : tr.ui.listen(label)}
            title={playing ? tr.ui.stop : tr.ui.listen(label)}
            onClick={(event) => {
                event.stopPropagation();
                void audio.toggle(key, () => api.media(url));
            }}
        >
            {playing ? <KStop size={16} /> : <KPlay size={16} />}
        </button>
    );
}
