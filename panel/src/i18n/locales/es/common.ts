// Spanish: a draft by scripts/i18n/draft-panel.mjs from en/common.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/common';

const es: PartialTranslation<typeof ru> = {
    save: 'Guardar',
    cancel: 'Cancelar',
    close: 'Cerrar',
    delete: 'Eliminar',
    remove: 'Quitar',
    add: 'Añadir',
    edit: 'Editar',
    retry: 'Reintentar',
    back: 'Atrás',
    next: 'Siguiente',
    done: 'Listo',
    yes: 'Sí',
    no: 'No',
    ok: 'OK',
    on: 'Activado',
    off: 'Desactivado',
    enable: 'Activar',
    disable: 'Desactivar',
    loading: 'Cargando…',
    wait: 'Un momento…',
    saved: 'Guardado',
    error: 'Error',
    errorCode: (status: number) => `Error ${status}`,
    gatewayUnavailable: 'El hub no está disponible; inténtalo de nuevo.',
    notFromGateway: 'El archivo no viene del hub',
    stationAnswersAgain: 'El altavoz vuelve a responder; inténtalo de nuevo.',
    more: 'Más',
    show: 'Mostrar',
    hide: 'Ocultar',
    open: 'Abrir',
    copy: 'Copiar',
    copied: 'Copiado',
    search: 'Buscar',
    nothingFound: 'No se encontró nada',
    language: 'Idioma',
    minutes: (n: number) => `${n} ${plural(n, { one: 'minuto', many: 'minutos', other: 'minutos' })}`,
    seconds: (n: number) => `${n} ${plural(n, { one: 'segundo', many: 'segundos', other: 'segundos' })}`,
    hours: (n: number) => `${n} ${plural(n, { one: 'hora', many: 'horas', other: 'horas' })}`,
    days: (n: number) => `${n} ${plural(n, { one: 'día', many: 'días', other: 'días' })}`,
};

export default es;
