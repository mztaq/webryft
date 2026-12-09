(() => {
  'use strict';
  // Private CDP execution context. No editing API is installed in the page world.
  const initial = __INITIAL__;
  const sources = new WeakMap();
  const bind = (actual,spec,map=sources) => {
    if(!actual||!spec||actual.nodeType!==spec.nodeType||actual.nodeName!==spec.nodeName)return;
    map.set(actual,spec);const a=[...actual.childNodes],b=[...spec.childNodes];
    for(let i=0;i<Math.min(a.length,b.length);i++)bind(a[i],b[i],map);
  };
  bind(document.documentElement,new DOMParser().parseFromString(initial.html,'text/html').documentElement);
  let revision = initial.revision, selected = null, editing = null, scheduled = false;
  let inputTimer = null;
  const submitted = new WeakMap();
  const pendingDrafts = new Set();
  let committing = false;
  const queue = [];
  const send = (operation, data) => {
    if (initial.live) return;
    if (operation === 'select') { const i = queue.findIndex(v=>v.operation==='select'); if (i>=0) queue.splice(i,1); }
    queue.push({operation,...data});
    if (!scheduled) { scheduled=true; queueMicrotask(()=>{scheduled=false; __webryft_emit(JSON.stringify({revision,events:queue.splice(0)}));}); }
  };
  const mapped = target => target instanceof Element && target.closest('[data-webryft-node]');
  const id = element => Number(element.getAttribute('data-webryft-node'));
  const publishText = n => {
    const value=n.textContent, values=submitted.get(n)||[];
    if(value===sources.get(n)?.textContent)return;
    pendingDrafts.add(n);
    values.push(value);submitted.set(n,values.slice(-8));
    send('text',{id:id(n),value});
  };
  const editingStatus = () => send('editing',{value:!!editing||pendingDrafts.size>0});
  const finishCommit = () => {
    if(!committing||pendingDrafts.size)return;
    if(editing){editing.removeAttribute('contenteditable');editing=null;}
    committing=false;editingStatus();send('committed',{});
  };
  let overlay = null, border = null;
  const outline = () => {
    if (!overlay) return;
    if (!selected?.isConnected) { overlay.style.display='none'; return; }
    const r=selected.getBoundingClientRect(); overlay.style.display='block';
    border.style.cssText=`position:fixed;pointer-events:none;box-sizing:border-box;border:2px solid #9295ff;left:${r.left}px;top:${r.top}px;width:${r.width}px;height:${r.height}px`;
  };
  if (!initial.live) {
    overlay=document.createElement('webryft-selection');
    overlay.style.cssText='position:fixed;inset:0;pointer-events:none;z-index:2147483647';
    border=document.createElement('div'); overlay.attachShadow({mode:'closed'}).append(border);
    document.documentElement.append(overlay);
    let requested=false;
    const update=()=>{if(!requested){requested=true;requestAnimationFrame(()=>{requested=false;outline();});}};
    addEventListener('scroll',update,{capture:true,passive:true}); addEventListener('resize',update,{passive:true});
  }
  const select = (element,passive=false) => {
    if (!element || element===overlay) return;
    selected=element; outline(); const style=getComputedStyle(element);
    send('select',{id:id(element),passive,tag:element.tagName.toLowerCase(),text:element.textContent,
      computed:Object.fromEntries(['color','background-color','font-family','font-size','font-weight','text-align','width','height','margin','padding','border'].map(p=>[p,style.getPropertyValue(p)]))});
  };
  const edit = element => {
    if (!element || element.children.length || ['SCRIPT','STYLE','TEXTAREA','INPUT','SELECT','TITLE'].includes(element.tagName) || [...element.childNodes].some(n=>n.nodeType===8)) return;
    select(element); editing=element; send('editing',{value:true}); element.contentEditable='plaintext-only'; element.focus();
    const range=document.createRange();range.selectNodeContents(element);getSelection().removeAllRanges();getSelection().addRange(range);
  };
  if (!initial.live) {
    document.addEventListener('click',e=>{e.preventDefault();e.stopImmediatePropagation();select(mapped(e.target));},true);
    document.addEventListener('dblclick',e=>{e.preventDefault();e.stopImmediatePropagation();edit(mapped(e.target));},true);
    document.addEventListener('contextmenu',e=>{e.preventDefault();e.stopImmediatePropagation();const n=mapped(e.target);if(n){select(n);send('context',{id:id(n),x:e.clientX,y:e.clientY});}},true);
    document.addEventListener('focusout',()=>{if(editing){const n=editing;editing=null;n.removeAttribute('contenteditable');publishText(n);editingStatus();finishCommit();}},true);
    document.addEventListener('input',()=>{if(editing){clearTimeout(inputTimer);inputTimer=setTimeout(()=>{if(editing)publishText(editing);},75);}},true);
    document.addEventListener('keydown',e=>{if(editing&&e.key==='Enter'&&!e.shiftKey){e.preventDefault();editing.blur();}},true);
  }
  globalThis.__webryftAgent={
    command(message) {
      if(initial.live||message.revision!==revision)return false;
      if(message.operation==='commit'){committing=true;if(editing)publishText(editing);finishCommit();return true;}
      if(message.operation==='restore'){if(selected?.isConnected)select(selected,true);return true;}
      const n=document.querySelector(`[data-webryft-node="${Number(message.id)}"]`);if(!n)return false;
      if(message.operation==='select')select(n,true);else if(message.operation==='edit')edit(n);return true;
    },
    async apply(message) {
      if(message.baseRevision!==revision||message.revision<=revision)throw new Error('Stale DOM patch');
      const began=performance.now(),scroll=[scrollX,scrollY],active=document.activeElement;
      const caret=active&&typeof active.selectionStart==='number'?[active.selectionStart,active.selectionEnd,active.selectionDirection]:null;
      const next=new DOMParser().parseFromString(message.html,'text/html'),controls=new Map();
      const specs=new WeakMap();bind(next.documentElement,next.documentElement.cloneNode(true),specs);
      morphdom(document.documentElement,next.documentElement,{
        getNodeKey:n=>n.nodeType===1&&n.id||undefined,
        onBeforeNodeDiscarded:n=>n!==overlay,
        onNodeAdded:n=>{const spec=specs.get(n);if(spec)bind(n,spec);},
        onBeforeElUpdated(from,to) {
          const previous=sources.get(from),spec=specs.get(to);if(spec)sources.set(from,spec);
          if(previous&&spec&&previous.isEqualNode(spec))return false;
          // An echo of an earlier submitted draft must not overwrite newer
          // typing. Re-publish the latest draft against the acknowledged revision.
          if((from===editing||pendingDrafts.has(from))&&(from.textContent===to.textContent||submitted.get(from)?.includes(to.textContent))){from.setAttribute('data-webryft-node',to.getAttribute('data-webryft-node'));return false;}
          if(from===editing){from.removeAttribute('contenteditable');editing=null;send('editing',{value:false});}
          if(from===overlay||from.tagName==='SCRIPT'||from.isEqualNode(to))return false;
          if(['INPUT','TEXTAREA','SELECT'].includes(from.tagName)&&from.getAttribute('value')===to.getAttribute('value')&&from.getAttribute('checked')===to.getAttribute('checked')&&from.getAttribute('type')===to.getAttribute('type')&&(from.tagName!=='TEXTAREA'||from.textContent===to.textContent)&&(from.tagName!=='SELECT'||previous?.isEqualNode(spec)))
            controls.set(from,{value:from.value,checked:from.checked,selectedIndex:from.selectedIndex});
          return true;
        }
      });
      for(const [n,state]of controls)if(n.isConnected){n.value=state.value;if('checked'in n)n.checked=state.checked;if(n.tagName==='SELECT')n.selectedIndex=state.selectedIndex;}
      if(active?.isConnected&&active!==document.body){active.focus({preventScroll:true});if(caret)try{active.setSelectionRange(...caret);}catch(_){}}
      const sheets=[];
      if(message.cssChanged)for(const link of document.querySelectorAll('link[rel~="stylesheet"][href]')){
        const url=new URL(link.href,document.baseURI);url.searchParams.set('__webryft_css_revision',String(message.revision));
        sheets.push(new Promise((resolve,reject)=>{link.addEventListener('load',resolve,{once:true});link.addEventListener('error',()=>reject(new Error('Stylesheet update failed')),{once:true});link.href=url.href;}));
      }
      revision=message.revision;await Promise.all(sheets);
      for(const n of pendingDrafts){
        if(!n.isConnected||n.textContent===sources.get(n)?.textContent)pendingDrafts.delete(n);
        else publishText(n);
      }
      editingStatus();finishCommit();
      // Hidden controllers cannot reliably wait for rAF. ACK means DOM/layout
      // readiness; actual native frame and scanout times are measured separately.
      document.documentElement.getBoundingClientRect();scrollTo(...scroll);
      if(selected?.isConnected)select(selected,true);else{selected=null;outline();}
      return {revision,domMs:performance.now()-began};
    }
  };
  return 'ready';
})();
