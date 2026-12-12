// Поля настроек приложения (docs/plans/voice-creation.md, «Что ему нужно»): одни и те же в карточке установленного
// (screens/plugins.tsx) и в «Примерке» черновика (screens/fitting.tsx). Строка (или выбор), число, да/нет, личное.
// Список (`list`) — элементы с одинаковыми полями, у каждого свои значения и свои ключи (проекты, аккаунты, сервисы):
// элемент добавляют и убирают, его ключи шлюз хранит у себя по элементу и показывает маской.
// Личное (`secret`) шлюз не отдаёт: заданное видно маской, пустое поле уходит маской — значение остаётся прежним. Пока
// поле личного открыто, микрофон пульта выключен (`onPrivate`). The fields have the kit's look (docs/plans/
// one-interface.md, stage 9): the caption above, the field with the dark ring on focus, the description under it.

import { Button, Field, Input, Select } from '../kit/parts';
import { Switch } from './switch';
import { tr } from '../i18n';
import '../kit/areas/windows.css';

/** Маска секрета (ссылка с ключом внутри): значение шлюз не отдаёт, а та же маска при сохранении оставляет прежнее. */
export const SECRET_MASK = '••••••';

/** Настройка, как её видит пульт: из карточки пакета или из того, что нужно черновику. */
export interface SettingFieldSpec {
    key: string;
    title: string;
    type: string;
    description?: string | null;
    options?: string[] | null;
    default?: unknown;
    secret?: boolean;
    /** Приложение работает и без неё (`optional` манифеста): у названия — «можно не заполнять». */
    optional?: boolean;
    /** Что задано сейчас (личное — маской). */
    value?: unknown;
    /** Права ключа словами самого сервиса, как есть, без перевода (docs/plans/app-key-rights.md). */
    needs?: string | null;
    /** Где взять ключ. */
    where?: string | null;
    /** Сервис отказал этому ключу после того, как его вписали: когда и что сказать. */
    refused?: { status: number; host: string; text: string; at: number } | null;
    /** Поля элемента списка (`type: list`). */
    fields?: SettingFieldSpec[] | null;
}

type Item = Record<string, unknown>;

/** Список элементов: у каждого свои поля и ключи; ключ заданного элемента виден маской, пустое поле её и оставит. */
function ListInput({
    field,
    value,
    busy,
    onChange,
    onPrivate,
}: {
    field: SettingFieldSpec;
    value: unknown;
    busy?: boolean;
    onChange: (value: unknown) => void;
    onPrivate?: (open: boolean) => void;
}) {
    const items: Item[] = Array.isArray(value) ? (value as Item[]) : [];
    const was: Item[] = Array.isArray(field.value) ? (field.value as Item[]) : [];
    const fields = field.fields ?? [];
    const named = fields.find((sub) => !sub.secret && sub.type === 'string');
    const put = (at: number, next: Item) => onChange(items.map((item, i) => (i === at ? next : item)));
    return (
        <div class="k-set-list">
            {items.length === 0 && <p class="k-small">{tr.ui.itemsNone}</p>}
            {items.map((item, at) => {
                const before = was.find((old) => item.id != null && old.id === item.id);
                return (
                    <div class="k-set-item" key={String(item.id ?? `new-${at}`)}>
                        <div class="k-set-item-head">
                            <span class="k-row-t">{(named && String(item[named.key] ?? '').trim()) || tr.ui.itemNumber(at + 1)}</span>
                            <Button kind="ghost" size="sm" disabled={busy} onClick={() => onChange(items.filter((_, i) => i !== at))}>
                                {tr.ui.itemRemove}
                            </Button>
                        </div>
                        <SettingsFields
                            fields={fields.map((sub) => ({ ...sub, value: before?.[sub.key] }))}
                            values={item}
                            busy={busy}
                            onChange={(next) => put(at, next)}
                            onPrivate={onPrivate}
                        />
                    </div>
                );
            })}
            <div>
                <Button kind="outline" size="sm" disabled={busy} onClick={() => onChange([...items, {}])}>
                    {tr.ui.itemAdd}
                </Button>
            </div>
        </div>
    );
}

export const isSecret = (field: SettingFieldSpec): boolean =>
    field.type !== 'list' && (field.type === 'secret' || field.secret === true || field.value === SECRET_MASK);

