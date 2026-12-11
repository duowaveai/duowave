// The kit's own page in the developer layer (docs/plans/one-interface.md, stage 1): every part of the kit on one
// page, to compare with the boards of the canvas. It opens from «Настройки» → «Для разработчиков». The cards of the
// card language stand in their own section, every part in every place (cards/kit-cards.tsx).

import { useState } from 'preact/hooks';

import { KitCards } from '../cards/kit-cards';
import { tr } from '../i18n';
import { Face, Mark } from '../kit/frame';
import { KChevron, KComputer, KMic, KModel, KSearch } from '../kit/icons';
import {
    Avatar,
    Badge,
    Button,
    Card,
    CardActions,
    CardHead,
    Chip,
    ChipButton,
    Chips,
    ChoiceCard,
    Choices,
    DangerRow,
    Field,
    IconButton,
    Input,
    Plan,
    Progress,
    Row,
    SearchField,
    Section,
    Segments,
    State,
    Thumb,
    Tile,
    Toggle,
} from '../kit/parts';
import { Sheet } from '../ui/sheet';
import { ask } from '../ui/confirm';

export function KitPage() {
    const t = tr.kit.page;
    const [on, setOn] = useState(true);
    const [off, setOff] = useState(false);
    const [view, setView] = useState('0');
    const [chip, setChip] = useState(0);
    const [filter, setFilter] = useState(0);
    const [choice, setChoice] = useState(0);
    const [text, setText] = useState('ДиВи');
    const [query, setQuery] = useState('');
    const [win, setWin] = useState<0 | 1 | 2>(0);
    return (
        <div class="k-page">
            <Section title={t.buttons}>
                <div class="k-chips">
                    <Button kind="dark">{t.dark}</Button>
                    <Button>{t.plain}</Button>
                    <Button kind="outline">{t.outline}</Button>
                    <Button kind="danger">{t.danger}</Button>
                    <Button kind="dark" busy>
                        {t.busy}
                    </Button>
                    <IconButton label={t.search} icon={KSearch} />
                    <IconButton label={t.search} icon={KSearch} badge={<Badge count={3} corner />} />
                </div>
            </Section>
            <Section title={t.switches}>
                <Segments role="group" label={t.switches} value={view} onChange={setView} items={t.segments.map((label, at) => ({ id: String(at), label }))} />
                <Chips label={t.switches}>
                    {t.chips.map((label, at) => (
                        <ChipButton key={label} selected={chip === at} onClick={() => setChip(at)}>
                            {label}
                        </ChipButton>
                    ))}
                </Chips>
                <Chips label={t.switches}>
                    {t.filters.map((label, at) => (
                        <ChipButton key={label} filter selected={filter === at} onClick={() => setFilter(at)}>
                            {label}
                        </ChipButton>
                    ))}
                </Chips>
                <Choices>
                    {t.segments.map((label, at) => (
                        <ChoiceCard key={label} selected={choice === at} onClick={() => setChoice(at)} title={label} sub={t.rowSub}>
                            <Mark size={32} />
                        </ChoiceCard>
                    ))}
                </Choices>
                <div class="k-chips">
                    <Chip>{t.chip}</Chip>
                    <Chip tone="ok">{t.works}</Chip>
                    <Chip tone="outline">{t.chip}</Chip>
                    <State tone="ok">{t.works}</State>
                    <State tone="warn">{t.works}</State>
                    <State tone="run">{t.works}</State>
                </div>
            </Section>
            <Section title={t.rows} group>
                <Row icon={<Tile><KMic size={16} /></Tile>} title={t.rowTitle} sub={t.rowSub} value={<State tone="ok">{t.works}</State>} onClick={() => undefined} />
                <Row icon={<Tile><KModel size={16} /></Tile>} title={t.rowTitle} sub={t.rowSub} value="3" onClick={() => undefined} />
                <Row title={t.toggleTitle} sub={t.toggleSub} end={<Toggle checked={on} onChange={setOn} label={t.toggleTitle} />} />
                <Row title={t.toggleTitle} end={<Toggle checked={off} onChange={setOff} label={t.toggleTitle} />} compact />
                <DangerRow onClick={() => undefined}>{t.danger}</DangerRow>
            </Section>
            <Section title={t.fields}>
                <Field label={t.fieldLabel}>{(id) => <Input id={id} value={text} onInput={(event) => setText(event.currentTarget.value)} />}</Field>
                <SearchField value={query} onInput={setQuery} placeholder={t.search} />
            </Section>
            <Section title={t.cards}>
                <Card label={t.cardTitle}>
                    <CardHead title={t.cardTitle} sub={t.cardSub} end={<Button>{t.stop}</Button>} />
                    <Progress value={66} label={t.progress} />
                </Card>
                <Card>
                    <CardHead title={t.cardTitle} end={<Chip>{t.chip}</Chip>} />
                    <CardActions>
                        <Button kind="dark">{t.dark}</Button>
                        <Button>{t.plain}</Button>
                        <Button kind="outline">{t.outline}</Button>
                    </CardActions>
                </Card>
                <div class="k-kit-faces">
                    <Face name="ДиВи" waiting={1} running={1} onClick={() => undefined} />
                    <Face name="ДиВи" waiting={0} running={0} calm={tr.one.faceCalm} onClick={() => undefined} />
                </div>
            </Section>
            <Section title={t.board}>
                <div class="k-kit-board">
                    <Avatar title={t.boardLead} kind="agent" />
                    <Avatar title={t.boardPerson} kind="person" />
                    <Avatar title={t.boardLead} kind="agent" away />
                    <Thumb word="PDF" />
                    <Thumb word="CSV" />
                </div>
                <Plan entries={t.boardPlan} waits={3} label={t.board} words={{ working: tr.projects.entryWorking, waits: tr.projects.entryWaits, skipped: tr.projects.entrySkipped }} />
            </Section>
            <KitCards />
            <Section title={t.windows}>
                <div class="k-chips">
                    <Button onClick={() => setWin(1)}>{t.openWindow}</Button>
                    <Button onClick={() => void ask({ title: t.confirmTitle, text: t.confirmText, ok: t.danger, danger: true })}>{t.openConfirm}</Button>
                </div>
            </Section>
            {win >= 1 && (
                <Sheet title={t.windowTitle} about={t.windowAbout} icon={<KComputer size={20} />} onClose={() => setWin(0)}>
                    <Section title={t.innerTitle} group>
                        <Row title={t.innerOpen} sub={t.rowSub} onClick={() => setWin(2)} />
                    </Section>
                </Sheet>
            )}
            {win === 2 && (
                <Sheet title={t.innerTitle} onClose={() => setWin(1)}>
                    <p class="k-lead">{t.toggleSub}</p>
                    <Row title={t.rowTitle} end={<KChevron size={16} />} />
                </Sheet>
            )}
        </div>
    );
}
