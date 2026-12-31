// Whose setting this is, said with the names of this home (docs/plans/hub-and-devices.md, rule 2 and «Words»): the label
// beside a heading, and the four lines of its card: what changes, when, who may change it, where it is kept. A home with
// one device sees no labels (rule 6).

import type { HomeDevice, HomeDevices } from '../../api';
import { type DeviceWord, pairOf } from '../../device-word';
import { centreOf, deviceTitle, deviceWord, nameInside, useHome } from '../../home-devices';
import { formatList, tr } from '../../i18n';
import { KAllDevices, KApps, KGlobe, KUser } from '../../kit/icons';
import { WhereLabel, type WhereLine } from '../../kit/where';
import { KMoon } from '../char-icons';
import { deviceIcon } from '../device-parts';

/**
 * `all`: shared by all devices. `screens`: this person's, on every screen. `each`: every device has its own. A device, or
 * `here` for the one the panel is open on, or `browser` where it is open on none of them: only there.
 */
export type WhereAt = 'all' | 'screens' | 'each' | 'here' | 'browser' | HomeDevice;

/** `asleep`: a shared setting whose device sleeps now, a Mac or another computer: it is kept, and works once it wakes up. */
export function Where({ at, asleep }: { at: WhereAt; asleep?: DeviceWord }) {
    const { view, mine, several } = useHome();
    const t = tr.where;
    if (!several || !view) return null;
    const card = (what: string, when: string, who: string, kept: string): WhereLine[] => [
        { cap: t.what, text: what },
        { cap: t.when, text: when },
        { cap: t.who, text: who },
        { cap: t.kept, text: kept },
    ];
    if (at === 'all') {
        const centre = centreOf(view);
        const kept = centre ? t.keptHubOn(nameInside(centre)) : t.keptHub;
        if (asleep) return <WhereLabel tone="waits" icon={KMoon} label={pairOf(t.asleep, asleep)} lines={card(namesOf(view), pairOf(t.whenWakes, asleep), t.whoOwner, kept)} />;
        return <WhereLabel tone="shared" icon={KAllDevices} label={t.all} lines={card(namesOf(view), t.whenAwake, t.whoOwner, kept)} />;
    }
    if (at === 'screens') return <WhereLabel icon={KUser} label={t.screens} lines={card(t.whatScreens, t.whenOnce, t.whoYou, t.keptHub)} />;
    if (at === 'each') return <WhereLabel icon={KApps} label={t.each} lines={card(t.whatEach, t.whenOnce, t.whoEach, t.keptEach)} />;
    if (at === 'browser') return <WhereLabel icon={KGlobe} label={t.own.browser} lines={card(t.whatBrowser, t.whenOnce, t.whoHere.browser, t.keptHere.browser)} />;
    const device = at === 'here' ? mine : at;
    if (!device) return null;
    const here = mine?.id === device.id;
    const word = deviceWord(device, here);
    // A speaker has no screen of its own: what it does is kept at the hub, and the owner changes it from anywhere. A
    // computer or a phone seen from another device is changed only on it.
    if (word === 'speaker') return <WhereLabel icon={deviceIcon(device, here)} label={t.own.speaker} lines={card(t.whatOnly(nameInside(device)), t.whenOnce, t.whoOwner, t.keptHub)} />;
    const [label, kept] = here ? [t.own[word], t.keptHere[word]] : [t.far[word], t.keptFar[word]];
    return <WhereLabel icon={deviceIcon(device, here)} label={label} lines={card(t.whatOnly(nameInside(device)), t.whenOnce, t.whoHere[word], kept)} />;
}

/** «Мак в кабинете, колонка «Кухня» и iPhone»: whom a shared setting reaches. */
function namesOf(view: HomeDevices): string {
    const devices = view.devices.filter((device) => device.kind !== 'cloud' && !device.relay);
    return formatList(devices.map((device, at) => (at === 0 ? deviceTitle(device) : nameInside(device))));
}
