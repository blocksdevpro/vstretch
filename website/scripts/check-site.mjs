import { readFile, access } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { resolve, dirname, sep } from 'node:path';
import assert from 'node:assert/strict';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const repoRoot = resolve(root, '..');
const dist = resolve(root, 'out');
const read = (...path) => readFile(resolve(...path), 'utf8');
const exists = path => access(path).then(() => true, () => false);

const manifest = JSON.parse(await read(root, '.openai/hosting.json'));
const { dependencies } = JSON.parse(await read(root, 'package.json'));
assert.equal(manifest.static.directory, 'out', 'Hosting must use the Next.js export');
for (const dependency of ['next', 'react', 'react-dom']) assert.ok(dependencies[dependency], `Missing framework dependency: ${dependency}`);

const pages = {};
for (const name of ['index', 'download', 'changelog', 'privacy', '404']) pages[name] = await read(dist, `${name}.html`);
const { index: html, download: downloadHtml, changelog: changelogHtml, privacy: privacyHtml } = pages;

// What every page needs.
let checkedLinks = 0, checkedIds = 0;
const titles = new Set(), descriptions = new Set();
for (const [name, page] of Object.entries(pages)) {
  const at = message => `${name}.html: ${message}`;
  assert.match(page, /\/_next\/static\//, at('must include Next.js assets'));
  assert.match(page, /<html lang="en">/, at('must name its language'));
  assert.match(page, /name="viewport"/, at('must have a viewport'));
  assert.match(page, /rel="icon"/, at('must have a favicon'));
  assert.equal([...page.matchAll(/<h1\b/g)].length, 1, at('there must be one primary heading'));
  assert.equal([...page.matchAll(/<main\b/g)].length, 1, at('there must be one main landmark'));
  assert.match(page, /Not affiliated with Riot Games or Valve/, at('must say that it is unaffiliated'));
  assert.doesNotMatch(page, /vStretch|VStretch/, at('product naming must use vstretch'));
  assert.doesNotMatch(page, /nextjs-portal|data-nextjs-dialog|__nextjs_original-stack-frame/, at('must not include dev-tools overlays'));
  // Signing is in progress: calm wording, nothing that scares.
  assert.doesNotMatch(page, /Unsigned app/, at('unsigned label must not add fear'));
  assert.doesNotMatch(page, /Windows protected your PC/, at('warning must stay soft'));
  assert.doesNotMatch(page, /SmartScreen/, at('SmartScreen headline must stay soft'));

  const title = /<title>([^<]+)<\/title>/.exec(page)?.[1], description = /name="description" content="([^"]+)"/.exec(page)?.[1];
  assert.ok(title && !titles.has(title), at('needs a title of its own'));
  assert.ok(description && !descriptions.has(description), at('needs a description of its own'));
  titles.add(title); descriptions.add(description);
  if (name !== '404') {
    const path = name === 'index' ? '' : `/${name}`;
    assert.match(page, new RegExp(`rel="canonical" href="https://vstretch\\.blocksdev\\.pro${path}/?"`), at('must have its canonical address'));
    const image = /property="og:image" content="https:\/\/vstretch\.blocksdev\.pro\/([^"]+)"/.exec(page)?.[1];
    assert.ok(image && await exists(resolve(dist, image)), at('the picture for shared links must exist'));
  }

  const ids = [...page.matchAll(/\sid="([^"]+)"/g)].map(match => match[1]);
  assert.equal(ids.length, new Set(ids).size, at('HTML IDs must be unique'));
  checkedIds += ids.length;
  for (const [, reference] of page.matchAll(/\saria-(?:labelledby|describedby|controls)="([^"]+)"/g)) {
    for (const id of reference.split(' ')) assert.ok(ids.includes(id), at(`an aria reference points nowhere: ${id}`));
  }

  const addresses = [...page.matchAll(/\s(href|src)="([^"]+)"/g)].map(([, , value]) => value);
  for (const [, set] of page.matchAll(/\ssrcSet="([^"]+)"/gi)) addresses.push(...set.split(', ').map(part => part.split(' ')[0]));
  for (const value of addresses) {
    assert.ok(!value.startsWith('javascript:'), at('unsafe link'));
    if (/^(?:https:|data:)/.test(value)) continue;
    const [path, hash] = value.split('#');
    const clean = path.split('?')[0].replace(/^\//, '');
    if (path) {
      const candidates = clean ? [clean, `${clean}.html`].map(file => resolve(dist, file)) : [resolve(dist, 'index.html')];
      assert.ok(candidates.every(file => file.startsWith(dist + sep)), at(`asset leaves the public directory: ${value}`));
      assert.ok((await Promise.all(candidates.map(exists))).some(Boolean), at(`missing local target: ${value}`));
    }
    if (hash) {
      const target = path ? pages[clean || 'index'] : page;
      assert.ok(target?.includes(` id="${hash}"`), at(`broken section link: ${value}`));
    }
    checkedLinks += 1;
  }
}

