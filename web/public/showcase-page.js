import { exhibits } from './showcase.js';
import { highlight } from './highlight.js';
import { liveEditor } from './live.js';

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

function excerpt({ path, excerpt: text }) {
  const frame = element('div', 'exhibit-code');
  const head = element('div', 'code-caption');
  head.append(element('span', 'file-dot'), document.createTextNode(` ${path}`), element('span', 'language-label', 'FROM STD'));
  const pre = element('pre', 'example-code');
  const code = document.createElement('code');
  code.innerHTML = highlight(text.trimEnd());
  pre.append(code);
  frame.append(head, pre);
  return frame;
}

// Opens the editor's current program in the playground on the home page, which keeps its last source.
function opener(editor) {
  const link = element('a', 'exhibit-open', 'Open in playground ↗');
  link.href = './#playground';
  link.addEventListener('click', () => {
    try { localStorage.setItem('evergreen.playground.v2', JSON.stringify({ source: editor.value(), example: 'hello' })); } catch { /* The playground opens on its first example. */ }
  });
  return link;
}

const list = document.getElementById('exhibits');
for (const [i, exhibit] of exhibits.entries()) {
  const article = element('article', 'exhibit');
  article.id = exhibit.id;
  const head = element('div', 'exhibit-head');
  head.append(element('span', 'principle-number', `${String(i + 1).padStart(2, '0')} /`), element('h2', '', exhibit.title));
  const intro = element('p');
  inline(intro, exhibit.intro);
  head.append(intro);
  article.append(head);
  for (const part of exhibit.parts) {
    const row = element('section', 'exhibit-part');
    const words = element('div', 'exhibit-words');
    if (part.heading) words.append(element('h3', '', part.heading));
    if (part.prose) {
      const prose = element('p');
      inline(prose, part.prose);
      words.append(prose);
    }
    const shown = element('div', 'exhibit-shown');
    for (const library of part.library ?? []) shown.append(excerpt(library));
    const program = part.program;
    if (program) {
      const editor = liveEditor(shown, program.source, 'main.evg', program.target);
      if (program.twin) {
        const change = element('button', 'exhibit-change');
        change.type = 'button';
        inline(change, `${program.change} ↘`);
        change.addEventListener('click', () => editor.set(program.twin, program.twinRefusal));
        words.append(change, element('p', 'exhibit-note', 'The button makes the change in the editor, and the compiler answers there.'));
      }
      words.append(opener(editor));
    }
    row.append(words, shown);
    article.append(row);
  }
  list.append(article);
}
