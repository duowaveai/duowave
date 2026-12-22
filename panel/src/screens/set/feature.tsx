// The top of a page of «Возможности» (docs/plans/simpler-hub.md, decision 16): the feature's switch, and under it how
// much memory and RAM it takes.

import { Row, Section, Toggle } from '../../kit/parts';

export function FeatureSwitch({ title, size, on, busy, onChange }: { title: string; size: string; on: boolean; busy?: boolean; onChange: (on: boolean) => void }) {
    return (
        <Section group label={title}>
            <Row title={title} sub={<span class="k-row-note">{size}</span>} end={<Toggle checked={on} label={title} busy={busy} onChange={onChange} />} />
        </Section>
    );
}
