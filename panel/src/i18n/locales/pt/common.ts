// Portuguese: a draft by scripts/i18n/draft-panel.mjs from en/common.ts (a person who checked it writes «// checked» here).
import { plural } from '../../format';
import type { PartialTranslation } from '../../types';
import type ru from '../ru/common';

const pt: PartialTranslation<typeof ru> = {
    save: 'Salvar',
    cancel: 'Cancelar',
    close: 'Fechar',
    delete: 'Excluir',
    remove: 'Remover',
    add: 'Adicionar',
    edit: 'Editar',
    retry: 'Tentar novamente',
    back: 'Voltar',
    next: 'Avançar',
    done: 'Concluído',
    yes: 'Sim',
    no: 'Não',
    ok: 'OK',
    on: 'Ligado',
    off: 'Desligado',
    enable: 'Ligar',
    disable: 'Desligar',
    loading: 'Carregando…',
    wait: 'Um momento…',
    saved: 'Salvo',
    error: 'Erro',
    errorCode: (status: number) => `Erro ${status}`,
    gatewayUnavailable: 'O hub está inacessível — tente novamente.',
    notFromGateway: 'O arquivo não é do hub',
    stationAnswersAgain: 'O alto-falante está respondendo novamente — tente novamente.',
    more: 'Mais',
    show: 'Mostrar',
    hide: 'Ocultar',
    open: 'Abrir',
    copy: 'Copiar',
    copied: 'Copiado',
    search: 'Buscar',
    nothingFound: 'Nada encontrado',
    language: 'Idioma',
    minutes: (n: number) => `${n} ${plural(n, { one: 'minuto', other: 'minutos' })}`,
    seconds: (n: number) => `${n} ${plural(n, { one: 'segundo', other: 'segundos' })}`,
    hours: (n: number) => `${n} ${plural(n, { one: 'hora', other: 'horas' })}`,
    days: (n: number) => `${n} ${plural(n, { one: 'dia', other: 'dias' })}`,
};

export default pt;
