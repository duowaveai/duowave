// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/firstRun.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/firstRun';

const pt: PartialTranslation<typeof ru> = {
    title: (name: string) => `O DuoWave já está rodando no alto-falante “${name}”`,
    about: 'O alto-falante responde sozinho, até quando o computador está dormindo. Este computador pode ajudá-lo enquanto estiver ligado: reconhecer a fala, falar as respostas, pegar tarefas pesadas, guardar cópias das configurações. Você pode mover o DuoWave para o computador depois: “Configurações” → a página do alto-falante → “Escolher outro hub”.',
    about__mac: 'O alto-falante responde sozinho, até quando o Mac está dormindo. Este Mac pode ajudá-lo enquanto estiver ligado: reconhecer a fala, falar as respostas, pegar tarefas pesadas, guardar cópias das configurações. Você pode mover o DuoWave para o Mac depois: “Configurações” → a página do alto-falante → “Escolher outro hub”.',
    help: 'Computador como o Turbo do alto-falante',
    help__mac: 'Mac como o Turbo do alto-falante',
    moreStations: (names: string) => `Mais alto-falantes com DuoWave: ${names}.`,
};

export default pt;
