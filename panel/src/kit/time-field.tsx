/**
 * Время дня своим полем (docs/plans/improvements.md, «Тихие часы», вариант 1 владельца 05.12): часы и минуты из списка,
 * 24 часа или 12 с «AM/PM» по языку пульта, а не по настройкам системы. Системное `<input type="time">` на Маке
 * показывало «11:00 PM» и в русском пульте.
 */

import { Select } from './parts';
import { locale } from '../i18n/format';
import { tr } from '../i18n';

/** Минуты в списке: через пять, и та, что стоит сейчас, если её там нет. */
const MINUTE_STEP = 5;

const two = (n: number) => String(n).padStart(2, '0');

/** Часы языка пульта: двенадцать с половиной дня или двадцать четыре. */
function twelveHours(): boolean {
    const cycle = new Intl.DateTimeFormat(locale(), { hour: 'numeric' }).resolvedOptions().hourCycle;
    return cycle === 'h11' || cycle === 'h12';
}

/** Слова «AM» и «PM» на языке пульта. */
function periods(): [string, string] {
    const of = (hour: number) =>
        new Intl.DateTimeFormat(locale(), { hour: 'numeric', hour12: true })
            .formatToParts(new Date(2000, 0, 1, hour))
            .find((part) => part.type === 'dayPeriod')?.value ?? (hour < 12 ? 'AM' : 'PM');
    return [of(9), of(21)];
}

/** Минуты от полуночи из «ЧЧ:ММ»; null, если не читается. */
function minutesOf(value: string): number | null {
    const [hours, minutes] = value.split(':').map(Number);
    if (!Number.isInteger(hours) || !Number.isInteger(minutes) || hours < 0 || hours > 23 || minutes < 0 || minutes > 59) return null;
    return hours * 60 + minutes;
}

/** «ЧЧ:ММ» из минут от полуночи. */
function clockOf(minutes: number): string {
    return `${two(Math.floor(minutes / 60))}:${two(minutes % 60)}`;
}

/** Время дня: значение и ответ в виде «ЧЧ:ММ», как у системного поля. */
export function TimeField({
    value,
    label,
    disabled,
    onChange,
}: {
    value: string;
    label: string;
    disabled?: boolean;
    onChange: (value: string) => void;
}) {
    const now = minutesOf(value) ?? 0;
    const hour = Math.floor(now / 60);
    const minute = now % 60;
    const twelve = twelveHours();
    const set = (hours: number, minutes: number) => {
        const next = clockOf(hours * 60 + minutes);
        if (next !== value) onChange(next);
    };
    const minutes = Array.from({ length: 60 / MINUTE_STEP }, (_, index) => index * MINUTE_STEP);
    if (!minutes.includes(minute)) minutes.push(minute), minutes.sort((a, b) => a - b);
    const hours = twelve ? [12, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11] : Array.from({ length: 24 }, (_, index) => index);
    const pm = hour >= 12;
    const [am, pmWord] = periods();
    return (
        <span class="k-time-field">
            <Select
                class="k-time-part"
                aria-label={tr.ui.timeHours(label)}
                value={String(twelve ? hour % 12 || 12 : hour)}
                disabled={disabled}
                onChange={(event) => {
                    const picked = Number((event.currentTarget as HTMLSelectElement).value);
                    set(twelve ? (picked % 12) + (pm ? 12 : 0) : picked, minute);
                }}
            >
                {hours.map((shown) => (
                    <option key={shown} value={String(shown)}>
                        {twelve ? String(shown) : two(shown)}
                    </option>
                ))}
            </Select>
            <span class="k-time-colon" aria-hidden="true">
                :
            </span>
            <Select
                class="k-time-part"
                aria-label={tr.ui.timeMinutes(label)}
                value={String(minute)}
                disabled={disabled}
                onChange={(event) => set(hour, Number((event.currentTarget as HTMLSelectElement).value))}
            >
                {minutes.map((shown) => (
                    <option key={shown} value={String(shown)}>
                        {two(shown)}
                    </option>
                ))}
            </Select>
            {twelve && (
                <Select
                    class="k-time-part"
                    aria-label={tr.ui.timePeriod(label)}
                    value={pm ? 'pm' : 'am'}
                    disabled={disabled}
                    onChange={(event) => set((hour % 12) + ((event.currentTarget as HTMLSelectElement).value === 'pm' ? 12 : 0), minute)}
                >
                    <option value="am">{am}</option>
                    <option value="pm">{pmWord}</option>
                </Select>
            )}
        </span>
    );
}
