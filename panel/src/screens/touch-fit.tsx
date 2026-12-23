// Whether this computer runs ScreenWave (docs/plans/touch-windows-linux.md, «What the others are told»): what it is, in a
// line; what it lacks, in words; «Включить всё равно» where it has only just enough; and what the model's download is
// named by. The page and the window of first steps say the same.

import type { TouchView } from '../api';
import { tr } from '../i18n';
import { formatNumber } from '../i18n/format';
import { Row, Toggle } from '../kit/parts';
import { sizeText } from '../ui/needs';

export const sizeOf = (bytes: number): string => sizeText(bytes / (1024 * 1024));

/** The model that finds the place a press goes to. */
export const modelOf = (view: TouchView): string => view.modelName ?? 'Dexter-1';

/** The button that brings the model: «Скачать» or «Обновить» with what is still to come; «Повторить» when all of it came
 * and only the card's answer is missing. */
export function bringLabel({ outdated, sizes }: TouchView): string {
    const t = tr.touch;
    if (sizes.toCome === 0) return t.retry;
    return (outdated ? t.update : t.download)(sizeOf(sizes.toCome));
}

/** What that button brings, said before it; null when nothing is left to come. */
export function bringNote(view: TouchView): string | null {
    const t = tr.touch;
    const size = sizeOf(view.sizes.toCome);
    if (view.sizes.toCome === 0) return null;
    if (view.outdated) return t.updateNote(size);
    return (view.machine.card ? t.downloadCardNote : t.downloadNote)(modelOf(view), size);
}

/** A card that answers too slowly for the model; null for any other. */
export function slowLine({ trial }: TouchView): string | null {
    return trial?.slow ? tr.touch.slowCard(formatNumber(trial.ms / 1000, { maximumFractionDigits: 1 })) : null;
}

/** Whether the model may come down and run here: the computer fits, or has only just enough and the person said «всё
 * равно». */
export function touchFits({ machine, settings }: TouchView): boolean {
    return machine.fit === 'fits' || (machine.fit === 'tight' && settings.tightOk);
}

/** The computer in a line: «Apple M4 Max, 36 ГБ ОЗУ», «NVIDIA GeForce RTX 3060, 12 ГБ видеопамяти, 32 ГБ ОЗУ». */
export function machineLine({ machine, os }: TouchView): string {
    const t = tr.touch;
    const memory = machine.memoryGb ?? 0;
    if (os === 'mac') return t.machine(machine.chip ?? t.machineChip, memory);
    if (machine.card) return t.machineCard(machine.card.name, machine.card.memoryGb ?? 0, memory);
    // A card is there, but no driver of NVIDIA's names it.
    if (machine.lack === 'driver') return t.machine(machine.chip ?? t.machineOther, memory);
    return t.machineNoCard(machine.chip ?? t.machineOther, memory);
}

/** Why the model does not run on this computer; null where it does. */
export function lackLine(view: TouchView): string | null {
    if (view.machine.fit !== 'no') return null;
    const line = tr.touch.lack[view.machine.lack ?? 'card'];
    return typeof line === 'function' ? line(modelOf(view)) : line;
}

/** «Включить всё равно»: a computer with only just enough memory waits for the person's word. */
export function TightRow({ view, busy, onChange }: { view: TouchView; busy: boolean; onChange: (tightOk: boolean) => void }) {
    const t = tr.touch;
    const { machine, settings } = view;
    const card = machine.lack === 'cardMemory';
    return (
        <Row
            title={t.tightOn}
            sub={card ? t.tightCardText(machine.card?.memoryGb ?? 0) : t.tightText(machine.memoryGb ?? 0)}
            end={<Toggle checked={settings.tightOk} label={t.tightOn} busy={busy} onChange={onChange} />}
        />
    );
}
