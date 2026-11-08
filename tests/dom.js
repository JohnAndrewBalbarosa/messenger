// Synthetic DOM contracts; no browser account, network, or private content.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

function execute(file, document, extra = {}) {
  return vm.runInNewContext('(function(){' + fs.readFileSync(file, 'utf8') + '})()', {
    document, URL, ...extra
  });
}

function rowsDocument(role, count = 1) {
  const row = text => ({innerText: text, getClientRects: () => [1]});
  const container = {
    getAttribute: () => role,
    querySelectorAll: selector => selector === (role === 'log' ? '[role="article"]' : '[role="row"]')
      ? [row(' task one '), row('x'.repeat(9000))] : []
  };
  return {querySelector: () => ({querySelectorAll: () => Array(count).fill(container)})};
}

for (const role of ['grid', 'log']) {
  const rows = execute('src/read_rows.js', rowsDocument(role));
  assert.equal(rows.length, 2);
  assert.equal(rows[0], 'task one');
  assert.equal(rows[1].length, 8000);
}
assert.equal(execute('src/read_rows.js', rowsDocument('log', 2)).length, 0);
assert.equal(execute('src/read_rows.js', {querySelector: () => null}).length, 0);

function link(raw, text) {
  return {
    href: new URL(raw, 'https://www.facebook.com/messages/t/STALE').href,
    innerText: text,
    getAttribute: attr => attr === 'href' ? raw : null,
    getClientRects: () => [1]
  };
}
const links = execute('src/browser/links.js', {querySelectorAll: () => [
  link('#', 'Must never map to STALE'),
  link('https://evil.test/messages/t/1', 'external'),
  link('/messages/t/123/', 'correct'),
  link('https://www.messenger.com/t/456', 'also correct')
]});
assert.equal(links.length, 2);
assert.equal(links[0].url, 'https://www.facebook.com/messages/t/123');
assert.equal(links[1].url, 'https://www.facebook.com/messages/t/456');
assert.equal(execute('src/browser/scroll.js', {querySelector: () => null}), false);
const nestedScroller = {scrollTop: 1000, scrollHeight: 2000, clientHeight: 400};
const log = {querySelectorAll: () => [nestedScroller]};
const main = {querySelectorAll: () => [log]};
assert.equal(execute('src/browser/scroll.js', {querySelector: () => main}, {
  getComputedStyle: () => ({overflowY: 'auto'})
}), true);
assert.equal(nestedScroller.scrollTop, 680);
console.log('DOM contracts passed: grid/log, bounds, ambiguity, hash-link rejection, URLs, missing scroll container.');
