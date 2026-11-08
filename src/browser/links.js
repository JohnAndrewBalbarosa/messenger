// Read visible anchors only; never invoke private APIs or collect the whole page.
return Array.from(document.querySelectorAll('a[href]'))
  .filter(a => a.getClientRects().length > 0)
  .filter(a => { const href = a.getAttribute('href') || ''; return href && !href.startsWith('#'); })
  .filter(a => {
    try {
      const u = new URL(a.href);
      return u.protocol === 'https:' &&
        /^(www\.)?(facebook\.com|messenger\.com)$/.test(u.hostname) &&
        /^\/(messages\/)?t\/[A-Za-z0-9_-]+\/?$/.test(u.pathname) &&
        !u.username && !u.password && !u.port;
    } catch { return false; }
  }).slice(0, 200)
  .map(a => {
    const u = new URL(a.href);
    const id = u.pathname.replace(/\/$/, '').split('/').pop();
    return {
      url: 'https://www.facebook.com/messages/t/' + id,
      context: (a.innerText || a.getAttribute('aria-label') || '').trim().slice(0, 1000)
    };
  });
