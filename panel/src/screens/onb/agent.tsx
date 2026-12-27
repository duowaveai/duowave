// Which machine of the built-in agent the first steps advise (docs/plans/onboarding-simple.md): from the computer's tier.
// The step itself is onb/agent-step.tsx.

import type { OwnAgentBox } from '../../api';

/** The machine advised here: Hermes on a strong computer, the light agent on the others, when it is out. */
export function advisedBox(boxes: OwnAgentBox[], tier: 'strong' | 'normal' | 'weak' | null): string | null {
    const out = boxes.filter((box) => box.available);
    if (out.length === 0) return null;
    const light = out.find((box) => box.id === 'light');
    const hermes = out.find((box) => box.id === 'hermes');
    if (tier === 'strong' && hermes) return hermes.id;
    return (light ?? hermes ?? out[0]).id;
}