/** Поле одной настройки. `onPrivate(true)` — поле личного открыто, `false` — закрыто. `id` — для подписи над полем. */
export function SettingInput({
    field,
    value,
    busy,
    onChange,
    onPrivate,
    id,
}: {
    field: SettingFieldSpec;
    value: unknown;
    busy?: boolean;
    onChange: (value: unknown) => void;
    onPrivate?: (open: boolean) => void;
    id?: string;
}) {
    if (field.type === 'boolean') return <Switch on={value === true} label={field.title} disabled={busy} onChange={(on) => onChange(on)} />;
    if (field.type === 'list') return <ListInput field={field} value={value} busy={busy} onChange={onChange} onPrivate={onPrivate} />;
    if (isSecret(field))
        return (
            // Заданный секрет не показывается: поле пустое, и пустым оно уходит маской — шлюз оставит прежнее.
            <Input
                id={id}
                type="password"
                autocomplete="off"
                spellcheck={false}
                value={value === SECRET_MASK ? '' : String(value ?? '')}
                placeholder={field.value === SECRET_MASK ? tr.ui.secretSetReplace : tr.ui.pasteHere}
                disabled={busy}
                onFocus={() => onPrivate?.(true)}
                onBlur={() => onPrivate?.(false)}
                onInput={(e) => {
                    const text = (e.target as HTMLInputElement).value;
                    onChange(text === '' && field.value === SECRET_MASK ? SECRET_MASK : text);
                }}
            />
        );
    if (field.options)
        return (
            <Select id={id} value={String(value ?? '')} disabled={busy} onChange={(e) => onChange((e.target as HTMLSelectElement).value)}>
                {field.options.map((option) => (
                    <option key={option} value={option}>
                        {option}
                    </option>
                ))}
            </Select>
        );
    return (
        <Input
            id={id}
            type={field.type === 'number' ? 'number' : 'text'}
            value={value == null ? '' : String(value)}
            disabled={busy}
            onInput={(e) => {
                const text = (e.target as HTMLInputElement).value;
                onChange(field.type === 'number' ? (text === '' ? null : Number(text)) : text);
            }}
        />
    );
}

/** Название настройки и «можно не заполнять». */
function Caption({ field }: { field: SettingFieldSpec }) {
    return (
        <>
            {field.title}
            {field.optional && ` · ${tr.ui.optionalField}`}
        </>
    );
}

/** Под полем: описание, права ключа и где его взять. */
function Note({ field }: { field: SettingFieldSpec }) {
    const lines = [field.description, field.needs && tr.ui.keyNeeds(field.needs), field.where && tr.ui.keyWhere(field.where)].filter(Boolean);
    if (!lines.length) return null;
    return (
        <>
            {lines.map((line, i) => (
                <span key={i} style={{ display: 'block' }}>
                    {line}
                </span>
            ))}
        </>
    );
}

/** Сервис отказал ключу: когда и его слова. Уходит, когда вписан новый ключ или ключ снова сработал. */
const refusal = (field: SettingFieldSpec) =>
    field.refused ? tr.ui.keyRefused(new Date(field.refused.at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }), field.refused.text) : undefined;

/** Поля настроек подряд, с подписями: да/нет — строкой с переключателем справа, остальное — полем под подписью. */
export function SettingsFields({
    fields,
    values,
    busy,
    onChange,
    onPrivate,
}: {
    fields: SettingFieldSpec[];
    values: Record<string, unknown>;
    busy?: boolean;
    onChange: (values: Record<string, unknown>) => void;
    onPrivate?: (open: boolean) => void;
}) {
    const change = (field: SettingFieldSpec) => (value: unknown) => onChange({ ...values, [field.key]: value });
    return (
        <>
            {fields.map((field) =>
                field.type === 'boolean' ? (
                    <div key={field.key} class="k-win-x-switch-field">
                        <div class="k-row-main">
                            <span class="k-row-t">
                                <Caption field={field} />
                            </span>
                            {field.description && <span class="k-row-s">{field.description}</span>}
                        </div>
                        <SettingInput field={field} value={values[field.key]} busy={busy} onChange={change(field)} onPrivate={onPrivate} />
                    </div>
                ) : (
                    <Field key={field.key} label={<Caption field={field} />} note={<Note field={field} />} error={refusal(field)}>
                        {(id) => <SettingInput id={id} field={field} value={values[field.key]} busy={busy} onChange={change(field)} onPrivate={onPrivate} />}
                    </Field>
                ),
            )}
        </>
    );
}
