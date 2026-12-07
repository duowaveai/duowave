// Права черновика словами (docs/plans/voice-creation.md, «Что ему можно»): в мастерской — метками (новые янтарём,
// ненужные зачёркнуты), в «Примерке» — строками с точкой: что уходит из дома — янтарная (с тем, что туда уйдёт),
// остальное — своё. The kit's look (docs/plans/one-interface.md, stage 9): a section with a grey caption, chips, framed
// rows.

import type { DraftNeed, InstallPlan } from '../api';
import { useMcpTitles } from '../bus/mcp-titles';
import { rightTitle as permissionTitle, rightWords } from '../bus/rights';
import { Chip, Chips, RowGroup, StatusDot } from '../kit/parts';
import { tr } from '../i18n';
import '../kit/areas/windows.css';

/** Метки прав для мастерской: новые — янтарём, ненужные — зачёркнуты, прежние — строкой. */
export function RightsLines({ plan }: { plan: InstallPlan }) {
    useMcpTitles([...plan.added, ...plan.removed, ...plan.kept]);
    const rights = plan.kept.filter((name) => !name.startsWith('net:'));
    const hosts = plan.kept.filter((name) => name.startsWith('net:')).map((name) => name.slice(4));
    const nothing = !plan.added.length && !plan.removed.length && !plan.hostsAdded.length && !plan.hostsRemoved.length && !plan.kept.length;
    return (
        <section class="k-section">
            <div class="k-section-head">
                <h3 class="k-section-title">{tr.ui.rightsTitle}</h3>
            </div>
            {nothing && <p class="k-sub">{tr.ui.rightsNone}</p>}
            {(plan.added.length > 0 || plan.hostsAdded.length > 0) && (
                <Chips label={plan.first ? tr.ui.rightsAsks : tr.ui.rightsNew}>
                    <span class="k-sub">{plan.first ? tr.ui.rightsAsks : tr.ui.rightsNew}</span>
                    {plan.added.map((name) => (
                        <Chip key={name} tone="warn">
                            {permissionTitle(name)}
                        </Chip>
                    ))}
                    {plan.hostsAdded.map((host) => (
                        <Chip key={host} tone="warn">
                            {tr.ui.netHost(host)}
                        </Chip>
                    ))}
                </Chips>
            )}
            {(plan.removed.length > 0 || plan.hostsRemoved.length > 0) && (
                <Chips label={tr.ui.rightsNotNeeded}>
                    <span class="k-sub">{tr.ui.rightsNotNeeded}</span>
                    {plan.removed.map((name) => (
                        <Chip key={name}>
                            <span class="k-win-x-strike">{permissionTitle(name)}</span>
                        </Chip>
                    ))}
                    {plan.hostsRemoved.map((host) => (
                        <Chip key={host}>
                            <span class="k-win-x-strike">{tr.ui.netHost(host)}</span>
                        </Chip>
                    ))}
                </Chips>
            )}
            {(rights.length > 0 || hosts.length > 0) && (
                <p class="k-sub">{tr.ui.rightsUnchanged([...rights.map(permissionTitle), ...hosts.map((host) => tr.ui.netHost(host))].join(', '))}</p>
            )}
        </section>
    );
}

/** Что уйдёт на хост: ключи и то, что приложение покажет. */
function goesThere(needs: DraftNeed[]): string {
    const keys = needs.filter((need) => need.secret).map((need) => need.title.toLowerCase());
    return keys.length ? tr.ui.goesKeys(keys.join(', ')) : tr.ui.goesAsked;
}

/** Чем право обернётся для человека: «Умный дом — видеть и включать устройства». Связь спросит «да» при первом
 *  обращении, как в телефоне. */
function rightLine(name: string): { title: string; note: string } {
    const words = rightWords(name);
    return { title: words.title, note: [words.note, tr.ui.asksYesFirst].filter(Boolean).join(' · ') };
}

/** Строки прав для «Примерки»: хосты — с янтарной точкой (уходит из дома), остальное — с зелёной. Новые права одобряете вы. */
export function PermissionLines({ plan, needs }: { plan: InstallPlan; needs: DraftNeed[] }) {
    useMcpTitles([...plan.added, ...plan.removed, ...plan.kept]);
    const rights = [...plan.added, ...plan.kept].filter((name, index, all) => !name.startsWith('net:') && all.indexOf(name) === index);
    const hosts = [...plan.hostsAdded, ...plan.kept.filter((name) => name.startsWith('net:')).map((name) => name.slice(4))];
    if (!rights.length && !hosts.length) return <p class="k-sub">{tr.ui.rightsNoneHome}</p>;
    return (
        <>
            <RowGroup>
                {hosts.map((host) => (
                    <div key={host} class="k-row is-compact">
                        <StatusDot tone="warn" />
                        <span class="k-row-main">
                            <span class="k-row-t">{tr.ui.goOnline}</span>
                            <span class="k-row-s">
                                <code class="k-mono">{host}</code>: {goesThere(needs)}
                            </span>
                        </span>
                    </div>
                ))}
                {rights.map((name) => {
                    const line = rightLine(name);
                    return (
                        <div key={name} class="k-row is-compact">
                            <StatusDot tone="ok" />
                            <span class="k-row-main">
                                <span class="k-row-t">{line.title}</span>
                                {line.note && <span class="k-row-s">{line.note}</span>}
                            </span>
                        </div>
                    );
                })}
            </RowGroup>
            {plan.removed.length + plan.hostsRemoved.length > 0 && (
                <p class="k-sub">{tr.ui.rightsNotNeededList([...plan.removed.map(permissionTitle), ...plan.hostsRemoved.map((host) => tr.ui.netHost(host))].join(', '))}</p>
            )}
        </>
    );
}
