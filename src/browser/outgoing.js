const [message] = arguments;
const normalize = text => text.replace(/\s+/g, ' ').trim();
const main = document.querySelector('[role="main"]');
if (!main) return null;
const logs = main.querySelectorAll('[role="log"], [role="grid"]');
if (logs.length !== 1) return null;
return Array.from(logs[0].querySelectorAll('[aria-label]')).filter(e => {
  const label = e.getAttribute('aria-label') || '';
  const marker = 'by You: ';
  const at = label.indexOf(marker);
  return label.startsWith('Enter, Message sent ') && at >= 0 && normalize(label.slice(at + marker.length)) === normalize(message);
}).length;
