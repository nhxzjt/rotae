import assert from 'node:assert/strict';
import { test } from 'node:test';
import { golden, memoryStorage } from './golden.mjs';

// just enough of a DOM for setLanguage(); the live translation of pages is covered by the UI tests
globalThis.document = { documentElement: {}, body: { querySelectorAll: () => [] }, createTreeWalker: () => ({ nextNode: () => null }) };
globalThis.NodeFilter = { SHOW_TEXT: 4 };
globalThis.MutationObserver = class { observe() {} };
globalThis.localStorage = memoryStorage();
Object.defineProperty(globalThis, 'navigator', { value: { language: 'en-US' }, configurable: true });

const { t, setLanguage } = await import('../../src/i18n.js');
const { menuFor, flatActions, SAMPLES } = await import('../../src/menu.js');

test('English leaves text alone', () => {
  setLanguage('en');
  assert.equal(t('Convert'), 'Convert');
  assert.equal(t(''), '');
});

test('Vietnamese: rules, ellipsis, breadcrumbs and "$" in names', () => {
  setLanguage('vi');
  assert.equal(t('Version 1.2.0'), 'Phiên bản 1.2.0');
  assert.equal(t('Page 3'), 'Trang 3');
  assert.equal(t('12 items'), '12 mục');
  assert.equal(t('Installing ffmpeg…'), 'Đang cài ffmpeg…');
  assert.equal(t('a $& b'), 'a $& b');
  setLanguage('en');
});

test('Vietnamese: what became of a covered PDF, line by line', () => {
  setLanguage('vi');
  const said = [
    'Page(s) 1, 3 became a picture: there is a box on it',
    'Page(s) 2 became a picture: it shares something with a covered page that lies under a box',
    'The words on a page that is a picture cannot be searched or copied any more',
    'A black bar is as wide as what it covers, so the space it takes shows; "Cover whole lines" hides that too',
    'The password against printing or copying is not in the copy',
    'Page(s) 1: the links are gone, because the page is a picture',
    'Not in the copy: the outline (bookmarks); the document information (title, author, dates)',
  ];
  assert.deepEqual(t(said.join('\n')).split('\n'), [
    'Trang 1, 3 đã thành ảnh: trang này có vùng che',
    'Trang 2 đã thành ảnh: trang này dùng chung với trang bị che một phần nằm dưới vùng che',
    'Chữ trên trang đã thành ảnh không tìm kiếm hay sao chép được nữa',
    'Dải đen rộng bằng phần nó che nên vẫn thấy khoảng trống đó; "Che cả dòng" giấu luôn điều này',
    'Mật khẩu chặn in hoặc sao chép không còn trong bản sao',
    'Trang 1: không còn liên kết vì trang đã thành ảnh',
    'Không có trong bản sao: dấu trang; thông tin tài liệu (tiêu đề, tác giả, ngày)',
  ]);
  setLanguage('en');
});

test('Vietnamese labels of every wheel action stay translated', () => {
  setLanguage('vi');
  const labels = new Set();
  for (const p of Object.values(SAMPLES)) for (const it of flatActions(menuFor(p).all)) labels.add(it.name);
  golden('vi-wheel', Object.fromEntries([...labels].sort().map((l) => [l, t(l)])));
  setLanguage('en');
});

test('"system" follows the computer language', () => {
  Object.defineProperty(globalThis, 'navigator', { value: { language: 'vi-VN' }, configurable: true });
  setLanguage('system');
  assert.equal(t('Page 2'), 'Trang 2');
  Object.defineProperty(globalThis, 'navigator', { value: { language: 'en-US' }, configurable: true });
  setLanguage('system');
  assert.equal(t('Page 2'), 'Page 2');
});
