// «+» — новый виджет на стол (docs/plans/desk.md, макет SpaceAddPanel): готовые виджеты, встроенные и из приложений,
// которых на столе ещё нет, и «Каталог» — за новыми приложениями. Убранный со стола виджет ставится отсюда снова.
// Сверху — просьба словами: виджет рисует агент мастерской (screens/widget-agent.tsx). A window of the kit
// (docs/plans/one-interface.md, stage 5): one window at a time, as on the board `PcWindow`.

import { ComponentChildren } from 'preact';

import { tr } from '../i18n';
import { KApps, KPlus } from '../kit/icons';
import { Button } from '../kit/parts';
import { usePanel } from '../shell/context';
import { DeskWidget, onDesk, useDeskLayout, useShownDesk, useWidgets } from '../shell/widgets';
import { Sheet, WinRow, WinSection } from '../ui/sheet';

export function AddWidgetPanel({ onClose, children }: { onClose: () => void; children?: ComponentChildren }) {
    const panel = usePanel();
    const role = panel.role.role;
    // The desk on screen: a project's desk gets what is put here.
    const desk = useShownDesk(role);
    const widgets = useWidgets(role, panel.health, desk);
    const [layout, actions] = useDeskLayout(desk);
    const t = tr.apps;
    const off = widgets.filter((widget) => !onDesk(widget, layout, desk));
    const put = (widget: DeskWidget) => {
        actions.add(widget.key);
        onClose();
    };
    return (
        <Sheet title={t.addTitle} about={t.addAbout} onClose={onClose}>
            {children}
            <WinSection title={off.length > 0 ? t.readyTitle : undefined} group>
                {off.map((widget) => {
                    const { icon: Icon } = widget;
                    return (
                        <WinRow
                            key={widget.key}
                            icon={Icon ? <Icon size={18} /> : <KPlus size={18} />}
                            title={widget.title ?? widget.id}
                            sub={[widget.plugin === 'core' ? t.builtIn : t.fromApp, widget.size === 'large' ? t.sizeLarge : t.sizeSmall].join(' · ')}
                        >
                            <Button size="sm" onClick={() => put(widget)}>
                                {t.put}
                            </Button>
                        </WinRow>
                    );
                })}
                {off.length === 0 && <WinRow title={t.readyAllOnDesk} />}
                <WinRow icon={<KApps size={18} />} title={tr.one.catalog} sub={t.catalogRowSub}>
                    <Button
                        size="sm"
                        onClick={() => {
                            onClose();
                            // Готовые виджеты — в каталоге (docs/plans/magicplace.md), сразу с фильтром «Виджет».
                            panel.go('magicplace', 'store', undefined, { face: 'widget' });
                        }}
                    >
                        {tr.magicplace.open}
                    </Button>
                </WinRow>
            </WinSection>
            <p class="k-small">{t.dragHint}</p>
        </Sheet>
    );
}
