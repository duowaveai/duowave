// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/frame.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/frame';

const pt: PartialTranslation<typeof ru> = {
    appCrashedLog: 'Janela: o app travou',
    appCrashed: 'A janela do app travou:',
    moduleNotHere: 'o módulo não é deste hub',
    noPlugin: 'o módulo não exporta plugin: export default definePlugin({…})',
    noPart: (part: string) => `o app não tem “${part}”`,
    failed: 'não deu certo',
    noTask: 'nenhuma tarefa',
    midiTooBig: 'O arquivo tem mais de 256 KB — não é uma melodia simples.',
    probeSilent: (id: string) => `a janela do app ${id} não respondeu`,
    frameTitle: (id: string) => `Janela do app ${id}`,
    reloadedItself: 'a janela recarregou sozinha — fechada',
    notAFile: 'não é um arquivo',
    asks: (id: string, title: string) => `“${id}” pergunta: ${title}`,
    didNotOpen: 'A janela não abriu:',
    tileFailed: 'Não abriu',
};

export default pt;
