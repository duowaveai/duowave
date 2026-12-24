// The window that asks for a name.

import { useState } from 'preact/hooks';

import { problemOf } from '../api';
import { tr } from '../i18n';
import { Button, Field, Input, Toggle } from '../kit/parts';
import { Sheet } from './sheet';

/** A small window for one line of words: a project's name, a task's, a result's. The field, «Отмена» and the dark button. */
export function NameSheet({
    title,
    ok,
    initial = '',
    label,
    placeholder,
    blank,
    max = blank ? 200 : 60,
    shared: sharing,
    onName,
    onClose,
}: {
    title: string;
    ok: string;
    initial?: string;
    label?: string;
    placeholder?: string;
    /** An empty field is an answer too: it clears the line under the title or the work folder. */
    blank?: boolean;
    /** The longest name, characters. */
    max?: number;
    /** «Общий проект» under the name (§10): only in a home of several people. */
    shared?: { label: string; hint: string };
    onName: (name: string, shared: boolean) => Promise<void>;
    onClose: () => void;
}) {
    const t = tr.chat;
    const [name, setName] = useState(initial);
    const [isShared, setShared] = useState(false);
    const [busy, setBusy] = useState(false);
    const [problem, setProblem] = useState<string | null>(null);
    const submit = () => {
        const value = name.trim();
        if (!value && !blank) return;
        setBusy(true);
        setProblem(null);
        onName(value, isShared)
            .catch((error) => setProblem(problemOf(error)))
            .finally(() => setBusy(false));
    };
    return (
        <Sheet
            title={title}
            shape="dialog"
            onClose={onClose}
            footer={
                <>
                    <Button onClick={onClose}>{t.cancel}</Button>
                    <Button kind="dark" busy={busy} disabled={!blank && !name.trim()} onClick={submit}>
                        {ok}
                    </Button>
                </>
            }
        >
            <form
                onSubmit={(event) => {
                    event.preventDefault();
                    submit();
                }}
            >
                <Field label={label ?? t.projectName} error={problem}>
                    {(id) => (
                        <Input
                            id={id}
                            // The window puts the focus here (ui/sheet.tsx `useDialogFocus`): Preact does not apply
                            // autoFocus to a field that appears later (known from own-agent-v1).
                            data-autofocus
                            value={name}
                            maxLength={max}
                            placeholder={placeholder ?? t.namePlaceholder}
                            aria-invalid={problem ? true : undefined}
                            onInput={(event) => setName((event.target as HTMLInputElement).value)}
                        />
                    )}
                </Field>
                {sharing && (
                    <div class="k-board-rule">
                        <span class="k-board-rule-words">
                            {sharing.label}
                            <span class="k-small">{sharing.hint}</span>
                        </span>
                        <Toggle checked={isShared} label={sharing.label} onChange={setShared} />
                    </div>
                )}
            </form>
        </Sheet>
    );
}
