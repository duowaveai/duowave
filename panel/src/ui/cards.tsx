// An item of a list and its button, with the kit's look (docs/plans/one-interface.md, stage 9). The exports and their
// props stay as they were: screens not yet rebuilt and apps' windows (frame/sdk.tsx) use them.

import type { ComponentChildren } from 'preact';

import { Button, Chip, ChipButton, StatusDot } from '../kit/parts';
import '../kit/areas/windows.css';

/** Что у карточки сказать о себе: подсказка, предупреждение (можно пройти) или ошибка последнего нажатия. */
export interface CardNote {
    notice?: string;
    warning?: string;
    error?: string;
}

/** A label of an item, as its callers name it (`pill-own`, `pill-yandex`…), in the kit's tones. */
function Label({ text, cls }: { text: string; cls: string }) {
    if (/\bpill-own\b|\bchip-lime\b/.test(cls)) return <Chip tone="ok">{text}</Chip>;
    if (/\bpill-yandex\b/.test(cls)) return <Chip tone="warn">{text}</Chip>;
    if (/\bpill-error\b/.test(cls)) return <span class="k-chip k-win-x-chip-danger">{text}</span>;
    if (/\bpill-agent\b|\bchip-agent\b/.test(cls)) return <span class="k-chip k-win-x-chip-agent">{text}</span>;
    return <Chip>{text}</Chip>;
}

/**
 * Одна строка списка: слева кто это (значок, имя, метки, строка под ним), справа чем управлять, под ней — её
 * собственные слова. В рамке группы (`RowGroup`) черты между строками рисует группа, вне её — сами строки.
 */
export function Card({
    title,
    badge,
    description,
    meta,
    note,
    action,
    children,
    icon,
    pills,
}: {
    title: string;
    badge?: string;
    description: string;
    meta?: string;
    note?: CardNote;
    action: ComponentChildren;
    children?: ComponentChildren;
    /** Круглый значок слева: знак сервиса у провайдеров и серверов. */
    icon?: ComponentChildren;
    /** Плашки после имени: где работает (дома, облако), отвечает ли сейчас. */
    pills?: Array<{ text: string; cls: string }>;
}) {
    return (
        <div class="k-win-x-item">
            <div class="k-win-x-item-row">
                {icon}
                <div class="k-row-main">
                    <span class="k-row-t k-win-x-item-title">
                        {title}
                        {badge && <span class="k-chip k-win-x-chip-agent">{badge}</span>}
                        {pills?.map((pill) => <Label key={pill.text} text={pill.text} cls={pill.cls} />)}
                        {meta && <span class="k-win-x-meta">{meta}</span>}
                    </span>
                    <span class="k-row-s">{description}</span>
                </div>
                {action && <div class="k-row-end">{action}</div>}
            </div>
            {note?.notice && <p class="k-win-x-line is-ok">{note.notice}</p>}
            {note?.warning && (
                <p class="k-win-x-line is-text" role="status">
                    <StatusDot tone="warn" />
                    {note.warning}
                </p>
            )}
            {note?.error && (
                <p class="k-win-x-line is-error" role="alert">
                    {note.error}
                </p>
            )}
            {children}
        </div>
    );
}

/**
 * Кнопка справа: управляет строкой. `on` — выбранный вариант из нескольких (кольцо, как у чипа); `tone: 'on'` — главное
 * действие (тёмная: лайм у одного микрофона); `tone: 'yandex'` — действие, что уходит из дома (янтарная точка).
 */
export function Action({
    on,
    label,
    tone = 'off',
    busy = false,
    disabled = false,
    onClick,
}: {
    on?: boolean;
    label: string;
    tone?: 'off' | 'on' | 'yandex';
    /** Эта кнопка сама занята: крутится спиннер. */
    busy?: boolean;
    /** Нажать пока нельзя (ждём другое): кнопка приглушена, без спиннера. */
    disabled?: boolean;
    onClick: () => void;
}) {
    if (on !== undefined)
        return (
            <ChipButton selected={on} disabled={busy || disabled} icon={busy ? <span class="k-spinner" aria-hidden="true" /> : undefined} onClick={onClick}>
                {label}
            </ChipButton>
        );
    return (
        <Button
            kind={tone === 'on' ? 'dark' : 'plain'}
            busy={busy}
            disabled={disabled}
            icon={tone === 'yandex' ? <StatusDot tone="warn" /> : undefined}
            onClick={onClick}
        >
            {label}
        </Button>
    );
}
