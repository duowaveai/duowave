// Fields of the settings windows with the kit's look (docs/plans/one-interface.md, stage 9; board `PcWindow`: the
// caption above, the field of 48 points with the dark ring on focus, a note under it). The exports and their props stay
// as they were: screens not yet rebuilt use them.

import type { ComponentChildren } from 'preact';

import type { ConnectorCheck } from '../api';
import { timeAgo } from '../time';
import { KClose, KPlus } from '../kit/icons';
import { Button, Chip, Field, IconButton, Input, StatusDot } from '../kit/parts';
import { byMode } from '../words';
import { tr } from '../i18n';
import '../kit/areas/windows.css';

/** Поле с подписью над ним и подсказкой под ним. */
export function TextField({
    label,
    value,
    placeholder,
    hint,
    type = 'text',
    inputMode,
    onInput,
}: {
    label: string;
    value: string;
    placeholder?: string;
    hint?: ComponentChildren;
    /** `password` — ключ, который вписывают впервые: маски и «убрать» у него нет (их даёт SecretField). */
    type?: 'text' | 'url' | 'number' | 'password';
    inputMode?: 'text' | 'url' | 'numeric' | 'tel';
    onInput: (value: string) => void;
}) {
    return (
        <Field label={label} note={hint}>
            {(id) => (
                <Input
                    id={id}
                    type={type}
                    inputMode={inputMode}
                    autocomplete="off"
                    spellcheck={false}
                    placeholder={placeholder}
                    value={value}
                    onInput={(e) => onInput((e.target as HTMLInputElement).value)}
                />
            )}
        </Field>
    );
}

/**
 * Секрет: что задано — только маской «задан · …a1b2», новое значение вписывают заново. Пустое поле ничего не
 * меняет; «убрать» стирает секрет при сохранении.
 */
export function SecretField({
    label,
    mask,
    value,
    removing,
    placeholder,
    hint,
    onInput,
    onRemove,
}: {
    label: string;
    mask?: { set: boolean; hint?: string };
    value: string;
    /** Отмечено «убрать»: сохранение сотрёт секрет. */
    removing: boolean;
    placeholder?: string;
    hint?: ComponentChildren;
    onInput: (value: string) => void;
    onRemove: (removing: boolean) => void;
}) {
    const state = removing ? tr.ui.secretRemoving : mask?.set ? tr.ui.secretSet(mask.hint ?? '') : tr.ui.secretUnset;
    return (
        <Field
            label={
                <>
                    {label} <Chip tone={mask?.set && !removing ? 'ok' : undefined}>{state}</Chip>
                </>
            }
            note={hint}
        >
            {(id) => (
                <div class="k-win-x-form">
                    <Input
                        id={id}
                        class="k-win-x-grow"
                        type="password"
                        autocomplete="off"
                        spellcheck={false}
                        placeholder={placeholder ?? (mask?.set ? tr.ui.secretNewValue : tr.ui.pasteHere)}
                        value={value}
                        disabled={removing}
                        onInput={(e) => onInput((e.target as HTMLInputElement).value)}
                    />
                    {mask?.set && <Button onClick={() => onRemove(!removing)}>{removing ? tr.ui.secretKeep : tr.ui.secretRemove}</Button>}
                </div>
            )}
        </Field>
    );
}

/** Контакт в листе: заданный раньше (его номер виден последними цифрами), новый или из «Написали боту». */
export interface ContactDraft {
    /** Стабильный ключ строки. */
    key: string;
    name: string;
    /** Имя, под которым контакт сохранён: его номер шлюз сохранит. */
    was?: string;
    hint?: string;
    /** Новый номер; пустой — оставить прежний. */
    to: string;
    /** Из «Написали боту»: номер чата знает только шлюз. */
    stranger?: string;
}

/** Контакты листа в том виде, что ждёт шлюз: имя и новый номер, имя прежнего — или чат написавшего боту. */
export function contactsInput(contacts: ContactDraft[]): Array<Record<string, string>> {
    return contacts
        .filter((contact) => contact.name.trim())
        .map((contact) => {
            const entry: Record<string, string> = { name: contact.name.trim() };
            if (contact.stranger) entry.stranger = contact.stranger;
            else if (contact.to.trim()) entry.to = contact.to.trim();
            else if (contact.was) entry.was = contact.was;
            return entry;
        });
}

/** Итог «Проверить»: зелёная точка — работает, красная — нет, и когда проверяли. */
export function CheckLine({ check }: { check?: ConnectorCheck | null }) {
    if (!check) return null;
    return (
        <p class="k-win-x-line is-text" role="status">
            <StatusDot tone={check.ok ? 'ok' : 'danger'} />
            <span>
                {check.ok ? tr.ui.checkOk : tr.ui.checkFail}: {check.text}
            </span>
            <span class="k-win-x-time">{timeAgo(check.at)}</span>
        </p>
    );
}

/** Откуда настройки: перенесены из .env — и какие строки .env шлюз больше не читает. */
export function EnvNote({ fromEnv, envLeft }: { fromEnv: boolean; envLeft: string[] }) {
    if (!fromEnv && envLeft.length === 0) return null;
    return (
        <p class="k-sub">
            {fromEnv ? tr.ui.envMoved : tr.ui.envHere}
            {envLeft.length > 0 && (
                <>
                    {' '}
                    {tr.ui.envLeft(envLeft.join(', '), envLeft.length)}
                </>
            )}
        </p>
    );
}
