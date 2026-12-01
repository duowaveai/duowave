import { Toggle } from '../kit/parts';

/**
 * On and off switch: the kit's toggle (docs/plans/one-interface.md, stage 9). Role `switch`; the label is read by screen
 * readers. The props stay as they were: screens not yet rebuilt and apps' windows (frame/sdk.tsx) use it.
 */
export function Switch({ on, label, disabled = false, onChange }: { on: boolean; label: string; disabled?: boolean; onChange: (on: boolean) => void }) {
    return <Toggle checked={on} label={label} disabled={disabled} onChange={onChange} />;
}
