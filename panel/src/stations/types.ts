/** Что колонка делает сейчас: рисунок показывает это кольцом и своей анимацией. */
export type StationStage = 'idle' | 'listen' | 'think' | 'speak';

/**
 * Входы любого рисунка колонок — одни на все модели, поэтому дашборд не знает, какая модель нарисована.
 * Новая модель — её корпус в models.tsx и строка в реестре (index.ts).
 */
export interface StationArtProps {
    /** Цвет корпуса из тех, что знает рисунок; незнакомый — его первый. */
    skin?: string;
    /** Вариант с часами на корпусе (у Лайт 2 есть и без них); по умолчанию — с часами. */
    clock?: boolean;
    /** Наклейка-котик на фасаде (у Лайт 2 они лежат в коробке); у моделей без наклеек не рисуется. */
    sticker?: boolean;
    /** Цвет кольца — кто сейчас отвечает: CSS-цвет или var(--bar-own) и подобные. */
    ring: string;
    stage: StationStage;
    /** Колонка не в сети: кольцо не дышит. */
    offline?: boolean;
    /** Часовой пояс колонки (из её синхронизации): часы на корпусе идут по её времени, без него — по браузеру. */
    timeZone?: string;
}

/** Значок колонки в шапке и списке — её силуэт в цвете корпуса. */
export interface StationGlyphProps {
    color?: string | null;
    size?: number;
}

/**
 * The display on a model's front, in millimetres: a point is A(x) + y·B(x), x to the right of its middle and y up. A and
 * B are given by their powers of x, so the signs lie on a round front as they do on the speaker.
 */
export interface Dial {
    a: Array<[number, number]>;
    b: Array<[number, number]>;
}

/** A file of pictures/ and what it says of its model, in the units of the frame (240 by 200). */
export interface Picture {
    src: string;
    /** The body: left, top, right, bottom. */
    box: [number, number, number, number];
    /** The light of the assistant: its outline and, where it goes around something, the edge of that. */
    light: string[];
    /** The middle of the light, half its width and half its height. */
    at: [number, number, number, number];
    /** Where the speaker stands: the middle, half the width and half the height. */
    foot: [number, number, number, number];
    dial?: Dial;
    /** The hub's id of a colour → the paint; after a slash, the second paint of a model that has two. */
    colors: Record<string, string>;
}
