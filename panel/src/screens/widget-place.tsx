// One widget of the desk as a place of its own, `#/widget/<key>` (docs/plans/phone-cards/README.md): where a phone that
// draws the desk itself leads from a tile it cannot draw. The same frame and data as on the desk, in the widget's largest
// size, with a way back to the desk; the phone's app has that way itself. Nothing here changes the desk.

import { useState } from 'preact/hooks';

import { missingWords, useScreenWidget } from '../float/known';
import { tr } from '../i18n';
import { KBackIcon } from '../kit/icons';
import { inPhoneApp } from '../phone-app';
import { usePanel } from '../shell/context';
import type { DeskWidget, WidgetSize } from '../shell/widgets';
import { WidgetFrame, WidgetNothing, WidgetSkeleton } from '../ui/widget';
import { boxOf } from './desk-cells';
import '../kit/areas/work-page.css';

const LARGEST: WidgetSize[] = ['large', 'tall', 'wide', 'small'];

export function WidgetPlace() {
    const panel = usePanel();
    const key = panel.link.section === 'widget' ? (panel.link.tab ?? '') : '';
    return (
        <div class="k-place k-deeper">
            {!inPhoneApp() && (
                <button type="button" class="k-work-back" onClick={() => panel.go('desk')}>
                    <KBackIcon size={16} />
                    {tr.one.desk}
                </button>
            )}
            <OneWidget key={key} id={key} />
        </div>
    );
}

function OneWidget({ id }: { id: string }) {
    const { widget, missing } = useScreenWidget(id);
    // The gateway shows it only to others: its frame draws nothing, the page says so.
    const [refused, setRefused] = useState(false);
    const words = refused ? tr.ui.screenNotShown : missingWords(missing);
    if (words) return <WidgetNothing words={words} />;
    if (!widget) return <WidgetSkeleton />;
    return <Drawn widget={widget} onRefused={setRefused} />;
}

function Drawn({ widget, onRefused }: { widget: DeskWidget; onRefused: (refused: boolean) => void }) {
    const size = LARGEST.find((one) => widget.sizes.includes(one)) ?? widget.size;
    const { w, h } = boxOf(size);
    return (
        <div style={{ width: `min(100%, ${w}px)`, height: `${h}px` }}>
            <WidgetFrame widget={widget} size={size} placed onRefused={onRefused}>
                <widget.Component />
            </WidgetFrame>
        </div>
    );
}
