(() => {
  'use strict';
  try {
  const revision = __REVISION__;
  const send = (operation, data) => chrome.webview.postMessage({revision, operation, ...data});
  let selected, editing;
  const mapped = target => target instanceof Element && target.closest('[data-webryft-node]');
  const id = element => Number(element.getAttribute('data-webryft-node'));
  send('dom', {nodes:[...document.querySelectorAll('*')].slice(0,2000).map(element=>{
    let depth=0,parent=element.parentElement;while(parent){depth++;parent=parent.parentElement;}
    return {source:element.hasAttribute('data-webryft-node')?id(element):null,name:element.tagName.toLowerCase()+(element.id?'#'+element.id:''),depth};
  })});
  const select = element => {
    if (!element) return;
    if (selected) { selected.style.outline = selected.__webryftOutline || ''; }
    selected = element;
    element.__webryftOutline = element.style.outline;
    element.style.outline = '2px solid #9295ff';
    const style = getComputedStyle(element);
    send('select', {id:id(element), tag:element.tagName.toLowerCase(), text:element.textContent,
      computed: Object.fromEntries(['color','background-color','font-family','font-size','font-weight','text-align','width','height','margin','padding','border'].map(p=>[p,style.getPropertyValue(p)]))});
  };
  document.addEventListener('click', event => { event.preventDefault(); event.stopImmediatePropagation(); select(mapped(event.target)); }, true);
  document.addEventListener('dblclick', event => {
    event.preventDefault(); event.stopImmediatePropagation();
    const element=mapped(event.target);
    if (!element || element.children.length || ['SCRIPT','STYLE','TEXTAREA','INPUT','SELECT','TITLE'].includes(element.tagName) || [...element.childNodes].some(n=>n.nodeType===8)) return;
    select(element); editing=element;
    element.contentEditable='plaintext-only'; element.focus();
    const range=document.createRange(); range.selectNodeContents(element);
    getSelection().removeAllRanges(); getSelection().addRange(range);
  }, true);
  document.addEventListener('focusout', () => {
    if (!editing) return;
    const element=editing; editing=null; element.removeAttribute('contenteditable');
    send('text', {id:id(element), value:element.textContent});
  }, true);
  document.addEventListener('keydown', event => {
    if (editing && event.key==='Enter' && !event.shiftKey) { event.preventDefault(); editing.blur(); }
  }, true);
  // A narrow host command; never exposes filesystem or arbitrary evaluation to a page.
  chrome.webview.addEventListener('message', event => {
    if (event.data.revision!==revision || event.data.operation!=='select') return;
    const element=document.querySelector(`[data-webryft-node="${Number(event.data.id)}"]`);
    if (element) { select(element); element.scrollIntoView({block:'nearest'}); }
  });
  return 'ready';
  } catch(error) { return String(error); }
})();
