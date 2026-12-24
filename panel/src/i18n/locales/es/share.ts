// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/share.ts (a person who checked it writes «// checked» here).
// from an app's window).

import type { PartialTranslation } from '../../types';
import type ru from '../ru/share';

const es: PartialTranslation<typeof ru> = {
    rightsAdminOnly: 'los vínculos de una app los permite el administrador',
    cannotAsk: 'el panel no puede preguntar',
    badSender: 'from: person o app/<id>',
    cannotShare: 'el panel no puede mostrar «Compartir»',
    fileNotHouse: 'el archivo debe ser una dirección en las carpetas del hogar: files/…',
    nothingToSend: 'nada que enviar: se necesita address o text',
    cannotRecord: 'el panel no puede grabar',
    folderNotHouse: 'la carpeta debe ser una dirección en las carpetas del hogar: files/…',
    recordCancelled: 'grabación cancelada',
    recordBusy: 'ya hay una grabación en curso',
    draftNoShare: 'un borrador no envía',
    draftNoFolder: 'un borrador no tiene carpeta propia',
    draftSettings: 'los ajustes de un borrador se cambian en el taller',
    settingsAdminOnly: 'los ajustes de una app los cambia el administrador',
    title: 'Compartir',
    textOnly: 'texto',
    fileNotReady: (why: string) => `El archivo no está listo: ${why}`,
    menuFailed: (why: string) => `El menú no se abrió: ${why}`,
    savedToVideos: (name: string) => `Guardado en «Vídeos»: ${name}`,
    downloaded: 'Descargado',
    textCopied: 'Texto copiado',
    copyRefused: 'El navegador no dejó copiar. Selecciona el texto y cópialo tú.',
    pageOpened: (title: string, fromApp: boolean) =>
        `La página «${title}» se abrió en una pestaña nueva: elige ahí el archivo ${fromApp ? 'de «Vídeos» o de las descargas' : 'de tu carpeta'}.`,
    sent: (title: string) => `Enviado: ${title}`,
    done: 'Listo',
    sendMenu: 'Enviar…',
    saveToVideos: 'Guardar en «Vídeos»',
    download: 'Descargar',
    copyText: 'Copiar texto',
    sending: 'Enviando…',
    gatewaySendsTitle: 'DuoWave envía',
    pagesTitle: 'Plataformas, sube el archivo tú mismo',
    send: 'Enviar',
    openPage: 'Abrir',
    recordTitle: 'Grabar con tu propia voz',
    upTo: (seconds: number) => `hasta ${seconds} s`,
    saving: 'Guardando…',
    record: 'Grabar',
    stop: (seconds: number) => `Detener · ${seconds} s`,
    cancel: 'Cancelar',
    micToApp: 'El micrófono lo abre el panel; la ventana de la app nunca lo recibe. La grabación va a la carpeta de la app.',
    intoFolder: (name: string) => `La grabación va a «${name}».`,
    asks: (title: string) => `«${title}» pide`,
    once: 'Responde una vez y luego no habrá más preguntas. Puedes cambiarlo en «Vínculos» de la app.',
    allowAll: 'Permitir todo',
    notNow: 'Ahora no',
    leavesHouseShort: 'sale de la casa',
};

export default es;
