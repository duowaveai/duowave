// «Скиллы» on the page «Агент» (docs/plans/agent-first.md, §8): the home's skills agents read. The build's and the
// catalog's are switched off and on; the person's and an agent's are removed, and the removed ones put back. An older
// gateway answers 404: the section is not shown. The kinds of answers (docs/plans/task-threads.md, section 16) are
// skills too: they stand first, on their own, called as people call them.

import { useEffect, useState } from 'preact/hooks';

import { SetView, SkillView, api, problemOf } from '../../api';
import { tr } from '../../i18n';
import { Button, Note, Row, Section, Toggle } from '../../kit/parts';
import { ask } from '../../ui/confirm';
import { Problem } from '../connectors';

/** `sets` — the home's sets (agent-sets.tsx): a skill a set brought names it, and a set switched rereads the list. */
export function SkillsSection({ sets = [] }: { sets?: SetView[] }) {
    const t = tr.setAgent;
    const [skills, setSkills] = useState<SkillView[] | null>(null);
    const [removed, setRemoved] = useState<SkillView[]>([]);
    const [busy, setBusy] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    const reread = () =>
        api.skills()
            .then((read) => {
                setSkills(read.skills);
                setRemoved(read.removed);
            })
            .catch(() => setSkills(null));
    useEffect(() => {
        void reread();
    }, [sets]);
    if (!skills) return null;
    const act = async (name: string, work: () => Promise<void>) => {
        setBusy(name);
        setError(null);
        try {
            await work();
            await reread();
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };
    const originOf = (skill: SkillView): string => {
        const set = skill.set && sets.find((entry) => entry.id === skill.set);
        if (set) return t.skillOfSet(set.title);
        return ({ bundled: t.skillBundled, catalog: t.skillCatalog, person: t.skillPerson, agent: t.skillAgent })[skill.origin];
    };
    const remove = async (skill: SkillView) => {
        const yes = await ask({ title: t.skillRemoveTitle(skill.name), text: t.skillRemoveText, ok: t.skillRemove });
        if (yes) await act(skill.name, () => api.removeSkill(skill.name));
    };
    const called = (skill: SkillView) => (skill.answer && skill.answer in t.answers ? t.answers[skill.answer as keyof typeof t.answers] : null);
    const answers = skills.flatMap((skill) => {
        const name = called(skill);
        return name ? [{ skill, name }] : [];
    });
    const rest = skills.filter((skill) => !called(skill));
    const toggle = (skill: SkillView, label: string) => (
        <Toggle checked={skill.on} label={label} busy={busy === skill.name} onChange={(on) => void act(skill.name, () => api.switchSkill(skill.name, on))} />
    );
    return (
        <>
            {answers.length > 0 && (
                <Section title={t.answersTitle} group>
                    <Note>{t.answersNote}</Note>
                    {answers.map(({ skill, name }) => (
                        <Row key={skill.name} title={name.title} sub={name.note} end={toggle(skill, name.title)} />
                    ))}
                </Section>
            )}
            <Section title={t.skillsTitle} group>
                <Note>{t.skillsNote}</Note>
                {rest.map((skill) => (
                    <Row
                        key={skill.name}
                        title={skill.name}
                        sub={`${originOf(skill)}. ${skill.talk ? `${t.skillTalk}. ` : ''}${skill.description}`}
                        end={
                            skill.origin === 'bundled' || skill.origin === 'catalog' ? (
                                toggle(skill, skill.name)
                            ) : (
                                <Button disabled={busy !== null} onClick={() => void remove(skill)}>
                                    {t.skillRemove}
                                </Button>
                            )
                        }
                    />
                ))}
            </Section>
            {removed.length > 0 && (
                <Section title={t.skillsRemoved} group>
                    {removed.map((skill) => (
                        <Row
                            key={skill.name}
                            title={skill.name}
                            sub={`${originOf(skill)}. ${skill.description}`}
                            end={
                                <Button disabled={busy !== null} onClick={() => void act(skill.name, () => api.restoreSkill(skill.name))}>
                                    {t.skillRestore}
                                </Button>
                            }
                        />
                    ))}
                </Section>
            )}
            <Problem text={error} />
        </>
    );
}
