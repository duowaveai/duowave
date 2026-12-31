// «Вид и язык» (docs/plans/hub-and-devices.md, board `ALook`): three blocks, and each says where it works. The language is
// the home's, the theme with its background the person's on every screen, light or dark this screen's own. In the fold: the
// order of the menu, the strip of shortcuts, the first steps, «Для разработчиков».

import { useEffect, useState } from 'preact/hooks';

import { api, can } from '../../api';
import { openLanguage, useFace } from '../../face/state';
import { deviceWord, useHome } from '../../home-devices';
import { tr, useLanguage } from '../../i18n';
import { KDevices, KGlobe, KPalette, KPhone, KWindow } from '../../kit/icons';
import { More } from '../../kit/more';
import { Button, Row, Section, Tile } from '../../kit/parts';
import { usePanel } from '../../shell/context';
import { Backgrounds, ModeSegments, ThemeRows, useThemeTitle } from '../../shell/theme-picker';
import { Sheet } from '../../ui/sheet';
import { VIA } from '../../via';
import { FirstStepsRow, ShortcutsRow, ownName } from '../settings';
import { SetPage } from './page';
import { Where } from './where';

export function LookSetPage() {
    const panel = usePanel();
    const { mine, several } = useHome();
    const theme = useThemeTitle();
    const [themes, setThemes] = useState(false);
    const t = tr.setPages.look;
    // A browser that is on no device of the home keeps its own choice. A speaker has no screen of its own.
    const word = mine ? deviceWord(mine, true) : 'browser';
    const here = word === 'speaker' ? 'browser' : word;
    const ScreenIcon = here === 'phone' ? KPhone : here === 'browser' ? KWindow : KDevices;
    return (
        <SetPage id="look">
            <LanguageBlock />
            <Section title={t.theme} where={<Where at="screens" />} lead={several ? t.themeLead : undefined} group>
                <Row
                    icon={
                        <Tile>
                            <KPalette size={16} />
                        </Tile>
                    }
                    title={tr.shell.themeLabel}
                    sub={theme}
                    end={
                        <Button size="sm" onClick={() => setThemes(true)}>
                            {t.changeTheme}
                        </Button>
                    }
                />
                <Backgrounds />
            </Section>
            <Section title={t.mode} where={<Where at={here === 'browser' || !mine ? 'browser' : mine} />} lead={several ? t.modeLead : undefined} group>
                <div class="k-row k-look-mode">
                    <Tile>
                        <ScreenIcon size={16} />
                    </Tile>
                    <span class="k-row-main">
                        <span class="k-row-t">{t.modeHere[here]}</span>
                    </span>
                    <span class="k-row-end">
                        <ModeSegments />
                    </span>
                </div>
            </Section>
            <More id="look" inside={t.more}>
                <Section group>
                    {can('station.view') && <Row title={t.menu} sub={t.menuSub} onClick={() => panel.go('settings', 'menu')} />}
                    <ShortcutsRow />
                    {/* The first steps open only in the gateway's own panel (app.tsx). */}
                    {can('settings.edit') && !VIA && <FirstStepsRow />}
                    <Row title={tr.one.pages.developer.title} sub={t.developerSub} onClick={() => panel.go('settings', 'developer')} />
                </Section>
            </More>
            {themes && (
                <Sheet title={tr.shell.themeLabel} onClose={() => setThemes(false)}>
                    <Section group>
                        <ThemeRows onLeave={() => setThemes(false)} />
                    </Section>
                </Sheet>
            )}
        </SetPage>
    );
}

/** «Язык»: the home's, and the one of this screen when the person chose another here. Both change in one window. */
function LanguageBlock() {
    const t = tr.setPages.look;
    const screen = useLanguage();
    const { language: open } = useFace();
    const [spoken, setSpoken] = useState<string | null>(null);
    // Read when the page opens and each time the window closes: the home's language is changed there.
    useEffect(() => {
        if (open) return;
        let alive = true;
        api.language().then(
            (answer) => alive && setSpoken(answer.language ?? null),
            () => undefined,
        );
        return () => {
            alive = false;
        };
    }, [open]);
    const home = spoken ?? screen;
    return (
        <Section title={t.language} where={<Where at="all" />} lead={t.languageLead} group>
            <Row
                icon={
                    <Tile>
                        <KGlobe size={16} />
                    </Tile>
                }
                title={<span lang={home}>{ownName(home)}</span>}
                end={
                    <Button size="sm" onClick={openLanguage}>
                        {t.changeLanguage}
                    </Button>
                }
            />
            {home !== screen && (
                <Row
                    icon={
                        <Tile>
                            <KWindow size={16} />
                        </Tile>
                    }
                    title={t.screenLanguage}
                    value={<span lang={screen}>{ownName(screen)}</span>}
                    onClick={openLanguage}
                />
            )}
        </Section>
    );
}
