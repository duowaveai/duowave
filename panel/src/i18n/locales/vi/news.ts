// Vietnamese: a draft by scripts/i18n/draft-panel.mjs from en/news.ts (a person who checked it writes «// checked» here).
import type { PartialTranslation } from '../../types';
import type ru from '../ru/news';

const vi: PartialTranslation<typeof ru> = {
    opmlTitleSpeaker: 'Tin tức của Loa',
    opmlTitleOwn: 'Tin tức của DuoWave',
    noNewFeeds: 'Không có nguồn tin mới nào trong tệp.',
    title: 'Tin tức',
    checkBusy: 'Đang mở các nguồn tin…',
    check: 'Kiểm tra nguồn tin',
    aboutSpeaker:
        'Nói “Có gì mới?”, Loa sẽ đọc tiêu đề của các nguồn tin này rồi Mô hình tóm tắt lại. “Tin thể thao” và các chủ đề khác của danh mục lấy nguồn tin theo chủ đề của chúng. Nếu không có nguồn tin, Loa tự kể tin tức.',
    aboutOwn:
        'Nói “Có gì mới?”, DuoWave sẽ đọc tiêu đề của các nguồn tin này rồi Mô hình tóm tắt lại. “Tin thể thao” và các chủ đề khác của danh mục lấy nguồn tin theo chủ đề của chúng. Nếu không có nguồn tin thì không có tin tức.',
    yourFeeds: 'Nguồn tin của bạn',
    yourFeedsAside: (on: number, all: number) => `đang bật ${on} trên ${all}`,
    noFeeds: 'Chưa có nguồn nào: thêm từ danh mục bên dưới, hoặc thêm nguồn của bạn theo địa chỉ.',
    feedLabel: (name: string) => `Nguồn tin ${name}`,
    remove: 'Gỡ bỏ',
    catalog: 'Danh mục',
    topics: 'Chủ đề trong danh mục',
    readingCatalog: 'Đang đọc danh mục…',
    added: 'Đã thêm',
    add: 'Thêm',
    catalogNote: 'Danh mục được dựng từ các danh sách mở (awesome-rss-feeds, Wikidata) và nguồn tin của chính các trang báo. Mỗi nguồn tin đều đã được kiểm tra từ nhà.',
    ownFeed: 'Nguồn tin của bạn',
    addressLabel: 'Địa chỉ nguồn tin RSS hoặc Atom',
    addressPlaceholder: 'Địa chỉ RSS hoặc Atom: https://…',
    look: 'Xem trước',
    headlines: (count: number, first: string) => `Hiện có ${count} tiêu đề. Các tiêu đề đầu: ${first}`,
    topicLabel: 'Chủ đề nguồn tin',
    noTopic: 'Không có chủ đề',
    alreadyHave: 'Đã có sẵn',
    opmlTitle: 'Từ trình đọc khác',
    opmlNote: 'Chuyển nguồn tin từ trình đọc khác bằng tệp OPML, hoặc lưu nguồn tin của bạn cho trình đọc đó.',
    opmlReading: 'Đang đọc…',
    opmlImport: 'Mở tệp OPML',
    opmlExport: 'Lưu tệp OPML',
};

export default vi;
