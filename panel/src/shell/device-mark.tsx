// A second computer (docs/plans/one-interface-devices.md, stage D7; boards `TurboScreen`, `TurboAway`, `DevThis`): it
// shows the whole home through the pass, in the same shell as the hub. Its mark stands in the top bar and opens the
// window «Этот компьютер»; while the hub is away a notice says that what was there is shown and changes wait. The
// chat and the projects of a hub that is a speaker open here through the pass (docs/plans/one-interface-later.md,
// item 1, variant А of 07.12). For a hub that is another computer, «Чат» and «Проекты» still say «Разговор идёт на
// хабе» (the owner's decision 5, «Да, пять ячеек»).

import { useEffect, useState } from 'preact/hooks';

import { useOwnHealth } from '../home-devices';
import { tr } from '../i18n';
import { KApps, KComputer } from '../kit/icons';
import { Button, PageHead, StatusDot } from '../kit/parts';
import { THIS, openDevice } from '../screens/device-window';
import { awayShown, copyShown, onCopyChange } from '../via';
import { clock } from '../time';
import { usePanel } from './context';

import '../kit/areas/devices.css';

/** The mark of this computer at the top right: its name and «Турбо»; it opens its window. */
export function DeviceMark() {
    const own = useOwnHealth();
    const name = own?.gateway?.name ?? tr.device.thisComputer;
    const role = tr.setHome.chipTurbo;
    return (
        <button type="button" class="k-dev-mark" aria-label={tr.device.markLabel(name, role)} onClick={() => openDevice(THIS)}>
            <KComputer size={16} />
            <span class="k-dev-mark-name">{name}</span>
            <span class="k-dev-mark-role">{role}</span>
        </button>
    );
}

/** The time the pass's copy was taken, while the hub is away; null — the hub answers itself. */
function useCopy(): number | null {
    const [, rerender] = useState(0);
    useEffect(() => onCopyChange(() => rerender((n) => n + 1)), []);
    return copyShown();
}

/**
 * «Хаб не на связи»: what was there is shown, changes wait for it (board `TurboAway`). `away` — the hub's health does
 * not come through the pass: a hub that is a computer leaves no copy, only the failure (owner's hand check 01.12).
 */
export function HubAwayNotice({ away = false }: { away?: boolean }) {
    const copy = useCopy();
    if (copy === null && !away) return null;
    const since = awayShown();
    return (
        <div class="k-dev-away">
            <div class="k-dev-state" role="status">
                <StatusDot tone="warn" />
                <span class="k-dev-state-main">
                    <span class="k-dev-state-t">{since === null ? tr.device.hubAwayTitle : `${tr.device.hubAwayTitle} ${tr.device.since(clock(new Date(since).toISOString()))}`}</span>
                    <span class="k-dev-state-s">{tr.device.awayNoticeText}</span>
                </span>
                <Button kind="outline" onClick={() => location.reload()}>
                    {tr.device.checkAgain}
                </Button>
            </div>
        </div>
    );
}

/**
 * «Чат» and «Проекты» on a second computer whose hub's chat does not come through the pass yet (a hub that is another
 * computer): the talk goes on at the hub (the note for later, section 3, item 1).
 */
export function HubChatPage() {
    const panel = usePanel();
    return (
        <div class="k-dev-hubchat">
            <PageHead title={tr.device.chatOnHub} lead={tr.device.chatOnHubText} />
            <Button kind="dark" icon={<KApps size={16} />} onClick={() => panel.go('apps')}>
                {tr.device.openApps}
            </Button>
        </div>
    );
}
