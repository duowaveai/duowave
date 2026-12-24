// Who thought an answer or leads a task, in words for people: the home's own agents by the panel's words, in the
// language of this device, any other by the name the hub gives it.

import type { ChatThought } from '../api';
import { tr } from '../i18n';
import { metaOf, type MetaView } from './lines';

/** «Claude», «Яндекс», «Агент» of the line under an answer. */
export function whoOf(view: MetaView): string {
    const t = tr.chat;
    const who = view.who;
    if (!who) return '';
    return who.t === 'name' ? who.name : who.t === 'yandex' ? t.metaYandex : who.t === 'agent' ? t.metaAgent : t.metaSimple;
}

/** An agent or a system that leads a task. `place`: where a home's own agent stands. */
export interface Doer {
    title: string;
    place?: ChatThought['place'];
}

const viewOf = (doer: Doer): MetaView => metaOf({ by: 'agent', kind: 'agent', name: doer.title, place: doer.place });

export const agentCalled = (doer: Doer): string => (doer.place ? whoOf(viewOf(doer)) : doer.title);

/** Where it stands: «на своей машине», «на Турбо». Empty for one by its address. */
export function agentStands(doer: Doer): string {
    const { where } = viewOf(doer);
    return where ? tr.chat.thoughtWhere(where) : '';
}
