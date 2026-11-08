// Synthetic DOM contracts: no network or real account. Assertions exercise fail-closed adapters.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

function execute(file, document, args = [], extra = {}) {
  return vm.runInNewContext('(function(){' + fs.readFileSync(file, 'utf8') + '}).apply(null, args)', {
    document, args, URL, URLSearchParams, location: {href: 'https://www.facebook.com/groups/111'}, ...extra
  });
}

function composerFixture({ambiguous = false, draft = '', buttons = 1} = {}) {
  let sent = 0;
  let insertions = 0;
  const button = {getClientRects: () => [1], getAttribute: k => k === 'aria-label' ? 'Press enter to send' : null, click: () => sent++};
  const composer = {innerText: draft, getClientRects: () => [1], focus: () => {}, closest: () => ({querySelectorAll: () => Array(buttons).fill(button)})};
  const document = {
    querySelector: () => ({querySelectorAll: () => Array(ambiguous ? 2 : 1).fill(composer)}),
    execCommand: (operation, ui, message) => { assert.equal(operation, 'insertText'); composer.innerText = message; insertions++; return true; }
  };
  return {document, composer, sent: () => sent, insertions: () => insertions};
}

const message = 'Hello\nAvailable pa?\nSalamat!';
const fixture = composerFixture();
assert.equal(execute('src/browser/composer.js', fixture.document, ['prepare', message]).ok, true);
assert.equal(fixture.sent(), 0);
assert.equal(fixture.insertions(), 1);
assert.equal(fixture.composer.innerText, message);
assert.equal(execute('src/browser/composer.js', fixture.document, ['submit', message]).ok, true);
assert.equal(fixture.sent(), 1);
assert.equal(execute('src/browser/composer.js', fixture.document, ['submit', message.replace(/\n/g, ' ')]).ok, false);
assert.equal(fixture.sent(), 1);
assert.equal(execute('src/browser/composer.js', fixture.document, ['submit', 'Changed payload']).ok, false);
assert.equal(fixture.sent(), 1);
for (const config of [{ambiguous: true}, {draft: 'existing draft'}, {buttons: 2}]) {
  const blocked = composerFixture(config);
  assert.equal(execute('src/browser/composer.js', blocked.document, ['prepare', message]).ok, false);
  assert.equal(blocked.sent(), 0);
}
assert.equal(execute('src/browser/composer.js', {querySelector: () => null}, ['prepare', message]).ok, false);
const outgoingDocument = labels => ({querySelector: () => ({querySelectorAll: () => [{querySelectorAll: () => labels.map(label => ({getAttribute: () => label}))}]})});
assert.equal(execute('src/browser/outgoing.js', outgoingDocument(['Enter, Message sent now by Someone: Hello']), ['Hello']), 0);
assert.equal(execute('src/browser/outgoing.js', outgoingDocument(['Enter, Message sent now by You: Hello']), ['Hello']), 1);
assert.equal(execute('src/browser/outgoing.js', outgoingDocument(['Enter, Message sent now by You: Hello again']), ['Hello']), 0);
assert.equal(execute('src/browser/posts.js', {querySelector: () => null}).length, 0);

const article = (href, text) => ({getClientRects: () => [1], innerText: 'changing age 2h', querySelectorAll: selector => selector === 'a[href]' ? [{getAttribute: () => href}] : [{getClientRects: () => [1], innerText: text}]});
const posts = execute('src/browser/posts.js', {querySelector: () => ({querySelectorAll: () => [
  article('/groups/111/posts/222/', 'Location: Eastwood'),
  article('https://evil.test/groups/111/posts/222', 'external'),
  article('#', 'not a post')
]})});
assert.equal(posts.length, 1);
assert.equal(posts[0].posted_at, null);
assert.equal(posts[0].text, 'Location: Eastwood');
const ambiguousPost = article('/groups/111/posts/222', 'ambiguous');
const originalQuery = ambiguousPost.querySelectorAll;
ambiguousPost.querySelectorAll = selector => selector === 'a[href]' ? [
  {getAttribute: () => '/groups/111/posts/222'},
  {getAttribute: () => '/groups/111/posts/333'}
] : originalQuery(selector);
assert.equal(execute('src/browser/posts.js', {querySelector: () => ({querySelectorAll: () => [ambiguousPost]})}).length, 0);
console.log('Workflow DOM contracts passed: multiline single insertion, scoped send, ambiguous UI, outgoing evidence, post identity.');
