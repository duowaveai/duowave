// One onboarding → «Вход» (docs/plans/simpler-hub.md, stage 6f): a hub on a server. Its private networks and its
// outside address, a QR for each, and the home password first when there is none yet (`PhoneLine` does both).

import { tr } from '../../i18n';
import { PhoneLine } from '../connect';
import { useStepNav } from './nav';
import '../../ui/onboarding-canvas.css';
import '../../ui/onb-hub.css';

export function EntryStep() {
    const t = tr.onbHub.entry;
    useStepNav({}, []);
    return (
        <div class="onb-split">
            <section class="onb-col oc-col">
                <h1 class="h2">{t.title}</h1>
                <p class="lead">{t.lead}</p>
                <PhoneLine />
            </section>
        </div>
    );
}
