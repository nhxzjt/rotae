const RANGE = 3;

export function pageList(pages) {
  const all = [...new Set(pages)].sort((a, b) => a - b);
  const out = [];
  for (let i = 0; i < all.length; ) {
    let k = i;
    while (all[k + 1] === all[k] + 1) k++;
    if (k - i + 1 >= RANGE) out.push(`${all[i]}–${all[k]}`);
    else out.push(...all.slice(i, k + 1).map(String));
    i = k + 1;
  }
  return out.join(', ');
}

export const countOf = (group) => group.places.reduce((n, p) => n + p.rects.length, 0);
export const pagesOf = (group) => pageList(group.places.map((p) => p.page + 1));

export function wordList(words, most = 12) {
  const more = words.length - most;
  return { shown: words.slice(0, most).join(', '), more: more > 0 ? `and ${more} more word${more === 1 ? '' : 's'}` : '' };
}

export function summaryOf(found) {
  const n = found.groups.reduce((s, g) => s + countOf(g), 0);
  if (n) return n === 1 ? 'Found at 1 other place without an area.' : `Found at ${n} other places without an area.`;
  if (!found.words.length) return 'No text lies under the areas, so there was no word to look for.';
  return found.read < found.pages ? 'Nothing found on the pages that were looked at.' : 'Found at no other place.';
}

export function warningsOf(found) {
  const out = [];
  if (found.more) out.push(`The list stops here: ${found.read} of ${found.pages} pages were looked at. Cover these places and the search goes on.`);
  else if (found.read < found.pages) out.push(`The search took too long and stopped: ${found.read} of ${found.pages} pages were looked at. Look at the others yourself.`);
  if (found.unread.length) out.push(`No text that can be read on page(s) ${pageList(found.unread)}, a scan for example. Look there yourself.`);
  if (found.in_name) out.push('The name of the file holds a covered word, and the copy keeps that name. Rename the copy before you pass it on.');
  return out;
}

export const SAME_PICTURE = 'A picture is usually recognised on another page when it is the same one or a smaller copy of it, a drawing when it is repeated unchanged. Turned, mirrored, cropped or changed in colour it may be missed: look at the other pages before you pass the copy on.';
