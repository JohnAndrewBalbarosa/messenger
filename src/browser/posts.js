// Bounded rendered evidence only; no hidden APIs, private endpoints, or composer access.
const visible = e => e.getClientRects().length > 0;
const main = document.querySelector('[role="main"]');
if (!main) return [];
const articles = Array.from(main.querySelectorAll('[role="article"]')).filter(visible).slice(0, 50);
const posts = [];
for (const article of articles) {
  const sources = Array.from(article.querySelectorAll('a[href]')).map(a => {
    try {
      const url = new URL(a.getAttribute('href'), location.href);
      if (url.protocol !== 'https:' || !['facebook.com', 'www.facebook.com'].includes(url.hostname)) return null;
      const exact = /^\/groups\/[^/]+\/(posts|permalink)\/[^/]+\/?$/.test(url.pathname)
        || /^\/[^/]+\/posts\/[^/]+\/?$/.test(url.pathname)
        || (['/story.php', '/permalink.php'].includes(url.pathname) && url.searchParams.has('story_fbid'));
      if (!exact || url.username || url.password || url.port) return null;
      url.hostname = 'www.facebook.com';
      url.hash = '';
      if (['/story.php', '/permalink.php'].includes(url.pathname)) {
        const stable = new URLSearchParams();
        for (const key of ['id', 'story_fbid']) {
          for (const value of url.searchParams.getAll(key)) stable.append(key, value);
        }
        url.pathname = '/story.php';
        url.search = stable.toString();
      } else {
        url.search = '';
        url.pathname = url.pathname.replace(/\/$/, '').replace('/permalink/', '/posts/');
      }
      return url.href;
    } catch { return null; }
  }).filter(Boolean);
  const uniqueSources = Array.from(new Set(sources));
  if (uniqueSources.length !== 1) continue; // Never guess identity for shared/ambiguous posts.
  // Exclude changing age/reaction UI from fingerprints; unsupported body markup fails closed.
  const bodies = Array.from(article.querySelectorAll('[data-ad-preview="message"], [data-ad-comet-preview="message"]')).filter(visible);
  if (bodies.length !== 1) continue;
  const text = (bodies[0].innerText || '').trim().slice(0, 16000);
  if (text) posts.push({source: uniqueSources[0], text, posted_at: null});
}
return posts;
