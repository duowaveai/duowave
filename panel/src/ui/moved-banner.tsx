import { MovedGateway, Station } from '../api';
import { displayName } from '../screens/stations';
import { drawingOf } from '../stations';
import { tr } from '../i18n';
import { Banner, Button } from '../kit/parts';

/**
 * Строка на главном экране: шлюз сменил порт (прежний был занят), а колонка всё ещё ходит на старый — её голос никуда
 * не доходит. «Переподключить» открывает мастер с этой колонкой и новым адресом шлюза: тот же путь, что при первом
 * подключении, с согласием и копией настроек колонки.
 */
export function MovedBanner({ moved, name, onReconnect }: { moved: MovedGateway; name?: Station; onReconnect: () => void }) {
    const drawing = drawingOf(name?.look, name?.deviceModel);
    const { Glyph } = drawing;
    return (
        <Banner
            label={tr.ui.movedLabel}
            tone="warn"
            icon={<Glyph color={drawing.color} size={20} />}
            title={tr.ui.movedTitle(name ? displayName(name, drawing) : moved.address)}
            text={tr.ui.movedAbout(moved.was, moved.now)}
            actions={
                <Button kind="dark" onClick={onReconnect}>
                    {tr.ui.reconnect}
                </Button>
            }
        />
    );
}
