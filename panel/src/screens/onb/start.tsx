// Первый экран первых шагов (docs/plans/onboarding-computer.md, часть A): что делает DuoWave, «Начать» — компьютер без
// колонки — и вторая дверь «У меня есть колонка или дом DuoWave» — сегодняшние шаги колонки. С русским языком пульта
// двери — две равные карточки (решение 9), с другими — одна кнопка и тихая ссылка.

import { tr, useLanguage } from '../../i18n';
import '../../ui/onboarding-canvas.css';
import '../../ui/onb-computer.css';

export function StartScreen({ onStart, onSpeaker, busy = false }: { onStart: () => void; onSpeaker: () => void; busy?: boolean }) {
    const t = tr.onbComputer.start;
    const language = useLanguage();
    const cards = language === 'ru';
    return (
        <div class="oc-start">
            <section class="oc-start-col">
                <h1 class="h1 oc-start-title">
                    {t.title1}
                    <br />
                    {t.title2}
                </h1>
                <p class="lead">{t.lead}</p>
                <ol class="oc-points">
                    {t.points.map((point, at) => (
                        <li key={point}>
                            <i>{at + 1}</i>
                            {point}
                        </li>
                    ))}
                </ol>
                {cards ? (
                    <div class="oc-doors" role="group">
                        <button type="button" class="opt oc-door" disabled={busy} onClick={onStart}>
                            <span class="opt-body">
                                <span class="opt-title">{t.computerTitle}</span>
                                <span class="opt-sub">{t.computerSub}</span>
                                <span class="dw-btn dw-btn-lg dw-btn-accent oc-door-btn">{t.begin}</span>
                            </span>
                        </button>
                        <button type="button" class="opt oc-door" disabled={busy} onClick={onSpeaker}>
                            <span class="opt-body">
                                <span class="opt-title">{t.speakerTitle}</span>
                                <span class="opt-sub">{t.speakerSub}</span>
                                <span class="dw-btn dw-btn-lg dw-btn-light oc-door-btn">{t.speakerButton}</span>
                            </span>
                        </button>
                    </div>
                ) : (
                    <div class="oc-start-actions">
                        <button type="button" class="dw-btn dw-btn-lg dw-btn-accent" disabled={busy} onClick={onStart}>
                            {t.begin}
                        </button>
                        <button type="button" class="btn-ghost oc-start-link" disabled={busy} onClick={onSpeaker}>
                            {t.speaker}
                        </button>
                    </div>
                )}
                <p class="small oc-start-note">{cards ? t.homeNote : t.homeNoteOther}</p>
                <p class="small oc-start-note">{t.passwordNote}</p>
            </section>
        </div>
    );
}
