// Read DOM text only. No clicks, form submission, fetch, or page mutation.
const main = document.querySelector('[role="main"]');
if (!main) return [];
const containers = Array.from(main.querySelectorAll('[role="grid"], [role="log"]'));
// Both legacy grid/row and current log/article layouts; never include the sidebar/composer.
if (containers.length !== 1) return [];
const selector = containers[0].getAttribute('role') === 'log' ? '[role="article"]' : '[role="row"]';
return Array.from(containers[0].querySelectorAll(selector))
  .filter(row => row.getClientRects().length > 0)
  .slice(-100)
  .map(row => (row.innerText || '').trim().slice(0, 8000))
  .filter(Boolean);
