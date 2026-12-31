// Где работают слух, мышление и голос (docs/plans/onboarding-computer.md, часть F): быстрый выбор варианта — «Как
// советуем», «На этом компьютере», «Через интернет», «Свой», — строка о том, что уходит с компьютера, три строки частей
// с их состоянием и кнопкой, которая чинит сломанное, и в «Своём» — чем слушать, кто думает и каким голосом отвечать.
// Тот же выбор — на шаге «Первая фраза» (onb/first.tsx) и в «Настройках» → «Голос» компьютера без колонки.

import { useState } from 'preact/hooks';

import { api, problemOf, type PartNow, type VariantChange, type VariantChipView, type VariantId, type VariantsView } from '../api';
import { tr } from '../i18n';
import { usePoll } from '../poll';
import { usePanel } from '../shell/context';
import { CloudSpeechCard } from './cloud-speech';
import '../ui/variants.css';

/** Пока что-то готовится — чаще: проценты скачивания видны сразу. */
const FAST_MS = 2_000;
const SLOW_MS = 15_000;

const PARTS = ['hearing', 'thinking', 'voice'] as const;
type PartKey = (typeof PARTS)[number];

/** Варианты: читаются сразу, чаще, пока что-то готовится, и по переменам пульта. 404 (шлюз постарше) — null. */
export function useVariants(on = true): { view: VariantsView | null; set: (view: VariantsView) => void; reread: () => void; missing: boolean } {
    const panel = usePanel();
    const [view, setView] = useState<VariantsView | null>(null);
    const [missing, setMissing] = useState(false);
    const busy = !!view && (PARTS.some((part) => view[part].state === 'preparing') || view.bridge.possible);
    const reread = usePoll({
        on,
        every: busy ? FAST_MS : SLOW_MS,
        version: panel.version,
        settle: 1000,
        read: (signal) =>
            api
                .variants(signal)
                .then((next) => {
                    if (signal.aborted) return;
                    setView(next);
                    setMissing(false);
                })
                .catch(() => {
                    if (!signal.aborted) setMissing(true);
                }),
    });
    return { view, set: setView, reread, missing };
}

/** Метка справа: на компьютере или через интернет. */
function SideChip({ side }: { side: PartNow['side'] }) {
    const t = tr.variants;
    return <span class={`vr-side vr-side-${side}`}>{t.side[side]}</span>;
}

/** How far a part on its way is, in percent. The full share is its installation's: its server still starts after it, and nobody knows for how long. */
export const shareOf = ({ state, progress }: PartNow): number | undefined => (state === 'preparing' && progress != null && progress < 100 ? progress : undefined);

/** Состояние части словами: работает (ничего), готовится с процентами, не работает. */
export function stateWords(part: PartNow): string | null {
    const t = tr.variants;
    const share = shareOf(part);
    if (part.state === 'preparing') return share === undefined ? t.preparing : t.preparingPercent(share);
    if (part.state === 'failed') return t.failed;
    return null;
}

/** Что чинит часть: свои кнопки — здесь, остальное говорит хозяину (`onFix`). */
export type FixHandler = (fix: NonNullable<PartNow['fix']>, part: PartKey) => void;

/** Строка части: название, что работает, где, состояние и кнопка, которая чинит. */
function PartRow({ name, part, onFix }: { name: PartKey; part: PartNow; onFix: FixHandler }) {
    const t = tr.variants;
    const words = stateWords(part);
    const share = shareOf(part);
    const dot = part.state === 'ready' ? 'dot-ok' : part.state === 'preparing' ? 'dot-busy' : 'dot-warn';
    return (
        <li class="vr-part">
            <span class={`dot ${dot}`} aria-hidden="true" />
            <span class="vr-part-body">
                <span class="vr-part-head">
                    <b>{t.parts[name]}</b>
                    <span class="vr-part-title">{part.title}</span>
                    {words && <span class="small vr-part-state">{words}</span>}
                </span>
                {part.problem && <span class="small vr-part-problem">{part.problem}</span>}
                {share !== undefined && (
                    <span class="bar" role="progressbar" aria-label={t.parts[name]} aria-valuemin={0} aria-valuemax={100} aria-valuenow={share}>
                        <i style={{ width: `${share}%` }} />
                    </span>
                )}
            </span>
            <span class="vr-part-end">
                <SideChip side={part.side} />
                {part.fix && part.fix !== 'language' && (
                    <button type="button" class="dw-btn dw-btn-sm dw-btn-light" onClick={() => onFix(part.fix!, name)}>
                        {t.fix[part.fix]}
                    </button>
                )}
            </span>
        </li>
    );
}

