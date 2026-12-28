import { exhibits } from './showcase.js';
import { highlight } from './highlight.js';

// Inline code in the prose, without treating it as HTML.
function inline(element, text) {
  element.replaceChildren(...text.split(/(`[^`]+`)/g).map(part => {
    if (!part.startsWith('`')) return document.createTextNode(part);
    const code = document.createElement('code');
    code.textContent = part.slice(1, -1);
    return code;
  }));
}

function element(tag, className, text) {
  const made = document.createElement(tag);
  if (className) made.className = className;
  if (text !== undefined) made.textContent = text;
  return made;
}

function codeBlock(caption, source, action) {
  const frame = element('div', 'exhibit-code');
  const head = element('div', 'code-caption');
  head.append(element('span', 'file-dot'), document.createTextNode(` ${caption}`));
  if (action) head.append(action);
  else head.append(element('span', 'language-label', 'EVERGREEN'));
  const pre = element('pre', 'example-code');
  const code = document.createElement('code');
  code.innerHTML = highlight(source.trimEnd());
  pre.append(code);
  frame.append(head, pre);
  return frame;
}

// Opens a program in the playground on the home page, which keeps its last source.
function opener(source) {
  const link = element('a', 'exhibit-open', 'Open in playground ↗');
  link.href = './#playground';
  link.addEventListener('click', () => {
    try { localStorage.setItem('evergreen.playground.v2', JSON.stringify({ source, example: 'hello' })); } catch { /* The playground opens on its first example. */ }
  });
  return link;
}

const list = document.getElementById('exhibits');
for (const [i, exhibit] of exhibits.entries()) {
  const article = element('article', 'exhibit');
  article.id = exhibit.id;
  const words = element('div', 'exhibit-words');
  words.append(element('span', 'principle-number', `${String(i + 1).padStart(2, '0')} /`), element('h2', '', exhibit.title));
  const prose = element('p');
  inline(prose, exhibit.prose);
  words.append(prose);
  if (exhibit.refusal) {
    const change = element('p', 'exhibit-change');
    inline(change, `${exhibit.change}, and the compiler says:`);
    const refusal = element('pre', 'exhibit-refusal', exhibit.refusal.trimEnd());
    const open = element('a', 'exhibit-open', 'Open the broken one ↗');
    open.href = './#playground';
    open.addEventListener('click', () => {
      try { localStorage.setItem('evergreen.playground.v2', JSON.stringify({ source: exhibit.broken, example: 'hello' })); } catch { /* As above. */ }
    });
    words.append(change, refusal, open);
  }
  const shown = element('div', 'exhibit-shown');
  shown.append(codeBlock('main.evg', exhibit.source, opener(exhibit.source)));
  const result = element('div', 'example-result');
  result.append(element('span', '', '✓'), element('p', '', exhibit.expected.output.trimEnd()));
  result.firstChild.setAttribute('aria-hidden', 'true');
  shown.append(result);
  if (exhibit.library) shown.append(codeBlock(exhibit.library.path, exhibit.library.excerpt));
  article.append(words, shown);
  list.append(article);
}
