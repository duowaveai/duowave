import { KSparkle } from '../kit/icons';
import { Banner, Button } from '../kit/parts';
import { tr } from '../i18n';

/**
 * Строка на главном экране: вышла новая версия шлюза. «Обновить» ведёт в «Дом → Шлюз → Обновления», где человек
 * читает, что нового, и сам соглашается на установку; «×» прячет строку до следующей версии (точка на «Дом» остаётся).
 * Срочный выпуск (critical) не прячется и говорит, поставит ли его шлюз сам или это надо сделать человеку.
 * `computer` — в окне колонки версия самого этого компьютера (update-offer.ts): он обновляется первым.
 */
export function UpdateBanner({
    version,
    critical = false,
    auto = false,
    computer = false,
    onOpen,
    onHide,
}: {
    version: string;
    critical?: boolean;
    auto?: boolean;
    computer?: boolean;
    onOpen: () => void;
    onHide: () => void;
}) {
    return (
        <Banner
            label={critical ? tr.ui.updateUrgentLabel : tr.ui.newGatewayVersion}
            role={critical ? 'alert' : undefined}
            tone={critical ? 'danger' : undefined}
            icon={<KSparkle size={16} />}
            title={critical ? tr.ui.updateUrgent(version) : tr.ui.updateAvailable(version)}
            short={critical ? undefined : tr.ui.updateShort(version)}
            text={!critical ? (computer ? tr.ui.updateForComputer : tr.ui.updateWhatsNew) : auto ? tr.ui.updateAutoSoon : tr.ui.updateInstallSoon}
            actions={
                <Button kind={critical ? 'dark' : 'accent'} onClick={onOpen}>
                    {tr.ui.update}
                </Button>
            }
            onHide={critical ? undefined : onHide}
            hideLabel={tr.ui.hideUntilNext}
        />
    );
}