/** Голоса языка: одно нажатие ставит голос (со скачиванием) и включает; `onPicked` — повторить ответ им. */
export function VoiceChips({ view, onPicked, onChanged }: { view: VariantsView; onPicked?: (chip: VariantChipView) => void; onChanged: () => void }) {
    const t = tr.variants;
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    if (view.voices.length === 0) return null;
    const pick = async (chip: VariantChipView) => {
        setBusy(chip.voiceId);
        setProblem(null);
        try {
            // Голос этого компьютера: голос из интернета уступает выбранному здесь.
            if (view.voice.side === 'cloud') await api.setVariant({ voice: 'here' });
            await api.activateTts(chip.modelId, chip.voiceId, false, true);
            onChanged();
            onPicked?.(chip);
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(null);
        }
    };
    return (
        <div class="vr-voices">
            <span class="small vr-voices-title">{t.voiceChips}</span>
            <div class="vr-chips" role="group" aria-label={t.voiceChips}>
                {view.voices.map((chip) => (
                    <button
                        key={chip.voiceId}
                        type="button"
                        class={`vr-chip${chip.active && view.voice.side === 'here' ? ' on' : ''}`}
                        aria-pressed={chip.active && view.voice.side === 'here' ? 'true' : 'false'}
                        aria-busy={busy === chip.voiceId || undefined}
                        title={chip.license}
                        disabled={!!busy}
                        onClick={() => void pick(chip)}
                    >
                        {busy === chip.voiceId && <span class="mark mark-busy" aria-hidden="true" />}
                        {chip.title}
                    </button>
                ))}
            </div>
            {problem && (
                <p class="small vr-problem" role="alert">
                    {problem}
                </p>
            )}
        </div>
    );
}

