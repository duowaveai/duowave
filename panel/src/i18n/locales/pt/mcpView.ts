// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/mcpView.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/mcpView';

const pt: PartialTranslation<typeof ru> = {
    closed: 'Janela fechada',
    stopped: 'A janela escreveu rápido demais e foi parada.',
    failed: (why: string) => `A janela não abriu. ${why}`,
    fullscreen: 'Tela cheia',
    inline: 'Sair da tela cheia',
    close: 'Fechar a janela',
    frameTitle: (tool: string, server: string) => `Janela “${tool}”, servidor “${server}”`,
    asked: (list: string) => `A janela precisa de mais endereços: ${list}. Você pode permitir em “Conexões”.`,
    callTitle: 'A janela pede para executar uma ferramenta',
    callOk: 'Executar',
    messageTitle: 'A janela quer escrever na conversa',
    messageOk: 'Enviar',
    linkTitle: 'Abrir o link?',
    linkText: (server: string, url: string) => `A janela de “${server}” abre ${url}`,
    linkOk: 'Abrir',
    declined: 'A pessoa não concordou.',
    appFrameTitle: (title: string) => `Janela “${title}”`,
    appFailed: (why: string) => `A janela não abriu: ${why}`,
    appNoResources: 'Uma janela de app não lê recursos. Pegue os dados com uma função do app.',
    appFileTooBig: 'A imagem é grande demais para a janela.',
};

export default pt;
