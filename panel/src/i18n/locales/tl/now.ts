// Tagalog (Filipino): a draft by scripts/i18n/draft-panel.mjs from en/now.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/now';

const tl: PartialTranslation<typeof ru> = {
    title: 'Ngayon',
    view: 'Paano ipapakita',
    desk: 'Desktop',
    list: 'Listahan',
    loading: 'Binabasa kung ano ang nangyayari…',
    unavailable: 'Hindi na-load ang «Ngayon» feed.',
    nothing: 'Walang nangyayari at walang naghihintay sa iyo.',
    summary: (going: number, asking: number) =>
        asking > 0
            ? `${asking} ${asking === 1 ? 'Trabaho ang naghihintay' : 'Trabaho ang naghihintay'} sa iyo, ${going} ang umaandar.`
            : going > 0
              ? `${going} ${going === 1 ? 'Trabaho ang' : 'Trabaho ang'} umaandar.`
              : 'Walang nangyayari ngayon.',
    all: 'Buong listahan',
    hintsLead: 'Sabihin, halimbawa:',
    toolsHint: 'Ikonekta ang iyong mga AI tools at lalabas dito ang mga Trabaho nila. Nasa «Apps» iyon, sa «Connections» tab.',
    toolsOpen: 'Ikonekta',
};

export default tl;
