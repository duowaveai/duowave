// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/now.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/now';

const pt: PartialTranslation<typeof ru> = {
    title: 'Agora',
    view: 'Como mostrar',
    desk: 'Início',
    list: 'Lista',
    loading: 'Lendo o que está acontecendo…',
    unavailable: 'O feed «Agora» não carregou.',
    nothing: 'Nada está acontecendo e nada espera por você.',
    summary: (going: number, asking: number) =>
        asking > 0
            ? `${asking} ${asking === 1 ? 'tarefa espera' : 'tarefas esperam'} por você, ${going} em andamento.`
            : going > 0
              ? `${going} ${going === 1 ? 'tarefa está' : 'tarefas estão'} em andamento.`
              : 'Nada está acontecendo agora.',
    all: 'A lista completa',
    hintsLead: 'Diga, por exemplo:',
    toolsHint: 'Conecte suas ferramentas de IA e as tarefas delas aparecem aqui. Isso fica em Apps, na aba Conexões.',
    toolsOpen: 'Conectar',
};

export default pt;
