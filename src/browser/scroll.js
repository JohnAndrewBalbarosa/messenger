// Only scroll the unique conversation grid's nearest scrollable ancestor inside main.
const main = document.querySelector('[role="main"]');
if (!main) return false;
const grids = main.querySelectorAll('[role="grid"], [role="log"]');
if (grids.length !== 1) return false;
let node = grids[0];
const isScrollable = e => e.scrollHeight > e.clientHeight + 2 &&
  /auto|scroll/.test(getComputedStyle(e).overflowY);
// Current Messenger nests its virtualized scroller INSIDE the log.
const nested = Array.from(node.querySelectorAll('*')).filter(isScrollable);
if (nested.length > 1) return false;
if (nested.length === 1) {
  const before = nested[0].scrollTop;
  nested[0].scrollTop -= Math.max(300, nested[0].clientHeight * 0.8);
  return nested[0].scrollTop !== before;
}
while (node && main.contains(node)) {
  const overflow = getComputedStyle(node).overflowY;
  if (node.scrollHeight > node.clientHeight + 2 && /auto|scroll/.test(overflow)) {
    const before = node.scrollTop;
    node.scrollTop -= Math.max(300, node.clientHeight * 0.8);
    return node.scrollTop !== before;
  }
  if (node === main) break;
  node = node.parentElement;
}
return false;
