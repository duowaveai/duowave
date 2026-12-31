// The line over the desk of a hub that stands on a speaker, while that speaker's voice goes past DuoWave: the hub works,
// the household talks to it by text, and the voice comes back by one press (finding 60 of the hand checks of 28.12:
// such a hub showed «connect a speaker» in place of its desk).

import { useState } from 'preact/hooks';

import { api, can, problemOf } from '../api';
import { goesOn } from '../hub-back';
import { useBackRun } from '../hub-back-run';
import { tr } from '../i18n';
import { KWave } from '../kit/icons';
import { Banner, Button } from '../kit/parts';

export function VoiceAwayBanner() {
    const t = tr.placement;
    const [busy, setBusy] = useState(false);
    const [said, setSaid] = useState<{ ok: boolean; text: string } | null>(null);
    const returns = goesOn(useBackRun());
    const back = async () => {
        setBusy(true);
        setSaid(null);
        try {
            await api.pointLocal();
            setSaid({ ok: true, text: t.voiceBackDone });
        } catch (error) {
            setSaid({ ok: false, text: problemOf(error) });
        } finally {
            setBusy(false);
        }
    };
    // The hub goes back to the computer and the voice goes there first: this button would undo the move.
    if (returns) return null;
    return (
        <Banner
            role="status"
            tone={said?.ok ? undefined : 'warn'}
            icon={<KWave size={20} />}
            title={t.voiceNotHere}
            text={said?.text}
            actions={
                can('stations.manage') && !said?.ok ? (
                    <Button kind="dark" busy={busy} onClick={() => void back()}>
                        {t.giveVoiceBack}
                    </Button>
                ) : undefined
            }
        />
    );
}
