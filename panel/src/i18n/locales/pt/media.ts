// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/media.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/media';

const pt: PartialTranslation<typeof ru> = {
    viewerLabel: 'Visualizador',
    close: 'Fechar',
    previous: 'Voltar',
    next: 'Avançar',
    counter: (n: number, of: number) => `${n} de ${of}`,
    fullscreen: 'Tela cheia',
    share: 'Compartilhar',
    original: 'Baixar o original',
    opening: 'Abrindo…',
    notShown: 'O navegador não mostra este arquivo, mas você pode baixá-lo.',
    notPlayed: 'O navegador não reproduz este arquivo, mas você pode baixá-lo.',
    failed: 'não foi possível abrir',
    noViewer: 'o visualizador do painel não está aqui',
    nothing: 'nada para mostrar',
    ownPath: 'é preciso um caminho para um arquivo da própria pasta, por exemplo episodes/01.mp4',
    draftNoFolder: 'um rascunho não tem pasta própria',
    model3d: 'Modelo 3D',
    model3dHint: 'Gire com o dedo ou o mouse, aproxime com dois dedos ou a roda',
    model3dLoading: 'Carregando o modelo…',
    model3dFailed: 'O modelo não abriu',
    model3dTooBig: 'O modelo tem mais de 20 MB: não dá para girá-lo aqui',
    model3dNoGl: 'O 3D não é desenhado aqui',
    model3dFile: 'Este é um arquivo para impressão ou outro programa 3D: você pode baixá-lo.',
};

export default pt;
