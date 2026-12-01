// RAM and space of the apps (docs/plans/plugins.md, «Память и место на колонке»): «Ресурсы колонки» on the speaker's
// page (named so on 12.11, so that «память» in the panel means only the characters' memory, screens/recall.tsx). Shown
// only when the gateway runs on the speaker: little RAM there and no swap. The bar shows the system with Alice, the
// gateway itself, the apps and the free part; under it, how much is taken now and how much more can load, and the
// pressure. Only loaded apps take the budget; an app turned on and not loaded takes nothing. An app in the list shows
// its share (`pluginMemoryLine`). Laid out with the kit (docs/plans/one-interface.md, stage 6).

import { useEffect, useState } from 'preact/hooks';

import { PackageView, PackagesResources, PluginFilesSummary, api, can, problemOf, sessionStore } from '../api';
import { formatNumber, tr } from '../i18n';
import { Section, State, type Tone } from '../kit/parts';
import { usePanel } from '../shell/context';
import { HistoryRoomLine } from './history';
import '../kit/areas/set-char.css';

/** The apps' history and its space are the administrator's (its API is theirs). */
const isAdminHere = (): boolean => can('plugins.manage') && sessionStore.get()?.role === 'admin';

/** RAM and space of the apps; read again when the gateway says something changed (plugins.resources, packages.changed). */
export function useResources(): { resources: PackagesResources | null; error: string | null } {
    const panel = usePanel();
    const [resources, setResources] = useState<PackagesResources | null>(null);
    const [error, setError] = useState<string | null>(null);
    useEffect(() => {
        if (!can('connectors.view')) return;
        let alive = true;
        api.packagesResources()
            .then((answer) => {
                if (!alive) return;
                setResources(answer);
                setError(null);
            })
            .catch((e) => alive && setError(problemOf(e)));
        return () => {
            alive = false;
        };
    }, [panel.version]);
    return { resources, error };
}

const pressureOf = (): Record<PackagesResources['pressure'], { text: string; tone: Tone }> => ({
    normal: { text: tr.memory.pressureNormal, tone: 'ok' },
    warn: { text: tr.memory.pressureWarn, tone: 'warn' },
    critical: { text: tr.memory.pressureCritical, tone: 'danger' },
});

/** The parts of the bar: the system with Alice, the gateway, the apps, free, in megabytes. */
export function memorySegments(r: PackagesResources): Array<{ id: string; label: string; mb: number }> {
    const gateway = Math.max(0, (r.gatewayMb ?? 0) - r.pluginsMb);
    const system = Math.max(0, r.totalMb - r.availableMb - gateway - r.pluginsMb);
    return [
        { id: 'system', label: tr.memory.segSystem, mb: system },
        { id: 'gateway', label: tr.memory.segGateway, mb: gateway },
        { id: 'plugins', label: tr.memory.segPlugins, mb: r.pluginsMb },
        { id: 'free', label: tr.memory.segFree, mb: r.availableMb },
    ];
}

/** «Ресурсы колонки» on the speaker's page. On a computer it is not shown: there is RAM enough. */
export function StationMemoryCard() {
    const { resources, error } = useResources();
    if (error && !resources) return null;
    if (!resources || !resources.enforced) return null;
    const total = Math.max(1, resources.totalMb);
    const segments = memorySegments(resources);
    const pressure = pressureOf()[resources.pressure];
    return (
        <Section title={tr.memory.title} aside={resources.measured ? <State tone={pressure.tone}>{pressure.text}</State> : undefined}>
            {resources.measured ? (
                <div class="k-set-char-res">
                    <div class="k-set-char-bar" role="img" aria-label={segments.map((s) => tr.memory.segLine(s.label, s.mb)).join(', ')}>
                        {segments
                            .filter((segment) => segment.mb > 0)
                            .map((segment) => (
                                <span key={segment.id} class={`is-${segment.id}`} style={{ width: `${(segment.mb / total) * 100}%` }} />
                            ))}
                    </div>
                    <ul class="k-set-char-legend">
                        {segments.map((segment) => (
                            <li key={segment.id}>
                                <span class={`is-${segment.id}`} aria-hidden="true" />
                                {tr.memory.segLine(segment.label, segment.mb)}
                            </li>
                        ))}
                    </ul>
                    {/* The gateway says it itself: «Загружено приложений: 2, под них занято 8 МБ. Можно загрузить ещё 70 МБ.» */}
                    <p class="k-text">{resources.note}</p>
                    <p class="k-small">
                        {tr.memory.budget(resources.budgetMb, resources.reserveMb)}
                        {resources.action === 'warn' ? tr.memory.actionWarn : tr.memory.actionOff}
                    </p>
                    {resources.disk.freeMb != null && (
                        <p class="k-small">{tr.memory.disk(resources.disk.freeMb, resources.disk.packagesMb, resources.disk.reserveMb)}</p>
                    )}
                    <PicturesLine />
                    {isAdminHere() && <HistoryRoomLine />}
                </div>
            ) : (
                <p class="k-small">{resources.note}</p>
            )}
        </Section>
    );
}

/** The apps' pictures on the speaker (stage 10): how much they take together and of how much. No pictures, no line. */
function PicturesLine() {
    const panel = usePanel();
    const [summary, setSummary] = useState<PluginFilesSummary | null>(null);
    useEffect(() => {
        api.pluginFilesSummary()
            .then(setSummary)
            .catch(() => setSummary(null));
    }, [panel.version]);
    if (!summary || summary.bytes === 0) return null;
    const mb = (bytes: number) => formatNumber(bytes / (1024 * 1024), { minimumFractionDigits: 1, maximumFractionDigits: 1 });
    return <p class="k-small">{tr.memory.pictures(mb(summary.bytes), summary.limitBytes ? mb(summary.limitBytes) : null)}</p>;
}

/** An app's share in one line: «ОЗУ 0,4 из 4 МБ · вызовов 12». */
export function pluginMemoryLine(entry: PackageView): string | null {
    const kind = entry.kind ?? 'plugin';
    if ((kind !== 'plugin' && kind !== 'app') || !entry.budget) return null;
    const used = entry.memory
        ? formatNumber(entry.memory.allocated / 1_048_576, { minimumFractionDigits: 1, maximumFractionDigits: 1 })
        : null;
    const parts = [used ? tr.memory.lineMemory(used, entry.budget.memoryMb) : tr.memory.lineBudget(entry.budget.memoryMb)];
    if (entry.calls > 0) parts.push(tr.memory.lineCalls(entry.calls));
    if (entry.errors > 0) parts.push(tr.memory.lineErrors(entry.errors));
    return parts.join(' · ');
}
