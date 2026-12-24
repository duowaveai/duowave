// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/share.ts (a person who checked it writes «// checked» here).
// from an app's window).

import type { PartialTranslation } from '../../types';
import type ru from '../ru/share';

const pt: PartialTranslation<typeof ru> = {
    rightsAdminOnly: 'os links de um app são permitidos pelo administrador',
    cannotAsk: 'o painel não pode perguntar',
    badSender: 'from: person ou app/<id>',
    cannotShare: 'o painel não pode mostrar “Compartilhar”',
    fileNotHouse: 'o arquivo deve ser um endereço nas pastas da casa: files/…',
    nothingToSend: 'nada para enviar: é preciso address ou text',
    cannotRecord: 'o painel não pode gravar',
    folderNotHouse: 'a pasta deve ser um endereço nas pastas da casa: files/…',
    recordCancelled: 'gravação cancelada',
    recordBusy: 'já há uma gravação em andamento',
    draftNoShare: 'um rascunho não envia',
    draftNoFolder: 'um rascunho não tem pasta própria',
    draftSettings: 'as configurações de um rascunho são alteradas na oficina',
    settingsAdminOnly: 'as configurações de um app são alteradas pelo administrador',
    title: 'Compartilhar',
    textOnly: 'texto',
    fileNotReady: (why: string) => `O arquivo não está pronto: ${why}`,
    menuFailed: (why: string) => `O menu não abriu: ${why}`,
    savedToVideos: (name: string) => `Salvo em “Vídeos”: ${name}`,
    downloaded: 'Baixado',
    textCopied: 'Texto copiado',
    copyRefused: 'O navegador não deixou copiar. Selecione o texto e copie você mesmo.',
    pageOpened: (title: string, fromApp: boolean) =>
        `A página “${title}” abriu em uma nova aba: escolha o arquivo lá ${fromApp ? 'em “Vídeos” ou nos downloads' : 'na sua pasta'}.`,
    sent: (title: string) => `Enviado: ${title}`,
    done: 'Concluído',
    sendMenu: 'Enviar…',
    saveToVideos: 'Salvar em “Vídeos”',
    download: 'Baixar',
    copyText: 'Copiar texto',
    sending: 'Enviando…',
    gatewaySendsTitle: 'O DuoWave envia',
    pagesTitle: 'Plataformas, você mesmo carrega o arquivo',
    send: 'Enviar',
    openPage: 'Abrir',
    recordTitle: 'Gravar com a sua voz',
    upTo: (seconds: number) => `até ${seconds} s`,
    saving: 'Salvando…',
    record: 'Gravar',
    stop: (seconds: number) => `Parar · ${seconds} s`,
    cancel: 'Cancelar',
    micToApp: 'O painel abre o microfone, a janela do app nunca o recebe. A gravação vai para a pasta do app.',
    intoFolder: (name: string) => `A gravação vai para “${name}”.`,
    asks: (title: string) => `“${title}” pede`,
    once: 'Responda uma vez, depois sem mais perguntas. Você pode mudar isso em “Links” do app.',
    allowAll: 'Permitir tudo',
    notNow: 'Agora não',
    leavesHouseShort: 'sai da casa',
};

export default pt;
