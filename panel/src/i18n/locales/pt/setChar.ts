// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/setChar.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/setChar';

const pt: PartialTranslation<typeof ru> = {
    manners: {
        usual: 'Normal',
        shorter: 'Mais curto',
        longer: 'Mais detalhes',
        jokes: 'Com piadas',
        stricter: 'Mais rígido',
    },
    mannersNote: 'Um botão define de uma vez as três configurações abaixo. Qualquer uma pode ser mudada separadamente.',
    path: 'Caminho',
    allTitle: 'Todos os personagens',
    allLead: 'Quem pode responder. O escolhido responde a partir da próxima pergunta.',
};

export default pt;
