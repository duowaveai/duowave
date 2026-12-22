// «Персонаж и голос» (docs/plans/simpler-hub.md, decision 16; formerly «Персонаж», docs/plans/one-interface.md, stage 6):
// the character who answers, its manner, its word, all characters, and the voice it speaks with.
// Not drawn on the canvas: built from the kit by the page shape of the drawn pages (title, one line, groups of rows).
// Addresses: `#/settings/persona` the page, `#/settings/persona/all` all characters, `#/settings/persona/<id>`
// a character's card as a window (`own` is «Собрать своего»). A card opened from the page stands over the page and
// closing it returns there; a card opened from all characters, or by a link, stands over all characters.

import { useEffect } from 'preact/hooks';

import { tr } from '../../i18n';
import { KChevron } from '../../kit/icons';
import { PageHead } from '../../kit/parts';
import { usePanel } from '../../shell/context';
import { CharacterPage } from '../character';
import { ALL, CharactersTab } from '../characters';
import { VoiceParts } from '../voice-home';
import { SetPage } from './page';
import '../../kit/areas/set-char.css';

/** The card now open was opened from the page itself, not from all characters. */
let overPage = false;

export function CharacterSetPage() {
    const panel = usePanel();
    const item = panel.link.item ?? null;
    // Leaving the card or the page forgets where the card came from: a link opens it over all characters.
    useEffect(() => {
        if (!item || item === ALL) overPage = false;
    }, [item]);
    useEffect(
        () => () => {
            overPage = false;
        },
        [],
    );
    const page = (
        <SetPage id="persona">
            <CharacterPage
                onAll={() => panel.openItem('settings', 'persona', ALL)}
                onCard={(id) => {
                    overPage = true;
                    panel.openItem('settings', 'persona', id);
                }}
            />
            {/* The voice (docs/plans/simpler-hub.md, decision 16): a voice that waits for the owner on top of it. */}
            <VoiceParts />
        </SetPage>
    );
    if (!item) return page;
    if (item !== ALL && overPage)
        return (
            <>
                {page}
                <CharactersTab windowsOnly />
            </>
        );
    const t = tr.setChar;
    return (
        <div class="k-page">
            <div class="k-set-char-head">
                <nav class="k-set-char-path" aria-label={t.path}>
                    <button type="button" onClick={() => panel.openItem('settings', 'persona', null)}>
                        {tr.one.pages.persona.title}
                    </button>
                    <KChevron size={14} />
                    <span aria-current="page">{t.allTitle}</span>
                </nav>
                <PageHead title={t.allTitle} lead={t.allLead} />
            </div>
            <CharactersTab back={ALL} />
        </div>
    );
}