/** «Свой»: чем слушать (модели с размером и скачиванием, сервис в интернете), кто думает, каким голосом отвечать. */
function CustomRows({ view, onChange, onChanged, onThinking }: { view: VariantsView; onChange: (change: VariantChange) => Promise<void>; onChanged: () => void; onThinking: () => void }) {
    const t = tr.variants;
    const [busy, setBusy] = useState<string | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [key, setKey] = useState<'hearing' | 'voice' | null>(null);
    const hearingHere = view.hearing.side !== 'cloud' || view.bridge.on;
    const activate = async (id: string) => {
        setBusy(id);
        setProblem(null);
        try {
            if (!hearingHere) await onChange({ hearing: 'here' });
            await api.activateAsr(id);
            onChanged();
        } catch (error) {
            setProblem(problemOf(error));
        } finally {
            setBusy(null);
        }
    };
    const cloudHearing = async () => {
        setProblem(null);
        try {
            await onChange({ hearing: 'cloud' });
        } catch {
            // Ключа нет: его поле — здесь же.
            setKey('hearing');
        }
    };
    const cloudVoice = async () => {
        setProblem(null);
        try {
            await onChange({ voice: 'cloud' });
        } catch {
            setKey('voice');
        }
    };
    return (
        <div class="vr-custom">
            <p class="small vr-lead">{t.ownLead}</p>
            <section class="vr-custom-part">
                <h3 class="vr-custom-head">
                    {t.parts.hearing} <span class="small">· {t.hearingTitle}</span>
                </h3>
                <ul class="vr-rows">
                    {view.hearings.map((row) => {
                        const chosen = row.serving && hearingHere;
                        const note = row.serving ? t.serving : row.better ? t.better : t.first;
                        return (
                            <li key={row.id} class={`vr-row${chosen ? ' on' : ''}`}>
                                <span class="vr-row-body">
                                    <b>{row.title}</b> <span class="small">· {note}</span>
                                    <span class="small vr-row-sub">{row.installed ? t.downloaded(row.sizeMb) : t.toDownload(row.sizeMb)}</span>
                                </span>
                                <span class="vr-row-end">
                                    {chosen ? (
                                        <SideChip side="here" />
                                    ) : (
                                        <button type="button" class="dw-btn dw-btn-sm dw-btn-light" disabled={!!busy} aria-busy={busy === row.id || undefined} onClick={() => void activate(row.id)}>
                                            {row.installed ? t.choose : t.download}
                                        </button>
                                    )}
                                </span>
                            </li>
                        );
                    })}
                    <li class={`vr-row${view.hearing.side === 'cloud' && !view.bridge.on ? ' on' : ''}`}>
                        <span class="vr-row-body">
                            <b>{t.cloudHearing}</b>
                            <span class="small vr-row-sub">{t.cloudHearingSub}</span>
                        </span>
                        <span class="vr-row-end">
                            {view.hearing.side === 'cloud' && !view.bridge.on ? (
                                <SideChip side="cloud" />
                            ) : (
                                <button type="button" class="dw-btn dw-btn-sm dw-btn-light" onClick={() => void cloudHearing()}>
                                    {t.choose}
                                </button>
                            )}
                        </span>
                    </li>
                </ul>
                {key === 'hearing' && <CloudSpeechCard part="hearing" onChanged={onChanged} />}
                <p class="small vr-note">{t.firstNote}</p>
            </section>
            <section class="vr-custom-part">
                <h3 class="vr-custom-head">{t.parts.thinking}</h3>
                <div class="vr-row on">
                    <span class="vr-row-body">
                        <b>{view.thinking.title}</b>
                    </span>
                    <span class="vr-row-end">
                        <SideChip side={view.thinking.side} />
                        <button type="button" class="dw-btn dw-btn-sm dw-btn-light" onClick={onThinking}>
                            {t.thinkingChange}
                        </button>
                    </span>
                </div>
            </section>
            <section class="vr-custom-part">
                <h3 class="vr-custom-head">{t.parts.voice}</h3>
                <ul class="vr-rows">
                    <li class={`vr-row${view.voice.side !== 'cloud' ? ' on' : ''}`}>
                        <span class="vr-row-body">
                            <b>{t.hereVoice}</b>
                            {view.voice.side !== 'cloud' && <span class="small vr-row-sub">{view.voice.title}</span>}
                        </span>
                        <span class="vr-row-end">
                            {view.voice.side !== 'cloud' ? (
                                <SideChip side="here" />
                            ) : (
                                <button type="button" class="dw-btn dw-btn-sm dw-btn-light" onClick={() => void onChange({ voice: 'here' })}>
                                    {t.choose}
                                </button>
                            )}
                        </span>
                    </li>
                    <li class={`vr-row${view.voice.side === 'cloud' ? ' on' : ''}`}>
                        <span class="vr-row-body">
                            <b>{t.cloudVoice}</b>
                            <span class="small vr-row-sub">{t.cloudVoiceSub}</span>
                        </span>
                        <span class="vr-row-end">
                            {view.voice.side === 'cloud' ? (
                                <SideChip side="cloud" />
                            ) : (
                                <button type="button" class="dw-btn dw-btn-sm dw-btn-light" onClick={() => void cloudVoice()}>
                                    {t.choose}
                                </button>
                            )}
                        </span>
                    </li>
                </ul>
                {key === 'voice' && <CloudSpeechCard part="voice" onChanged={onChanged} />}
                <p class="small vr-note">{t.keyNote}</p>
            </section>
            {problem && (
                <p class="small vr-problem" role="alert">
                    {problem}
                </p>
            )}
        </div>
    );
}

/**
 * Быстрый выбор и три строки. `onThinking` — «Сменить» у мышления и «Выбрать ИИ» (шаг «Ваш ИИ» или «Мышление»);
 * `onFix` — остальные кнопки, которые знает только хозяин (выбрать голос — прокрутить к голосам и т. п.).
 */
