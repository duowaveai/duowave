// The empty desk of a hub with no speaker and no talk on this computer (owner, 19.12: «давай переверстаем»): one row of
// two ways to talk, as wide as the showcase under it, each a picture, a title, two lines and its button. Formerly two
// stacked cards with a numbered list (ConnectFirstCard, MicFirstCard), where the showcase under them collapsed.

import { can } from '../api';
import { tr, useLanguage } from '../i18n';
import { KindArt } from '../kit/areas/set-home';
import { KMic } from '../kit/icons';
import { Button } from '../kit/parts';
import { MicArt } from '../machines';
import { WIKI_ROOT } from './connect';
import { useMicFirst } from './voice-input';
import '../ui/desk-start.css';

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
                            <MicArt class="k-set-home-kind-art" />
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
