// The empty desk of a hub with no speaker and no talk on this computer (owner, 19.12: «давай переверстаем»): one row of
// two ways to talk, as wide as the showcase under it, each a picture, a title, two lines and its button. Formerly two
// stacked cards with a numbered list (ConnectFirstCard, MicFirstCard), where the showcase under them collapsed.

import { can } from '../api';
import { tr, useLanguage } from '../i18n';
import { KindArt } from '../kit/areas/set-home';
import { KMic } from '../kit/icons';
import { Button } from '../kit/parts';
import { WIKI_ROOT } from './connect';
import { useMicFirst } from './voice-input';
import '../ui/desk-start.css';

/** This computer with its microphone, in the flat style of «Добавить устройство» (kit/areas/set-home.tsx KindArt). */
function MicArt() {
    const body = { fill: 'var(--k-chip)', stroke: 'var(--k-sub)', 'stroke-opacity': 0.55, 'stroke-width': 1.5 };
    return (
        <svg class="k-set-home-kind-art" viewBox="0 0 120 72" aria-hidden="true" fill="none" stroke-linecap="round" stroke-linejoin="round">
            <rect x="30" y="14" width="60" height="38" rx="4" {...body} />
            <path d="M22 56h76l-4 6H26z" {...body} />
            <rect x="55" y="22" width="10" height="16" rx="5" fill="var(--k-accent)" stroke="var(--k-accent-text)" stroke-width="1.5" />
            <path d="M51 33a9 9 0 0 0 18 0M60 42v4" stroke="var(--k-accent-text)" stroke-width="1.5" />
        </svg>
    );
}

export function DeskStart({ onConnect }: { onConnect: () => void }) {
    const t = tr.desk.start;
    const mic = useMicFirst();
    const mayConnect = can('stations.manage');
    // A Yandex Station only in Russian, as on «Ещё можно» (owner 19.12: one setting up a computer in English sees no
    // speaker). Nothing to offer here: no block.
    const speaker = useLanguage() === 'ru';
    if (!mic.here && !speaker) return null;
    return (
        <section class="ds" aria-labelledby="ds-title">
            <header class="ds-head">
                <h2 id="ds-title" class="ds-title">
                    {t.title}
                </h2>
                {mic.here && speaker && <p class="ds-lead">{t.lead}</p>}
            </header>
            <div class="ds-cards">
                {mic.here && (
                    <article class="ds-card">
                        <div class="ds-pic">
                            <MicArt />
                        </div>
                        <h3>{t.micTitle}</h3>
                        <p>{t.micText}</p>
                        <div class="ds-act">
                            <Button kind="accent" icon={<KMic size={16} />} busy={mic.busy} onClick={() => void mic.start()}>
                                {mic.busy ? tr.voiceInput.enabling : t.micButton}
                            </Button>
                        </div>
                        {mic.problem && (
                            <p role="alert" class="ds-problem">
                                {mic.problem}
                            </p>
                        )}
                    </article>
                )}
                {speaker && (
                    <article class="ds-card">
                        <div class="ds-pic">
                            <KindArt kind="station" />
                        </div>
                        <h3>{t.speakerTitle}</h3>
                        <p>
                            {t.speakerBefore}
                            <a class="k-link" href={WIKI_ROOT} target="_blank" rel="noreferrer">
                                {t.speakerWiki}
                            </a>
                            {t.speakerAfter}
                        </p>
                        <div class="ds-act">
                            {mayConnect ? (
                                <Button kind={mic.here ? 'dark' : 'accent'} onClick={onConnect}>
                                    {t.speakerButton}
                                </Button>
                            ) : (
                                <span class="ds-note">{tr.connect.adminConnects}</span>
                            )}
                        </div>
                    </article>
                )}
            </div>
        </section>
    );
}
