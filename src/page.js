// Added by the app to every page: what a web page does not do by itself to feel at home in an app.

// iPhones have no navigator.vibrate. The app gives the phone's own light tap instead, and for a
// pattern the one that says "done".
Navigator.prototype.vibrate = (pattern) => {
  webkit.messageHandlers.haptic.postMessage(Array.isArray(pattern));
  return true;
};

addEventListener('DOMContentLoaded', () => {
  // Put before the page's own style, which therefore wins. Links and buttons are no text to select, and
  // a held link does nothing. A picture can be held to save it, in a link too (`picture_menu`).
  const style = document.createElement('style');
  style.textContent = `
    html { -webkit-tap-highlight-color: transparent; }
    a { -webkit-touch-callout: none; }
    a img { -webkit-touch-callout: default; }
    a, button, summary, label, [role=button], [role=tab], [role=menuitem], [role=switch] {
      -webkit-user-select: none; user-select: none; }`;

  const viewport = document.querySelector('meta[name=viewport]');
  if (viewport) {
    // The page keeps its size: when pinched, when tapped twice, and when a small field is tapped.
    viewport.content += ', maximum-scale=1, user-scalable=no';
    // A page that knows nothing of the clock and the home bar starts below and ends above them.
    if (!/viewport-fit/.test(viewport.content)) {
      viewport.content += ', viewport-fit=cover';
      style.textContent += `
    body { padding: env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left); }`;
    }
  }
  document.head.prepend(style);

  // iOS tells the first page only after its first frame how much room the clock takes, or the camera
  // when the phone is held sideways. The app shows the page when it has settled, so that nobody sees it jump.
  const probe = document.createElement('div');
  probe.style.cssText = 'position: fixed; visibility: hidden; padding: env(safe-area-inset-top) 0 0 env(safe-area-inset-left)';
  document.documentElement.append(probe);
  const look = (tries) => requestAnimationFrame(() => {
    if (tries && !probe.offsetWidth && !probe.offsetHeight) return look(tries - 1);
    probe.remove();
    webkit.messageHandlers.ready.postMessage(0);
  });
  look(30);
});