export function VariantChoice({
    view,
    onView,
    reread,
    onThinking,
    onFix,
}: {
    view: VariantsView;
    onView: (view: VariantsView) => void;
    reread: () => void;
    onThinking: () => void;
    onFix?: FixHandler;
}) {
    const t = tr.variants;
    const [busy, setBusy] = useState<VariantId | null>(null);
    const [problem, setProblem] = useState<string | null>(null);
    const [own, setOwn] = useState(view.variant === 'own');
    const showOwn = own || view.variant === 'own';
    const change = async (next: VariantChange) => {
        setProblem(null);
        try {
            onView(await api.setVariant(next));
        } catch (error) {
            setProblem(problemOf(error));
            throw error;
        }
    };
    const choose = async (id: VariantId) => {
        if (id === 'own') {
            setOwn(true);
            return;
        }
        setOwn(false);
        setBusy(id);
        try {
            await change({ variant: id });
        } catch {
            // Строка над вариантами уже говорит, чего не хватает.
        } finally {
            setBusy(null);
        }
    };
    const fix: FixHandler = (what, part) => {
        if (what === 'brain') return onThinking();
        if (what === 'key' || what === 'service') return setOwn(true);
        if (what === 'windows') return void api.openWindowsSecurity().catch(() => undefined);
        if (what === 'cloud') return void change({ voice: 'cloud' }).catch(() => setOwn(true));
        if (what === 'retry') {
            void api
                .restartServer(part === 'hearing' ? 'asr' : 'tts')
                .then(reread)
                .catch((error) => setProblem(problemOf(error)));
            return;
        }
        onFix?.(what, part);
    };
    return (
        <section class="vr" aria-labelledby="vr-title">
            <h2 class="vr-title small" id="vr-title">
                {t.title}
            </h2>
            <div class="vr-variants" role="radiogroup" aria-labelledby="vr-title">
                {view.variants.map((variant) => {
                    const on = variant.id === 'own' ? showOwn : !showOwn && view.variant === variant.id;
                    return (
                        <button
                            key={variant.id}
                            type="button"
                            role="radio"
                            aria-checked={on ? 'true' : 'false'}
                            class={`vr-variant${on ? ' on' : ''}${variant.available ? '' : ' off'}`}
                            disabled={!!busy || (!variant.available && variant.id !== 'own')}
                            aria-busy={busy === variant.id || undefined}
                            title={variant.available ? undefined : variant.lacks.join(' ')}
                            onClick={() => void choose(variant.id)}
                        >
                            <span class="vr-variant-title">{t.variant[variant.id]}</span>
                            <span class="small vr-variant-sub">{variant.available ? t.variantSub[variant.id] : `${t.cannotYet} ${variant.lacks.join(' ')}`}</span>
                        </button>
                    );
                })}
            </div>
            <p class="small vr-privacy" role="status">
                {view.privacy}
            </p>
            {problem && (
                <p class="small vr-problem" role="alert">
                    {problem}
                </p>
            )}
            <ul class="vr-parts">
                {PARTS.map((name) => (
                    <PartRow key={name} name={name} part={view[name]} onFix={fix} />
                ))}
            </ul>
            {(view.bridge.possible || view.bridge.on) && (
                <div class="vr-bridge">
                    {view.bridge.on ? (
                        <>
                            <span class="small">{t.bridgeOn}</span>
                            <button type="button" class="dw-btn dw-btn-sm dw-btn-light" onClick={() => void change({ bridge: false }).catch(() => undefined)}>
                                {t.bridgeOff}
                            </button>
                        </>
                    ) : (
                        <button type="button" class="dw-btn dw-btn-sm dw-btn-dark" onClick={() => void change({ bridge: true }).catch(() => undefined)}>
                            {t.bridge}
                        </button>
                    )}
                </div>
            )}
            {showOwn && (
                <CustomRows
                    view={view}
                    onChange={async (next) => {
                        await change(next);
                    }}
                    onChanged={reread}
                    onThinking={onThinking}
                />
            )}
        </section>
    );
}
