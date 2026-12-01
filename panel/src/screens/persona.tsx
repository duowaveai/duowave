// The text of a character (docs/plans/one-interface.md, stage 6): the editor that the character's card and «Собрать
// своего» open (screens/characters.tsx), and the former choice of a manner for a gateway without characters. Laid out
// with the kit; the gateway adds the rules of speech (short, no lists, no emoji) to any text itself.

import type { Ref } from 'preact';
import { useEffect, useRef, useState } from 'preact/hooks';

import { PersonaInfo, api, problemOf } from '../api';
import { tr } from '../i18n';
import { Button, Row, Section, SkeletonRows, State } from '../kit/parts';
import { assistant, byMode } from '../words';
import '../kit/areas/set-char.css';

/** What one press said: a quiet line, a warning or an error. */
export interface CharNote {
    notice?: string;
    warning?: string;
    error?: string;
}

/** The line under an action: what it did, or what went wrong. */
export function NoteLine({ note }: { note?: CharNote | null }) {
    if (!note) return null;
    return (
        <>
            {note.notice && (
                <p class="k-small k-set-char-hint" role="status">
                    {note.notice}
                </p>
            )}
            {note.warning && (
                <p class="k-small k-set-char-hint k-set-char-warn" role="status">
                    {note.warning}
                </p>
            )}
            {note.error && (
                <p class="k-small k-set-char-hint k-set-char-error" role="alert">
                    {note.error}
                </p>
            )}
        </>
    );
}

/**
 * The editor of a character's text: the field, a line about the rules of speech and «Сохранить». The card of a
 * character and «Собрать своего» open it; the caller saves (PUT /api/v1/persona).
 */
export function PersonaEditor({
    draft,
    onDraft,
    onSave,
    busy = false,
    basis,
    editorRef,
    label = tr.characters.ownCharacter,
    placeholder = tr.characters.editorPlaceholder(assistant()),
    saveLabel = tr.characters.save,
    readOnly = false,
}: {
    draft: string;
    onDraft: (text: string) => void;
    onSave: () => void;
    busy?: boolean;
    /** Whose text it started from: said under the field. */
    basis?: string;
    editorRef?: Ref<HTMLTextAreaElement>;
    label?: string;
    placeholder?: string;
    saveLabel?: string;
    /** Only to read: no «Сохранить». */
    readOnly?: boolean;
}) {
    return (
        <div class="k-set-char-editor">
            <textarea
                ref={editorRef}
                class="k-textarea"
                rows={6}
                value={draft}
                readOnly={readOnly}
                onInput={(event) => onDraft((event.currentTarget as HTMLTextAreaElement).value)}
                placeholder={placeholder}
                aria-label={label}
            />
            <div class="k-set-char-editor-foot">
                <span class="k-small">
                    {basis ? tr.characters.basisLine(basis) : ''}
                    {tr.characters.speechRules}
                </span>
                {!readOnly && (
                    <Button size="sm" busy={busy} onClick={onSave}>
                        {saveLabel}
                    </Button>
                )}
            </div>
        </div>
    );
}

/**
 * The manner of a gateway without characters (an older one): ready texts apply at once (the text is read for every
 * question), an own one is written in the editor and saved. The rules of speech the gateway adds to any text itself.
 */
