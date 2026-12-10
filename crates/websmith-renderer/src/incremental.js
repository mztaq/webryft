(() => {
  'use strict';
  // Private CDP execution context. No editing API is installed in the page world.
  const initial = __INITIAL__;
  let sources = new WeakMap(), actuals = new WeakMap();
  const bind = (actual,spec,map=sources,reverse=actuals) => {
    if(!actual||!spec||actual.nodeType!==spec.nodeType||actual.nodeName!==spec.nodeName)return;
    map.set(actual,spec);reverse.set(spec,actual);const a=[...actual.childNodes],b=[...spec.childNodes];
    for(let i=0;i<Math.min(a.length,b.length);i++)bind(a[i],b[i],map,reverse);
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
  let probe = null;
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
    probe(id) {
      if(!probe){probe=document.createElement('webryft-presentation-probe');probe.style.cssText='position:fixed!important;left:0!important;top:0!important;width:4px!important;height:4px!important;pointer-events:none!important;z-index:2147483647!important';probe.attachShadow({mode:'closed'});document.documentElement.append(probe);}
      probe.style.setProperty('background',`rgb(${48+id%128},${96+(id*7)%128},${32+(id*13)%128})`,'important');
      return true;
    },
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
      const keepDraft = (from,value) => (from===editing||pendingDrafts.has(from))&&(from.textContent===value||submitted.get(from)?.includes(value));
      if(message.text){
        const delta=message.text;
        const n=initial.live?document.getElementById(delta.id):document.querySelector(`[data-webryft-node="${Number(delta.node)}"]`);
        const spec=n&&sources.get(n);
        if(!n||!spec||n.tagName.toLowerCase()!==delta.tag||spec.children.length||n.children.length||typeof delta.value!=='string')return {needsFull:true};
        if(!keepDraft(n,delta.value)&&n.textContent!==delta.value){
          if(n===editing){n.removeAttribute('contenteditable');editing=null;}
          n.textContent=delta.value;
        }
        // Every authored node belongs to one coherent private source tree.
        // Mutating its leaf also updates ancestor comparisons for later undo.
        spec.textContent=delta.value;
      }else if(typeof message.html==='string'){
        const next=new DOMParser().parseFromString(message.html,'text/html'),controls=new Map();
        const stable=document.implementation.createHTMLDocument('');
        stable.replaceChild(stable.importNode(next.documentElement,true),stable.documentElement);
        const specs=new WeakMap();bind(next.documentElement,stable.documentElement,specs,new WeakMap());
        const nextSources=new WeakMap(),nextActuals=new WeakMap();
        const remember=(actual,spec)=>{if(spec){nextSources.set(actual,spec);nextActuals.set(spec,actual);}};
        const remap=(old,spec)=>{
          const actual=actuals.get(old);if(actual)remember(actual,spec);
          const a=old.childNodes,b=spec.childNodes;
          for(let i=0;i<Math.min(a.length,b.length);i++)remap(a[i],b[i]);
        };
        morphdom(document.documentElement,next.documentElement,{
          getNodeKey:n=>n.nodeType===1&&n.id||undefined,
          onBeforeNodeDiscarded:n=>n!==overlay&&n!==probe,
          onNodeAdded:n=>{const spec=specs.get(n);if(spec)bind(n,spec,nextSources,nextActuals);},
          onBeforeElUpdated(from,to) {
            const previous=sources.get(from),spec=specs.get(to);remember(from,spec);
            if(previous&&spec&&previous.isEqualNode(spec)){remap(previous,spec);return false;}
            if(keepDraft(from,to.textContent)){from.setAttribute('data-webryft-node',to.getAttribute('data-webryft-node'));return false;}
            if(from===editing){from.removeAttribute('contenteditable');editing=null;send('editing',{value:false});}
            if(from===overlay||from.tagName==='SCRIPT'){if(previous&&spec)remap(previous,spec);return false;}
            if(from.isEqualNode(to)){if(spec)bind(from,spec,nextSources,nextActuals);return false;}
            if(['INPUT','TEXTAREA','SELECT'].includes(from.tagName)&&from.getAttribute('value')===to.getAttribute('value')&&from.getAttribute('checked')===to.getAttribute('checked')&&from.getAttribute('type')===to.getAttribute('type')&&(from.tagName!=='TEXTAREA'||from.textContent===to.textContent)&&(from.tagName!=='SELECT'||previous?.isEqualNode(spec)))
              controls.set(from,{value:from.value,checked:from.checked,selectedIndex:from.selectedIndex});
            return true;
          }
        });
        sources=nextSources;actuals=nextActuals;
        for(const [n,state]of controls)if(n.isConnected){n.value=state.value;if('checked'in n)n.checked=state.checked;if(n.tagName==='SELECT')n.selectedIndex=state.selectedIndex;}
      }
      if(active?.isConnected&&active!==document.body){active.focus({preventScroll:true});if(caret)try{active.setSelectionRange(...caret);}catch(_){}}
      const sheets=[];
      const changedSheets=Array.isArray(message.cssChanged)?new Set(message.cssChanged):null;
      if(message.cssChanged)for(const link of document.querySelectorAll('link[rel~="stylesheet"][href]')){
        const url=new URL(link.href,document.baseURI);url.searchParams.set('__webryft_css_revision',String(message.revision));
        const key=new URL(link.href,document.baseURI);key.search='';key.hash='';
        if(changedSheets&&!changedSheets.has(key.href))continue;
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