// Same-domain endpoints for getting vstretch.
const links = await read(root, 'lib/site.ts');
assert.ok(links.includes('/install.ps1') && links.includes('siteUrl'), 'The install command must match the documented installer');
assert.ok(links.includes('irm ') && links.includes('| iex'), 'The install command must be a PowerShell one-liner');
assert.ok(links.includes('https://vstretch.blocksdev.pro'), 'Site endpoints must use the production domain');
assert.ok(links.includes('"/download"'), 'Downloads must use the same-domain endpoint');
for (const page of [html, downloadHtml]) {
  assert.match(page, /href="\/install\.ps1"/, 'Install script link must use the website endpoint');
  assert.match(page, /href="\/install\.sh"/, 'Install script link must use the website endpoint');
  assert.doesNotMatch(page, /raw\.githubusercontent\.com/, 'Install script links must not point at GitHub');
}
assert.equal([...html.matchAll(/href="\/download"/g)].length, 4, 'Header, first screen, install section and footer must use the website endpoint');
assert.doesNotMatch(html, /href="[^"]*releases\/download/, 'The homepage must not skip the download endpoint');
assert.equal(await read(dist, 'install.ps1'), await read(repoRoot, 'install.ps1'), 'Shipped install.ps1 must match the repository installer');
assert.equal(await read(dist, 'install.sh'), await read(repoRoot, 'install.sh'), 'Shipped install.sh must match the repository installer');
assert.match(await read(dist, 'install.sh'), /vstretch\.blocksdev\.pro\/install\.ps1/, 'Shell installer must fetch from the website endpoint');

// The download, the checksum and the shown version belong to one published release.
const target = /href="(https:\/\/github\.com\/blocksdevpro\/vstretch\/releases\/[^"]*vstretch\.exe)"/.exec(downloadHtml)?.[1];
assert.ok(target, 'Download endpoint must point at the released executable');
assert.ok(downloadHtml.includes(`url=${target}`), 'The download must also start without JavaScript');
const tag = /releases\/download\/([^/]+)\//.exec(target)?.[1];
if (tag) {
  const version = tag.replace(/^v/, '');
  for (const page of [html, downloadHtml]) {
    assert.ok(page.includes(`Version ${version}`), 'The shown version must be the one that is downloaded');
    assert.ok(page.includes(`/releases/tag/${tag}`), 'The checksum link must use the download release');
  }
}
for (const page of [html, downloadHtml]) {
  assert.match(page, /Windows 10 and 11/);
  assert.match(page, /Verify download/);
  assert.match(page, /Get-FileHash/);
  assert.match(page, /Signed builds are on the way/);
}

