// Who can recognise the speech and who can speak for all devices of the home, and who does it now (docs/plans/
// hub-and-devices.md, rule 4 and stage 5): the hub's own computer, the computers that help it, a cloud, Yandex. The rows
// of «Разговор» and «ДиВи», their windows (speech-window.tsx) and a computer's page name them the same way.

import { ApiError, api } from '../api';
import type { CloudPart, HelperView, HelpersView, HomeDevice, WhereRow } from '../api';
import { ownOs, pairOf, wordOf, type DeviceWord } from '../device-word';
import { applyHelpers, byHub, giverNow, readHelpers, useHelpers } from '../helpers';
import { centreOf, deviceWord, nameInside, useHome } from '../home-devices';
import { tr } from '../i18n';
import { usePanel } from '../shell/context';
import { VIA } from '../via';
import { plainVoice } from './dash-model';
import type { ModelsAt } from './far-models';
import { type Named, plainTitle, voiceNamed } from './speech-rows';

/** The hub's own computer in the hub's choice of who does a work. */
export const SELF = 'self';

/** The contract with which a computer is led from its hub (crates/duowave-base/src/core/helpers/contract.rs). */
const LED_SINCE = 5;

/** A computer that can take the part. */
export interface Doer {
    /** `self`, or the entry's id in the hub's list. */
    id: string;
    /** Its name as it stands inside a sentence. */
    name: string;
    word: DeviceWord;
    /** Where its models are read and changed; null: the hub is too old to ask it. */
    at: ModelsAt | null;
    /** The panel is open on it. */
    mine: boolean;
    helper?: HelperView;
    device?: HomeDevice;
}

export interface Who {
    /** The computers in the order the hub has them, its own first. */
    computers: Doer[];
    now?: WhereRow;
    /** The computer that does it now. */
    doer?: Doer;
    view?: HelpersView;
    /** The hub runs on a speaker: no models of its own. */
    onSpeaker: boolean;
    /** The home has more than one device: names and labels stand only then. */
    several: boolean;
}

/** A computer inside a sentence: «этот Мак» while the home has no other device, by its name otherwise. */
export const calledIn = (who: Who, doer: Doer): string => (who.several ? doer.name : pairOf(tr.device.page.here, doer.word));

/**
 * A computer the home takes work from. A phone, a relay and the second record of the same computer are none. One that has
 * not been on the line since the hub started says nothing of what it can do: it is listed too.
 */
function helps(helper: HelperView, part: CloudPart): boolean {
    if (helper.builtin || helper.relay || helper.state === 'twin' || helper.dial?.device === 'phone' || helper.kind === 'cloud') return false;
    return helper.enabled && helper.allowed && ((helper.contract ?? LED_SINCE) >= LED_SINCE || helper.abilities.some((entry) => entry.id === part));
}

/** Where a computer's models are read and changed: at its own gateway when the panel is open on it, else through the hub. */
export function modelsAt(view: HelpersView | null | undefined, helper: HelperView, mine: boolean): ModelsAt | null {
    if (mine) return 'own';
    return (view?.contract ?? 0) >= LED_SINCE ? { far: helper.id } : null;
}

/** What a computer says it does the part with, by its record at the hub: a title since contract 5, before it the file's name. */
export function toldOf(helper: HelperView | undefined, part: CloudPart): Named | undefined {
    const details = helper?.abilities.find((entry) => entry.id === part)?.details;
    if (part === 'hearing') {
        const title = details?.title ?? details?.model;
        return title ? { title: plainTitle(title) } : undefined;
    }
    if (details?.title) return voiceNamed(details.voice ?? '', details.title, details.name, tr.dashboard.sileroNames);
    const plain = plainVoice(details?.voice);
    return plain ? { title: plain } : undefined;
}

export function useWho(part: CloudPart): Who {
    const health = usePanel().health;
    const { view: devices, mine, several } = useHome();
    const { view } = useHelpers();
    const centre = centreOf(devices);
    const onSpeaker = centre ? centre.kind === 'station' : health?.placement?.role === 'station';
    const now = giverNow(view, part);
    const computers: Doer[] = [];
    if (!onSpeaker) {
        const here = !!centre && centre.id === mine?.id;
        const word = centre ? deviceWord(centre, here) : wordOf({ kind: 'computer', os: VIA ? null : ownOs() });
        const own = view?.helpers.find((helper) => helper.builtin);
        computers.push({ id: SELF, at: 'hub', name: centre ? nameInside(centre) : tr.one.thisComputer, word, mine: here, helper: own, device: centre });
    }
    for (const helper of view?.helpers ?? []) {
        if (!helps(helper, part)) continue;
        const device = devices?.devices.find((entry) => entry.id === `turbo:${helper.id}`);
        const here = !!device && device.id === mine?.id;
        computers.push({ id: helper.id, at: modelsAt(view, helper, here), name: device ? nameInside(device) : helper.name, word: device ? deviceWord(device, here) : 'computer', mine: here, helper, device });
    }
    const at = now && (byHub(now, view) ? SELF : now.helper);
    return { computers, now, doer: computers.find((entry) => entry.id === at), view, onSpeaker, several };
}

/**
 * The part is done by this one for all devices from now on: `self`, a computer's id, `cloud` or `yandex`. A hub before 0.47
 * chooses only among its devices: the sides of its own computer, a speaker's voice and Yandex's ear have calls of their own.
 */
export async function giveTo(part: CloudPart, who: string, onSpeaker: boolean): Promise<void> {
    try {
        applyHelpers(await api.chooseHelperDevice(part, who));
    } catch (error) {
        if (!(error instanceof ApiError && error.status === 404)) throw error;
        await olderHub(part, who, onSpeaker);
        await readHelpers(true);
    }
}

async function olderHub(part: CloudPart, who: string, onSpeaker: boolean): Promise<void> {
    if (who === 'yandex') {
        if (part === 'hearing') await api.setYandexEar(true);
        else if (onSpeaker) await api.setHomeVoice('alice');
        else await api.activateTts('yandex');
        return;
    }
    if (!onSpeaker && (who === 'cloud' || who === SELF)) {
        const side = who === 'cloud' ? 'cloud' : 'here';
        await api.setVariant(part === 'hearing' ? { hearing: side } : { voice: side });
    } else if (who === 'cloud' && part === 'voice') await api.setHomeVoice('cloud');
}

/** It was chosen for the part, or nobody was and it stands first in the order. */
function firstFor({ computers, view }: Who, doer: Doer, part: CloudPart): boolean {
    const chosen = view?.chosen?.[part];
    if (chosen) return chosen === doer.id;
    return computers.find((entry) => entry.id === SELF || !entry.helper?.without.includes(part))?.id === doer.id;
}

/** A computer that is away takes the part again once it is back: it was chosen for it, or stands first in the order. */
export function comesBack(who: Who, doer: Doer, part: CloudPart): boolean {
    if (doer.id === SELF || !doer.helper || doer.helper.without.includes(part)) return false;
    return firstFor(who, doer, part);
}

/**
 * The home takes the part from this computer as soon as it can. Not while whoever does it is the first asked: a cloud or
 * Yandex chosen for it, which a hub on a computer does not name in `chosen`.
 */
const meantFor = (who: Who, doer: Doer, part: CloudPart): boolean => who.doer?.id === doer.id || (!who.now?.first && firstFor(who, doer, part));

/** What this computer is to the home in the part: with it `standsOf` tells how far the voice chosen there is. */
export const placeOf = (who: Who, doer: Doer, part: CloudPart) => ({ does: who.doer?.id === doer.id, meant: meantFor(who, doer, part), other: !!who.now && who.now.by !== 'none' });
