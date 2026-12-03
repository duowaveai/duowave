// Общий 3D-просмотр пульта (docs/plans/models-3d.md, «A shared 3D view»): модель `.glb` крутят пальцем или мышью,
// приближают двумя пальцами или колёсиком, сама медленно поворачивается, пока её не тронули. Один компонент на всё:
// деталь `model3d` карточки, просмотрщик пульта (`openMedia` открывает `.glb`, как фото), окно приложения (`Model3D` из
// SDK окна). three.js — отдельным куском (model3d-engine.ts), грузится, только когда модель на экране. Пока модели нет,
// где WebGL нет или модель больше 20 МБ — картинка `poster`, если её дали.

import { useEffect, useRef, useState } from 'preact/hooks';

import { tr } from '../i18n';
import { IconExpand } from '../icons';
import type { Mounted } from './model3d-engine';
import './model3d.css';

/** Больше — не крутим: столько байт держит память телефона, и столько шлюз отдаёт картинкой карточки. */
export const MODEL3D_MOST = 20 * 1024 * 1024;

export interface Model3DProps {
    /** Адрес `.glb` (движок показа, `/media/v/<ключ>`): пульт берёт его сам. */
    src?: string | null;
    /** Или байты модели — так окно приложения получает их через пульт (своей сети у окна нет). */
    load?: (() => Promise<ArrayBuffer>) | null;
    /** Картинка, пока модель грузится, и где 3D нет. */
    poster?: string | null;
    caption?: string;
    /** «Во весь экран»: нет — нет и кнопки. */
    onExpand?: () => void;
    /** Высота, CSS; по умолчанию квадрат по ширине. */
    height?: string;
}

let webgl: boolean | null = null;

/** Рисует ли здесь WebGL: спрашивается один раз. */
export function canDraw3d(): boolean {
    if (webgl !== null) return webgl;
    try {
        const canvas = document.createElement('canvas');
        webgl = !!(canvas.getContext('webgl2') ?? canvas.getContext('webgl'));
    } catch {
        webgl = false;
    }
    return webgl;
}

async function bytesOf(src: string): Promise<ArrayBuffer> {
    const answer = await fetch(src);
    if (!answer.ok) throw new Error(`HTTP ${answer.status}`);
    const length = Number(answer.headers.get('content-length') ?? 0);
    if (length > MODEL3D_MOST) throw new RangeError('too big');
    return answer.arrayBuffer();
}

type State = 'loading' | 'shown' | 'failed' | 'big' | 'nogl';

export function Model3D({ src, load, poster, caption, onExpand, height }: Model3DProps) {
    const stage = useRef<HTMLDivElement>(null);
    const [state, setState] = useState<State>('loading');
    const mounted = useRef<Mounted | null>(null);

    useEffect(() => {
        if (!src && !load) return;
        if (!canDraw3d()) {
            setState('nogl');
            return;
        }
        let alive = true;
        setState('loading');
        (async () => {
            const bytes = load ? await load() : await bytesOf(String(src));
            if (bytes.byteLength > MODEL3D_MOST) throw new RangeError('too big');
            const { mountModel } = await import('./model3d-engine');
            if (!alive || !stage.current) return;
            const made = await mountModel(stage.current, bytes);
            if (!alive) {
                made.dispose();
                return;
            }
            mounted.current = made;
            setState('shown');
        })().catch((error: unknown) => {
            if (alive) setState(error instanceof RangeError ? 'big' : 'failed');
        });
        return () => {
            alive = false;
            mounted.current?.dispose();
            mounted.current = null;
        };
    }, [src, load]);

    const note = state === 'loading' ? tr.media.model3dLoading : state === 'failed' ? tr.media.model3dFailed : state === 'big' ? tr.media.model3dTooBig : state === 'nogl' ? tr.media.model3dNoGl : null;
    return (
        <figure class="k-model3d" data-state={state}>
            <div class="k-model3d-box" style={height ? { height } : undefined}>
                {poster && state !== 'shown' && <img class="k-model3d-poster" src={poster} alt={caption ?? ''} draggable={false} />}
                <div ref={stage} class="k-model3d-stage" role="img" aria-label={caption ?? tr.media.model3d} title={state === 'shown' ? tr.media.model3dHint : undefined} onDblClick={() => mounted.current?.reset()} />
                {note && (
                    <p class="k-small k-model3d-note" role="status">
                        {note}
                    </p>
                )}
                {onExpand && (
                    <button type="button" class="k-model3d-expand" aria-label={tr.media.fullscreen} title={tr.media.fullscreen} onClick={onExpand}>
                        <IconExpand size={16} />
                    </button>
                )}
            </div>
            {caption && <figcaption class="k-small">{caption}</figcaption>}
        </figure>
    );
}
