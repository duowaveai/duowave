// «Кто может разрешать» (docs/plans/dangerous-yes.md): which places besides the window at home may allow a dangerous
// step. A block of «Люди» under «Просьбы голосом». The hub keeps the rule (`core::danger::counts`): this page only
// changes its rows, and only at home, in the window, by an admin (`change`).

import { useEffect, useState } from 'preact/hooks';

import { api, problemOf, type YesAllows, type YesFrom } from '../api';
import { tr } from '../i18n';
import { Note, Section, Select, SkeletonRows, Toggle } from '../kit/parts';
import { usePanel } from '../shell/context';

type Place = 'phone' | 'computer_voice' | 'speaker' | 'outside';

export function YesFromSection() {
    const t = tr.settings.yesFrom;
    const panel = usePanel();
    const [rows, setRows] = useState<YesFrom | null>(null);
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);
    useEffect(() => {
        api.yesFrom()
            .then(setRows)
            .catch((e) => setError(problemOf(e)));
    }, []);
    const change = (what: Partial<Omit<YesFrom, 'change'>>) => {
        setBusy(true);
        setError(null);
        api.setYesFrom(what)
            .then(setRows)
            .catch((e) => setError(problemOf(e)))
            .finally(() => setBusy(false));
    };
    // As the brain's page knows it (screens/brain.tsx): a home with no speaker does not see its row.
    const hasSpeaker = panel.stations === null || panel.stations.some((entry) => entry.status !== 'blocked');
    const places: Array<{ id: Place; title: string; about: string }> = [
        { id: 'phone', title: t.phone, about: t.phoneAbout },
        { id: 'computer_voice', title: t.computerVoice, about: t.computerVoiceAbout },
        ...(hasSpeaker ? [{ id: 'speaker' as const, title: t.speaker, about: t.speakerAbout }] : []),
        { id: 'outside', title: t.outside, about: t.outsideAbout },
    ];
    const all: Record<YesAllows, string> = { none: t.none, but_most: t.butMost, all: t.all };
    return (
        <Section title={t.title}>
            <p class="k-sub">{t.about}</p>
            {error && <Note tone="danger">{error}</Note>}
            {!rows ? (
                !error && <SkeletonRows rows={3} label={tr.ui.loading} />
            ) : (
                <>
                    <div class="k-group">
                        {places.map((place) => (
                            <div key={place.id} class="k-row k-set-home-wrap">
                                <span class="k-row-main">
                                    <span class="k-row-t">{place.title}</span>
                                    <span class="k-row-s">{place.about}</span>
                                </span>
                                <div class="k-set-home-control">
                                    <Select
                                        aria-label={place.title}
                                        value={rows[place.id]}
                                        disabled={busy || !rows.change}
                                        onChange={(event) => change({ [place.id]: (event.currentTarget as HTMLSelectElement).value as YesAllows })}
                                    >
                                        {(['none', 'but_most', 'all'] as const).map((allows) => (
                                            <option key={allows} value={allows}>
                                                {/* A payment is never allowed at a speaker (core/danger.rs): its last choice says so. */}
                                                {place.id === 'speaker' && allows === 'all' ? t.allButPaying : all[allows]}
                                            </option>
                                        ))}
                                    </Select>
                                </div>
                            </div>
                        ))}
                        <div class="k-row k-set-home-wrap">
                            <span class="k-row-main">
                                <span class="k-row-t">{t.desk}</span>
                                <span class="k-row-s">{t.deskAbout}</span>
                            </span>
                            <div class="k-set-home-control">
                                <Toggle label={t.desk} checked={rows.desk_by_voice} disabled={busy || !rows.change} onChange={(on) => change({ desk_by_voice: on })} />
                            </div>
                        </div>
                    </div>
                    <p class="k-small k-sub">{t.most}</p>
                    {!rows.change && <p class="k-small k-sub">{t.onlyHome}</p>}
                </>
            )}
        </Section>
    );
}
