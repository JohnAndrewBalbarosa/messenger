// This adapter never types Enter for multiline text. All content is an argument, never executable code.
const [operation, message] = arguments;
if (!['prepare', 'submit'].includes(operation)) return {ok: false};
const visible = e => e.getClientRects().length > 0;
const main = document.querySelector('[role="main"]');
if (!main) return {ok: false};
const composers = Array.from(main.querySelectorAll('[role="textbox"][contenteditable="true"]')).filter(visible);
if (composers.length !== 1) return {ok: false};
const composer = composers[0];
const normalize = value => value.replace(/\r\n/g, '\n');
if (operation === 'prepare') {
  if ((composer.innerText || '').trim()) return {ok: false}; // Never overwrite another draft.
  composer.focus();
  if (!document.execCommand('insertText', false, message)) return {ok: false};
}
const exact = normalize(composer.innerText || '') === normalize(message);
if (!exact) return {ok: false};
const region = composer.closest('[role="region"]');
if (!region) return {ok: false};
const buttons = Array.from(region.querySelectorAll('[role="button"],button')).filter(e =>
  visible(e) && e.getAttribute('aria-disabled') !== 'true' && !e.disabled &&
  /^(Press enter to send|Send|Send message)$/i.test(e.getAttribute('aria-label') || ''));
if (buttons.length !== 1) return {ok: false};
if (operation === 'submit') buttons[0].click();
return {ok: true};
