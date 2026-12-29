/**
 * An `@font-face` rule with full addresses. The built app's stylesheets name their fonts relative to
 * themselves ("./roboto.woff2"), and the rule's text loses which stylesheet it came from: taken from
 * the page's address instead, no font was found and the PDF was printed in other letters.
 */
export function absoluteFontUrls(rule: string, sheetUrl: string): string {
  if (!/^\s*@font-face/i.test(rule)) return rule;
  return rule.replace(/url\((["']?)([^"')]+)\1\)/g, (all, _q, url) =>
    url.startsWith("data:") ? all : `url("${new URL(url, sheetUrl).href}")`
  );
}
