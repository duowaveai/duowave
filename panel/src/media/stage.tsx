// Одна вещь движка показа (gateway/media): фото, видео, звук или 3D-модель (model3d.tsx) — то, что показывает просмотрщик пульта (viewer.tsx) и
// окно экрана компьютера (screen/page.tsx). Видео и звук — с кнопками браузера: перемотка, громкость, во весь экран.
// Не загрузилось — сначала новая ссылка (шлюз мог перезапуститься и забыть ключ), потом «браузер это не показывает» и
// «Скачать оригинал».

import { useEffect, useRef, useState } from 'preact/hooks';

import { MediaLink } from '../api';
import { tr } from '../i18n';
import { IconMusic } from '../icons';
import { mediaSrc, photoSide } from './links';
import { Model3D } from './model3d';
import { Original } from './original';
import '../kit/areas/windows.css';

export interface StageProps {
    link: MediaLink;
    /** A film's picture until it plays: a phone's web view and Safari draw none of their own. */
    poster?: string | null;
    /** Видео и звук начинают сами. */
    autoPlay?: boolean;
    /** С какой секунды играть. */
    at?: number;
    /** Пауза снаружи (голосом, агентом): элемент идёт за ней. */
    paused?: boolean;
    onPause?: () => void;
    onPlay?: () => void;
    onEnded?: () => void;
    /** Где сейчас, в секундах. */
    onTime?: (seconds: number) => void;
    /** Файл не загрузился. true — будет новая ссылка, ждать её; false — показать, что не вышло. */
    onStale?: () => boolean;
    /** Without the browser's controls: whoever has it draws its own (marks/kinds/film.tsx). */
    bare?: boolean;
    /** The element that plays, while it is there. */
    onElement?: (element: HTMLMediaElement | null) => void;
}

/** One address, one stage: what went wrong with the last one is forgotten with a new one. */
export function MediaStage(props: StageProps) {
    return <Stage key={props.link.url} {...props} />;
}

function Stage(props: StageProps) {
    const { link } = props;
    const [failed, setFailed] = useState(false);
    // The hub gives a file the same address for hours, and a tag does not load the same one twice: the link that came for
    // a broken one draws the tag anew.
    const broken = useRef<MediaLink | null>(null);
    const [tries, setTries] = useState(0);
    useEffect(() => {
        if (!broken.current || broken.current === link) return;
        broken.current = null;
        setTries((now) => now + 1);
    }, [link]);
    const broke = (): void => {
        if (props.onStale?.()) broken.current = link;
        else setFailed(true);
    };
    if (failed) return <Unplayable link={link} />;
    if (link.kind === 'image') return <Photo key={tries} link={link} onError={broke} />;
    // A 3D file: a `.glb` turns; a file to print (3MF, STL, STEP, OBJ) is only downloaded.
    if (link.kind === 'model' && link.mime && link.mime !== 'model/gltf-binary') return <Unplayable link={link} />;
    if (link.kind === 'model')
        return (
            <div class="k-win-x-media-model">
                <Model3D src={mediaSrc(link)} caption={link.title} height="min(92vw, 80vh)" />
            </div>
        );
    return <Player key={tries} {...props} onError={broke} />;
}

/** Фото: большой снимок камеры и HEIC — уменьшенным шлюзом; не нарисовалось как есть — ещё раз уменьшенным. */
function Photo({ link, onError }: { link: MediaLink; onError: () => void }) {
    const [side, setSide] = useState(photoSide(link));
    return <img class="k-win-x-media-photo" src={mediaSrc(link, side)} alt={link.title ?? ''} draggable={false} onError={() => (side ? onError() : setSide(2048))} />;
}

function Player({ link, poster, autoPlay, at, paused, onPause, onPlay, onEnded, onTime, bare, onElement, onError }: StageProps & { onError: () => void }) {
    const media = useRef<HTMLVideoElement & HTMLAudioElement>(null);
    useEffect(() => {
        const element = media.current;
        if (!element || paused === undefined) return;
        if (paused && !element.paused) element.pause();
        if (!paused && element.paused && !element.ended) void element.play().catch(() => {});
    }, [paused]);
    useEffect(() => {
        onElement?.(media.current);
        return () => onElement?.(null);
    }, []);
    const own = {
        ref: media,
        src: mediaSrc(link),
        controls: !bare,
        autoPlay: !!autoPlay && !paused,
        preload: 'metadata' as const,
        onLoadedMetadata: () => {
            if (at && media.current) media.current.currentTime = at;
        },
        onTimeUpdate: () => media.current && onTime?.(media.current.currentTime),
        onPause: () => {
            const element = media.current;
            if (element && !element.ended) onPause?.();
        },
        onPlay: () => onPlay?.(),
        onEnded: () => onEnded?.(),
        onError,
    };
    if (link.kind === 'video') return <video class="k-win-x-media-video" {...own} poster={poster ?? undefined} playsInline />;
    return (
        <div class="k-win-x-media-audio">
            <div class="k-win-x-media-art" aria-hidden="true">
                <IconMusic size={56} />
            </div>
            <p class="k-win-x-media-art-title">{link.title}</p>
            <audio class="k-win-x-media-player" {...own} />
        </div>
    );
}

function Unplayable({ link }: { link: MediaLink }) {
    const [said, setSaid] = useState<string | null>(null);
    return (
        <div class="k-win-x-media-none" role="status">
            <p>{link.kind === 'image' ? tr.media.notShown : link.kind === 'model' ? tr.media.model3dFile : tr.media.notPlayed}</p>
            <Original link={link} look="k-win-x-media-btn is-text" say={setSaid}>
                <span>{tr.media.original}</span>
            </Original>
            {said && <p>{said}</p>}
        </div>
    );
}
