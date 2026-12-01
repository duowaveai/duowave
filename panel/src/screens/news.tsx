import { useEffect, useState } from 'preact/hooks';

import { ConnectorSettings, FeedPreview, NewsCatalog, NewsFeedEntry, api, problemOf } from '../api';
import { tr } from '../i18n';
import { Button, Chip, ChipButton, Chips, Input, Note, Row, Select, StatusDot, Toggle } from '../kit/parts';
import { BrandMark } from '../ui/brand';
import { CheckLine, EnvNote } from '../ui/fields';
import { Sheet, SkeletonRows, WinSection } from '../ui/sheet';
import { byMode } from '../words';
import '../kit/areas/windows.css';

/** Ленты в том виде, что ждёт шлюз: адрес, имя, тема и включена ли. */
const asInput = (feeds: NewsFeedEntry[]) => feeds.map(({ url, title, topic, enabled }) => ({ url, title, topic, enabled }));

const hostOf = (url: string): string => {
    try {
        return new URL(url).host;
    } catch {
        return url;
    }
};

const sameFeed = (a: string, b: string): boolean => {
    const plain = (url: string) => url.trim().replace(/^[a-z]+:\/\//i, '').replace(/\/+$/, '').toLowerCase();
    return plain(a) === plain(b);
};

/** Ленты из OPML любой читалки: адрес и имя каждой. */
function opmlFeeds(text: string): Array<{ url: string; title?: string }> {
    const doc = new DOMParser().parseFromString(text, 'text/xml');
    return Array.from(doc.querySelectorAll('outline[xmlUrl]')).map((outline) => ({
        url: outline.getAttribute('xmlUrl') ?? '',
        title: outline.getAttribute('title') ?? outline.getAttribute('text') ?? undefined,
    }));
}

function opmlOf(feeds: NewsFeedEntry[]): string {
    const escape = (text: string) => text.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
    const outlines = feeds
        .map((feed) => {
            const title = escape(feed.title ?? hostOf(feed.url));
            return `    <outline type="rss" text="${title}" title="${title}" xmlUrl="${escape(feed.url)}"/>`;
        })
        .join('\n');
    return `<?xml version="1.0" encoding="UTF-8"?>\n<opml version="2.0">\n  <head><title>${byMode(tr.news.opmlTitleSpeaker, tr.news.opmlTitleOwn)}</title></head>\n  <body>\n${outlines}\n  </body>\n</opml>\n`;
}

/**
 * «Новости»: ленты, из которых колонка читает заголовки. Каталог по темам (проверенные ленты), своя лента по адресу
 * (сначала видно, что в ней), OPML туда и обратно. Каждое изменение применяется сразу; «Проверить» открывает все.
 */
export function NewsSheet({ onClose, onChanged }: { onClose: () => void; onChanged: () => void }) {
    const [view, setView] = useState<ConnectorSettings | null>(null);
    const [catalog, setCatalog] = useState<NewsCatalog | null>(null);
    const [topic, setTopic] = useState('main');
    const [address, setAddress] = useState('');
    const [preview, setPreview] = useState<FeedPreview | null>(null);
    const [previewTopic, setPreviewTopic] = useState('');
    const [busy, setBusy] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);

    useEffect(() => {
        api.connectorSettings('news')
            .then(setView)
            .catch((e) => setError(problemOf(e)));
        api.newsCatalog()
            .then(setCatalog)
            .catch(() => setCatalog({ topics: [], feeds: [] }));
    }, []);

    const feeds: NewsFeedEntry[] = Array.isArray(view?.values.feeds) ? (view!.values.feeds as NewsFeedEntry[]) : [];
    const topicTitle = (id?: string) => catalog?.topics.find((entry) => entry.id === id)?.title;
    const itemOf = (url: string) => view?.check?.items?.find((item) => item.key === url);

    const act = async (key: string, work: () => Promise<ConnectorSettings | void>) => {
        setBusy(key);
        setError(null);
        try {
            const fresh = await work();
            if (fresh) {
                setView(fresh);
                onChanged();
            }
        } catch (e) {
            setError(problemOf(e));
        } finally {
            setBusy(null);
        }
    };
    const save = (key: string, next: NewsFeedEntry[]) => void act(key, () => api.updateConnector('news', { feeds: asInput(next) }));
    const has = (url: string) => feeds.some((feed) => sameFeed(feed.url, url));

    const look = () =>
        void act('look', async () => {
            setPreview(null);
            const found = await api.previewFeed(address.trim());
            setPreview(found);
            const known = catalog?.feeds.find((feed) => sameFeed(feed.url, found.url));
            setPreviewTopic(known?.topic ?? '');
        });

    const importOpml = async (file: File) => {
        const found = opmlFeeds(await file.text()).filter((feed) => feed.url && !has(feed.url));
        if (!found.length) {
            setError(tr.news.noNewFeeds);
            return;
        }
        await act('opml', () =>
            api.updateConnector('news', {
                feeds: [...asInput(feeds), ...found.map((feed) => ({ url: feed.url, title: feed.title, enabled: true }))],
            }),
        );
    };

    const exportOpml = () => {
        const blob = new Blob([opmlOf(feeds)], { type: 'text/x-opml' });
        const link = document.createElement('a');
        link.href = URL.createObjectURL(blob);
        link.download = 'news.opml';
        link.click();
        setTimeout(() => URL.revokeObjectURL(link.href), 1000);
    };

    const shown = catalog?.feeds.filter((feed) => feed.topic === topic) ?? [];
    // The kit's window (docs/plans/one-interface.md, stage 9): sections with grey captions, framed rows with a switch on
    // the right, topic chips, the field with the dark ring on focus. Each change applies at once; «Проверить» is the one
    // dark button at the bottom.
    return (
        <Sheet
            title={tr.news.title}
            about={view?.status.detail || undefined}
            icon={<BrandMark id="rss" size={20} />}
            onClose={onClose}
            footer={
                <>
                    <span class="k-win-grow" />
                    <Button kind="dark" disabled={busy !== null || feeds.length === 0} busy={busy === 'check'} onClick={() => void act('check', () => api.checkConnector('news'))}>
                        {busy === 'check' ? tr.news.checkBusy : tr.news.check}
                    </Button>
                </>
            }
        >
            <p class="k-lead">{byMode(tr.news.aboutSpeaker, tr.news.aboutOwn)}</p>
            {view && <EnvNote fromEnv={view.fromEnv} envLeft={view.envLeft} />}
            <CheckLine check={view?.check} />

            <WinSection title={tr.news.yourFeeds} aside={feeds.length ? tr.news.yourFeedsAside(feeds.filter((feed) => feed.enabled).length, feeds.length) : undefined}>
                {!view ? (
                    <SkeletonRows rows={2} />
                ) : (
                    <div class="k-group">
                        {!feeds.length && <Row compact title={tr.news.noFeeds} />}
                        {feeds.map((feed) => {
                            const item = itemOf(feed.url);
                            const name = feed.title ?? hostOf(feed.url);
                            return (
                                <Row
                                    key={feed.url}
                                    title={name}
                                    sub={
                                        <>
                                            {[topicTitle(feed.topic), hostOf(feed.url)].filter(Boolean).join(' · ')}
                                            {item && (
                                                <span class={`k-win-x-line${item.ok ? '' : ' is-error'}`}>
                                                    <StatusDot tone={item.ok ? 'ok' : 'danger'} />
                                                    {item.text}
                                                </span>
                                            )}
                                        </>
                                    }
                                    end={
                                        <>
                                            <Button kind="ghost" size="sm" disabled={busy !== null} onClick={() => save(`off:${feed.url}`, feeds.filter((other) => other.url !== feed.url))}>
                                                {tr.news.remove}
                                            </Button>
                                            <Toggle
                                                checked={feed.enabled}
                                                label={tr.news.feedLabel(name)}
                                                disabled={busy !== null}
                                                onChange={(on) => save(`on:${feed.url}`, feeds.map((other) => (other.url === feed.url ? { ...other, enabled: on } : other)))}
                                            />
                                        </>
                                    }
                                />
                            );
                        })}
                    </div>
                )}
            </WinSection>

            <WinSection title={tr.news.catalog}>
                {!catalog ? (
                    <SkeletonRows rows={3} label={tr.news.readingCatalog} />
                ) : (
                    <>
                        <Chips label={tr.news.topics}>
                            {catalog.topics.map((entry) => (
                                <ChipButton key={entry.id} filter selected={entry.id === topic} onClick={() => setTopic(entry.id)}>
                                    {entry.title}
                                </ChipButton>
                            ))}
                        </Chips>
                        {shown.length > 0 && (
                            <div class="k-group">
                                {shown.map((feed) => (
                                    <Row
                                        key={feed.id}
                                        title={feed.title}
                                        sub={feed.site}
                                        end={
                                            has(feed.url) ? (
                                                <Chip tone="ok">{tr.news.added}</Chip>
                                            ) : (
                                                <Button
                                                    disabled={busy !== null && busy !== `add:${feed.id}`}
                                                    busy={busy === `add:${feed.id}`}
                                                    onClick={() => save(`add:${feed.id}`, [...feeds, { url: feed.url, title: feed.title, topic: feed.topic, catalog: feed.id, enabled: true }])}
                                                >
                                                    {tr.news.add}
                                                </Button>
                                            )
                                        }
                                    />
                                ))}
                            </div>
                        )}
                    </>
                )}
                <p class="k-small">{tr.news.catalogNote}</p>
            </WinSection>

            <WinSection title={tr.news.ownFeed}>
                <form
                    class="k-win-x-form"
                    onSubmit={(e) => {
                        e.preventDefault();
                        if (address.trim()) look();
                    }}
                >
                    <Input
                        class="k-win-x-grow"
                        type="url"
                        inputMode="url"
                        autocomplete="off"
                        aria-label={tr.news.addressLabel}
                        placeholder={tr.news.addressPlaceholder}
                        value={address}
                        onInput={(e) => {
                            setAddress((e.target as HTMLInputElement).value);
                            setPreview(null);
                        }}
                    />
                    <Button type="submit" disabled={!address.trim() || (busy !== null && busy !== 'look')} busy={busy === 'look'}>
                        {tr.news.look}
                    </Button>
                </form>
                {preview && (
                    <div class="k-group">
                        <div class="k-win-x-stack">
                            <div class="k-row-main">
                                <span class="k-row-t">{preview.title ?? hostOf(preview.url)}</span>
                                <span class="k-row-s">{tr.news.headlines(preview.count, preview.headlines.slice(0, 3).join(' · '))}</span>
                            </div>
                            <div class="k-win-x-form">
                                <Select class="k-win-x-grow" aria-label={tr.news.topicLabel} value={previewTopic} onChange={(e) => setPreviewTopic((e.target as HTMLSelectElement).value)}>
                                    <option value="">{tr.news.noTopic}</option>
                                    {catalog?.topics.map((entry) => (
                                        <option key={entry.id} value={entry.id}>
                                            {entry.title}
                                        </option>
                                    ))}
                                </Select>
                                <Button
                                    disabled={has(preview.url) || busy !== null}
                                    onClick={() => {
                                        save('own', [...feeds, { url: preview.url, title: preview.title, topic: previewTopic || undefined, enabled: true }]);
                                        setPreview(null);
                                        setAddress('');
                                    }}
                                >
                                    {has(preview.url) ? tr.news.alreadyHave : tr.news.add}
                                </Button>
                            </div>
                        </div>
                    </div>
                )}
            </WinSection>

            <WinSection title={tr.news.opmlTitle} group>
                <div class="k-win-x-stack">
                    <span class="k-row-s">{tr.news.opmlNote}</span>
                    <div class="k-win-x-actions">
                        <label class="k-btn k-win-x-filebtn" aria-busy={busy === 'opml' || undefined}>
                            {busy === 'opml' && <span class="k-spinner" aria-hidden="true" />}
                            {busy === 'opml' ? tr.news.opmlReading : tr.news.opmlImport}
                            <input
                                type="file"
                                accept=".opml,.xml,text/xml,text/x-opml"
                                class="k-win-x-file"
                                onChange={(e) => {
                                    const file = (e.target as HTMLInputElement).files?.[0];
                                    if (file) void importOpml(file);
                                    (e.target as HTMLInputElement).value = '';
                                }}
                            />
                        </label>
                        <Button disabled={!feeds.length} onClick={exportOpml}>
                            {tr.news.opmlExport}
                        </Button>
                    </div>
                </div>
            </WinSection>

            {error && (
                <Note tone="danger">
                    <span role="alert">{error}</span>
                </Note>
            )}
        </Sheet>
    );
}
