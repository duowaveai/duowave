// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/media.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/media';

const es: PartialTranslation<typeof ru> = {
    viewerLabel: 'Visor',
    close: 'Cerrar',
    previous: 'Atrás',
    next: 'Siguiente',
    counter: (n: number, of: number) => `${n} de ${of}`,
    fullscreen: 'Pantalla completa',
    share: 'Compartir',
    original: 'Descargar el original',
    opening: 'Abriendo…',
    notShown: 'El navegador no muestra este archivo, pero puedes descargarlo.',
    notPlayed: 'El navegador no reproduce este archivo, pero puedes descargarlo.',
    failed: 'no se pudo abrir',
    noViewer: 'el visor del panel no está aquí',
    nothing: 'no hay nada que mostrar',
    ownPath: 'se necesita una ruta a un archivo de su propia carpeta, por ejemplo episodes/01.mp4',
    draftNoFolder: 'un borrador no tiene carpeta propia',
    model3d: 'Modelo 3D',
    model3dHint: 'Gíralo con un dedo o el ratón, acerca con dos dedos o la rueda',
    model3dLoading: 'Cargando el modelo…',
    model3dFailed: 'El modelo no se abrió',
    model3dTooBig: 'El modelo pesa más de 20 MB: aquí no se puede girar',
    model3dNoGl: 'Aquí no se dibuja el 3D',
    model3dFile: 'Es un archivo para imprimir o para otro programa 3D: puedes descargarlo.',
};

export default es;
