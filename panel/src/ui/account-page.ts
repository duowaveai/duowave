// The pages of the person's account at DuoWave (docs/plans/cloud-subscription.md, stages 1 and 3): the cabinet's plans,
// tokens and spending. The hub gives each address at the press, with the way back here and the panel's language, and asks
// the account often from then on: what was done there shows here by itself, and a task its budget holds goes on.
//
// The question of a held task has buttons that lead to such a page (`account` in a hub's card). They are no answer to
// the hub: the screen opens the page itself. `tapCard` is a card's tap in any place of the panel, those included.

import { api, type AccountPage, type ClientTapped, type DuowaveUse } from '../api';
import { locale } from '../i18n';
import { pageOnPress } from './open-page';

/** Opens a page of the cabinet. The address, when the browser let no window open: the place shows a link to it. */
export function openAccountPage(name: AccountPage, use?: DuowaveUse): Promise<string | null> {
    // The window is taken now, at the press: a browser takes one opened after the hub's answer for a popup.
    const page = pageOnPress();
    return api
        .accountLink(name, window.location.href, locale(), use)
        .then(({ url }) => (page.open(url) ? null : url))
        .catch((error) => {
            page.close();
            throw error;
        });
}

/** What a tap came to: the hub's answer, or `thinking` when «Мышление» is where the person goes on. */
export type CardTapped = Omit<ClientTapped, 'open'> & { open?: ClientTapped['open'] | 'thinking' };

/** A tap on a card of the hub, from a press of the person. */
export function tapCard(card: string, tap: string, input?: unknown): Promise<CardTapped> {
    if (tap !== 'account') return api.clientTap(card, tap, input);
    const { page, use } = (input ?? {}) as { page?: string; use?: DuowaveUse };
    // A key of the person's own is chosen in «Мышление»; a page the browser did not open has its button there too.
    if (page !== 'topup' && page !== 'plans') return Promise.resolve({ said: '', open: 'thinking' });
    return openAccountPage(page, use).then((url) => (url ? { said: '', open: 'thinking' } : { said: '' }));
}
