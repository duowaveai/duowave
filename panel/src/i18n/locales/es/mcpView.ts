// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/mcpView.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/mcpView';

const es: PartialTranslation<typeof ru> = {
    closed: 'Ventana cerrada',
    stopped: 'La ventana escribió con demasiada frecuencia, así que se detuvo.',
    failed: (why: string) => `La ventana no se abrió. ${why}`,
    fullscreen: 'Pantalla completa',
    inline: 'Salir de pantalla completa',
    close: 'Cerrar la ventana',
    frameTitle: (tool: string, server: string) => `Ventana «${tool}», servidor «${server}»`,
    asked: (list: string) => `La ventana necesita más direcciones: ${list}. Puedes permitirlas en «Conexiones».`,
    callTitle: 'La ventana pide ejecutar una herramienta',
    callOk: 'Ejecutar',
    messageTitle: 'La ventana quiere escribir en la conversación',
    messageOk: 'Enviar',
    linkTitle: '¿Abrir el enlace?',
    linkText: (server: string, url: string) => `La ventana de «${server}» abre ${url}`,
    linkOk: 'Abrir',
    declined: 'La persona no aceptó.',
    appFrameTitle: (title: string) => `Ventana «${title}»`,
    appFailed: (why: string) => `La ventana no se abrió: ${why}`,
    appNoResources: 'Una ventana de app no lee recursos. Obtén los datos con una función de la app.',
    appFileTooBig: 'La imagen es demasiado grande para la ventana.',
};

export default es;