export function PersonaTab({ isAdmin }: { isAdmin: boolean }) {
    const [info, setInfo] = useState<PersonaInfo | null>(null);
    const [draft, setDraft] = useState('');
    const [edited, setEdited] = useState(false);
    const [basis, setBasis] = useState('');
    const [notes, setNotes] = useState<Record<string, CharNote>>({});
    const [busy, setBusy] = useState<Record<string, boolean>>({});
    const editor = useRef<HTMLTextAreaElement | null>(null);

    useEffect(() => {
        let alive = true;
        void api
            .persona()
            .then((fresh) => {
                if (!alive) return;
                setInfo(fresh);
                if (!edited) setDraft(fresh.persona);
            })
            .catch(() => undefined);
        return () => {
            alive = false;
        };
    }, []);

    const say = (id: string, note: CharNote) => setNotes((all) => ({ ...all, [id]: note }));
    const mark = (id: string, on: boolean) => setBusy((all) => ({ ...all, [id]: on }));

    /** Fresh from the gateway: the editor shows again what speaks now. */
    const accepted = (fresh: PersonaInfo): void => {
        setInfo(fresh);
        setDraft(fresh.persona);
        setEdited(false);
        setBasis('');
    };

    /** Apply a ready text: it speaks from the next question. */
    const apply = async (preset: { id: string; title: string }) => {
        if (!isAdmin) return;
        // The confirmation stands under the last pressed text only.
        setNotes({});
        mark(preset.id, true);
        try {
            accepted(await api.setPreset(preset.id));
            say(preset.id, { notice: preset.id === 'standard' ? tr.characters.returnedToStandard : tr.characters.spokenThis });
        } catch (e) {
            say(preset.id, { error: problemOf(e) });
        } finally {
            mark(preset.id, false);
        }
    };

    /** Take a ready text into the editor: change it and save as one's own. */
    const toEditor = (title: string, text: string): void => {
        setDraft(text);
        setEdited(true);
        setBasis(title);
        editor.current?.focus();
    };

    /** Save one's own text; an empty one returns to the standard. */
    const save = async () => {
        if (!isAdmin) return;
        setNotes({});
        mark('custom', true);
        try {
            accepted(await api.setPersonaText(draft.trim()));
            say('custom', { notice: draft.trim() ? tr.characters.spokenYours : tr.characters.returnedToStandard });
        } catch (e) {
            say('custom', { error: problemOf(e) });
        } finally {
            mark('custom', false);
        }
    };

    if (!info) return <SkeletonRows rows={3} label={tr.characters.readingPersona} />;

    return (
        <>
            <Section title={tr.characters.manner} aside={tr.characters.appliesNext}>
                <div class="k-group">
                    {info.presets.map((preset) => {
                        const speaking = info.activePreset === preset.id;
                        return (
                            <div key={preset.id} class="k-set-char-item">
                                <Row
                                    title={preset.title}
                                    sub={preset.description}
                                    value={speaking ? <State tone="ok">{tr.characters.speaks}</State> : undefined}
                                    end={
                                        !speaking && isAdmin ? (
                                            <>
                                                <Button size="sm" busy={busy[preset.id]} onClick={() => void apply(preset)}>
                                                    {tr.characters.apply}
                                                </Button>
                                                <Button
                                                    size="sm"
                                                    kind="ghost"
                                                    disabled={busy[preset.id]}
                                                    onClick={() => toEditor(preset.title, preset.text)}
                                                >
                                                    {tr.characters.edit}
                                                </Button>
                                            </>
                                        ) : undefined
                                    }
                                />
                                {notes[preset.id] && (
                                    <div class="k-set-char-item-note">
                                        <NoteLine note={notes[preset.id]} />
                                    </div>
                                )}
                            </div>
                        );
                    })}
                </div>
            </Section>
            {isAdmin ? (
                <Section
                    title={tr.characters.ownCharacter}
                    aside={info.activePreset === null ? <State tone="ok">{tr.characters.speaks}</State> : undefined}
                >
                    <p class="k-sub">{byMode(tr.characters.ownDescriptionStation, tr.characters.ownDescriptionDevice)}</p>
                    <PersonaEditor
                        editorRef={editor}
                        draft={draft}
                        onDraft={(text) => {
                            setDraft(text);
                            setEdited(true);
                            setBasis('');
                        }}
                        basis={basis}
                        busy={busy['custom']}
                        onSave={() => void save()}
                    />
                    <NoteLine note={notes['custom']} />
                </Section>
            ) : (
                <p class="k-small">{tr.characters.adminChangesCharacter}</p>
            )}
        </>
    );
}