// The changelog shows the dated releases of CHANGELOG.md, and nothing that isn't out.
const changelog = await read(repoRoot, 'CHANGELOG.md');
const dated = [...changelog.matchAll(/^## \[(.+?)\] - \d{4}-\d{2}-\d{2}/gm)].map(match => match[1]);
const shown = [...changelogHtml.matchAll(/<article id="v([^"]+)"/g)].map(match => match[1]);
assert.ok(dated.length >= 10, 'CHANGELOG.md must list the releases');
assert.deepEqual(shown, dated, 'Changelog page must list exactly the dated releases');
assert.match(html, /href="\/changelog"/, 'Homepage must link to the changelog');

// Privacy has to say what the site really does.
if ((await read(root, 'app/layout.tsx')).includes('@vercel/analytics')) assert.match(privacyHtml, /Vercel Web Analytics/, 'Privacy must name the analytics that is loaded');
for (const [name, page] of Object.entries(pages)) assert.doesNotMatch(page, /no analytics|no telemetry|collects nothing|sends nothing|nothing about you|none of this leaves/i, `${name}.html: must not deny the analytics`);
for (const fact of ['PostHog', 'Share anonymous usage', 'on by default', 'deletes what was collected']) assert.ok(privacyHtml.includes(fact), `Privacy must say what the app shares and how to stop it: ${fact}`);
assert.match(await read(root, 'vercel.json'), /"\/privacy\.html"/, 'The old privacy address must keep working');

// Honest answers, in the page itself and closed at first.
assert.match(html, /Vanguard \/ VAC/);
assert.match(html, /does not read or write game memory/);
assert.match(html, /cannot guarantee anti-cheat decisions/);
const folds = [...html.matchAll(/<details\b[^>]*>/g)].map(match => match[0]);
assert.ok(folds.length >= 6, 'FAQ topics must remain discoverable');
assert.ok(folds.every(fold => !/\sopen(?:\s|=|>)/.test(fold)), 'FAQ answers and download checks should start collapsed');
assert.ok(folds.some(fold => fold.includes('id="download-checks"')), 'Download checks must stay on the page');
assert.match(html, /role="switch"/, 'The first screen must have the switch to try');

// Keep the page scannable. Not counted: the demo windows and the desktop (pictures
// of the app), closed answers, plain numbers, and what is hidden at first: the skip
// link, words for screen readers and the phone's button.
function without(markup, tag) {
  let text = '', depth = 0;
  for (const piece of markup.split(/(?=<\/?div\b)/)) {
    if (!depth && !tag.test(/^<div\b[^>]*>/.exec(piece)?.[0] ?? '')) { text += piece; continue; }
    depth += piece.startsWith('</') ? -1 : 1;
    if (!depth) text += piece.slice('</div>'.length);
  }
  return text;
}
const words = without(html.slice(html.indexOf('<body')), /\s(?:data-alone="|inert=""|aria-hidden="true")/)
  .replace(/<(a|p|span|button|h2)\b[^>]*class="[^"]*(?:sr-only|__skip|__phone)[^"]*"[^>]*>[\s\S]*?<\/\1>/g, '')
  .replace(/<(script|style|svg)\b[^>]*>[\s\S]*?<\/\1>/g, '')
  .replace(/<details\b[^>]*>([\s\S]*?)<\/details>/g, (_, content) => /<summary\b[^>]*>[\s\S]*?<\/summary>/.exec(content)?.[0] ?? '')
  .replace(/<!--[\s\S]*?-->/g, '').replace(/<[^>]+>/g, ' ').split(/\s+/).filter(word => /[a-z]/i.test(word));
assert.ok(words.length <= 300, `Page copy is too dense: ${words.length} words (budget: 300)`);

// The theme's own values, in both modes, against every ground that text lies on.
// This covers text contrast, not a full browser accessibility audit.
const css = await read(root, 'app/globals.css');
const [light, dark] = [/:root \{([\s\S]*?)\n\}/, /prefers-color-scheme: dark\) \{\s*:root \{([\s\S]*?)\}/].map(pattern => pattern.exec(css)[1]);
function luminance(hex) {
  const rgb = hex.slice(1).match(/../g).map(part => parseInt(part, 16) / 255)
    .map(channel => channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4);
  return rgb[0] * 0.2126 + rgb[1] * 0.7152 + rgb[2] * 0.0722;
}
let minimumContrast = Infinity, pairs = 0;
for (const [mode, block] of [['light', light], ['dark', dark]]) {
  const color = name => {
    const value = new RegExp(`--${name}: (#[a-f0-9]{6});`).exec(block)?.[1];
    assert.ok(value, `Missing ${mode} theme color: ${name}`);
    return value;
  };
  const check = (front, back, least) => {
    const [high, low] = [luminance(color(front)), luminance(color(back))].sort((a, b) => b - a);
    const ratio = (high + 0.05) / (low + 0.05);
    assert.ok(ratio >= least, `Contrast failed (${mode}): ${front} on ${back} = ${ratio.toFixed(2)}:1, needs ${least}:1`);
    if (least >= 4.5) { minimumContrast = Math.min(minimumContrast, ratio); pairs += 1; }
  };
  for (const ground of ['page', 'frame', 'raised', 'popover']) {
    for (const front of ['text', 'muted', 'faint']) check(front, ground, 4.5);
    check('signal', ground, 3); // never text: the switch, the measure and the tray icon
  }
  check('on-accent', 'accent', 4.5);
  check('on-accent', 'accent-hover', 4.5);
}
console.log(`Site checks passed: ${Object.keys(pages).length} pages, ${words.length} words on the first one, ${checkedLinks} local links and pictures, ${checkedIds} unique IDs, ${folds.length} closed folds, ${shown.length} releases, ${tag ?? 'latest release'}, and ${pairs} WCAG AA text pairs in both themes (minimum ${minimumContrast.toFixed(2)}:1).`);
