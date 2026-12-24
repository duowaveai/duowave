// An agent on its page (docs/plans/app-windows.md, stage 6): the install brings only its card, the program is the
// person's to put in. Until it is found and signed in, the page says the one thing left, with the command to copy.

import { useEffect, useState } from 'preact/hooks';

import { type AgentCard, type HarnessView, api } from '../api';
import { tr } from '../i18n';
import { KCode, KWarn } from '../kit/icons';
import { Button } from '../kit/parts';
import { usePanel } from '../shell/context';
import type { PageModel } from './model';
import { Call, CopyLine, Line } from './parts';

export interface AgentProgram {
    card: AgentCard | null;
    /** What the person runs: «droid». */
    name: string;
    harness: HarnessView | null;
    /** It stands here and its program is not ready. */
    waits: boolean;
    /** The hub found its program, signed in and new enough. Neither this nor `waits`: the hub did not say. */
    ready: boolean;
    checking: boolean;
    /** Looked for by the button and not found. */
    missed: boolean;
    check: () => Promise<void>;
}

export function useAgentProgram(page: PageModel): AgentProgram {
    const panel = usePanel();
    const on = page.kind === 'agent' && page.here && !page.station;
    const [harness, setHarness] = useState<HarnessView | null>(null);
    const [checking, setChecking] = useState(false);
    const [missed, setMissed] = useState(false);
    const read = async (): Promise<HarnessView | null> => {
        const found = await api
            .harnesses()
            .then((answer) => answer.harnesses.find((one) => one.id === page.id) ?? null)
            .catch(() => null);
        setHarness(found);
        return found;
    };
    useEffect(() => {
        if (on) void read();
    }, [on, page.id, panel.version]);
    const card = harness?.card ?? page.entry?.agent ?? null;
    return {
        card,
        name: card?.program.name ?? page.title,
        harness,
        waits: on && !!harness?.ready.not,
        ready: on && !!harness && !harness.ready.not,
        checking,
        missed,
        check: async () => {
            setChecking(true);
            setMissed(false);
            const found = await read();
            setChecking(false);
            setMissed(!!found?.ready.not);
        },
    };
}

/** The one thing left before the agent works: its program, a newer one, or the sign-in. */
export function AgentCall({ page, agent }: { page: PageModel; agent: AgentProgram }) {
    const t = tr.appPage;
    const not = agent.harness?.ready.not;
    if (!not) return null;
    const missing = not.why === 'missing' || not.why === 'gone';
    const old = not.why === 'old';
    const install = not.install ?? agent.card?.program.install;
    const title = missing ? t.agentTitle(agent.name) : old ? t.agentOld(agent.name) : t.agentSignIn;
    const text = missing ? t.agentText : old ? t.agentOldText(not.version ?? '?', not.need ?? '?') : (not.hint ?? agent.card?.signin.hint ?? tr.magicplace.agentSignin(page.title));
    return (
        <Call title={title} text={text}>
            {(missing || old) && install && <CopyLine text={install} label={tr.connect.copy} />}
            {not.detail && <p>{not.detail}</p>}
            <div class="k-ap-call-end">
                <Button kind="outline" busy={agent.checking} onClick={() => void agent.check()}>
                    {t.check}
                </Button>
                {agent.missed && missing && <span class="k-ap-small">{t.agentNotFound(agent.name)}</span>}
            </div>
        </Call>
    );
}

/** Before the install: which program it needs, and that it works without asking when it does. */
export function AgentNeeds({ agent }: { agent: AgentProgram }) {
    const t = tr.appPage;
    return (
        <>
            <Line icon={KCode} title={t.agentWillNeed(agent.name)} sub={t.agentWillNeedSub} />
            {agent.card?.asks === false && <Line warn icon={KWarn} title={t.agentNoAsk} sub={tr.magicplace.agentNoQuestions} />}
        </>
    );
}
