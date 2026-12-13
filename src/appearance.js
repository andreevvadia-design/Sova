(()=>{
 if(top!==self||location.protocol!=='https:'||!['duckduckgo.com','www.duckduckgo.com','html.duckduckgo.com'].includes(location.hostname))return;
 const key=Symbol.for('sova.appearance'),old=window[key],version='COLOR_INDEX:MOTION_ENABLED';
 if(!THEME_ENABLED){
  if(old){old.restore();old.headerObserver?.disconnect();old.observer?.disconnect();document.adoptedStyleSheets=document.adoptedStyleSheets.filter(s=>s!==old.sheet);delete window[key]}
  return;
 }
 if(old?.version===version&&old.header===document.getElementById('header_wrapper'))return;
 const accent=['#b9afff','#80d7ff','#80dfbe','#ffb69a','#f2a8d0'][COLOR_INDEX];
 const sheet=new CSSStyleSheet();
 sheet.replaceSync(`/*DESIGN*/`);
 document.adoptedStyleSheets=[...document.adoptedStyleSheets.filter(s=>s!==old?.sheet),sheet];
  old?.observer?.disconnect();
 // Only the browser-install prompt, never search results or navigation.
 const removePrompt=()=>{
  for(const link of document.querySelectorAll('a[href*="/windows"],a[href*="/download"],button')){
   if(link.closest('article,main [data-testid="result"],.result')||!/^(Скачать браузер|Download Browser|Download DuckDuckGo)$/i.test(link.textContent.trim()))continue;
   for(let el=link.parentElement;el&&el!==document.body;el=el.parentElement){
    if(el.querySelector('article,form,nav')||el.textContent.length>550)break;
    if(/браузер DuckDuckGo|DuckDuckGo Browser|браузеру DuckDuckGo/i.test(el.textContent)){
     el.dataset.sovaAppPromo='';return true
    }
   }
  }
  return false;
 };
 const observer=new MutationObserver(()=>{if(removePrompt())observer.disconnect()});
 if(!removePrompt()){observer.observe(document,{childList:true,subtree:true});setTimeout(()=>observer.disconnect(),6000)}
  old?.restore();old?.headerObserver?.disconnect();
 const header=document.getElementById('header_wrapper');
 const logoSelector='#header-logo-wrapper,.body--html .header__logo-wrap';
 const originals=new Map();
 function detach(){
  for(const el of document.querySelectorAll(logoSelector)){
   if(!originals.has(el)) originals.set(el,['href','aria-label','title','role'].map(k=>[k,el.getAttribute(k)]));
   el.removeAttribute('href');el.setAttribute('aria-label','Sova');el.setAttribute('role','img');el.removeAttribute('title');
  }
 }
 const stopLink=e=>{if(e.target.closest?.(logoSelector)){e.preventDefault();e.stopImmediatePropagation()}};
 const events=['click','auxclick','dragstart'];
 events.forEach(k=>window.addEventListener(k,stopLink,true));
 function restore(){
  labels.disconnect();rewritten.forEach((original,node)=>{if(node.isConnected&&node.data===original.after)node.data=original.before});rewritten.clear();
  events.forEach(k=>window.removeEventListener(k,stopLink,true));
  for(const [el,attrs] of originals)for(const [k,v] of attrs)if(v===null)el.removeAttribute(k);else el.setAttribute(k,v)
 }
 detach();
 const hideTools=()=>{
  detach();
  if(!header)return;
  for(const btn of header.querySelectorAll('#react-duckbar button,#react-duckbar [role="button"]')){
   const name=[btn.textContent,btn.getAttribute('aria-label'),btn.title].join(' ');
   if(/Настройки поиска|Search settings/i.test(name)) (btn.closest('li')||btn).dataset.sovaSearchSettings='';
  }
  for(const el of header.querySelectorAll('a,button,[role="button"],span,li,div')){
   if(!/^(Search Assist|Duck\.ai)$/i.test(el.textContent.trim()))continue;
   const item=el.closest('a,button,[role="button"],li')||el;
   if(/^(Search Assist|Duck\.ai)$/i.test(item.textContent.trim()))item.dataset.sovaAi='';
  }
 };
 const headerObserver=new MutationObserver(hideTools);
 if(header){hideTools();headerObserver.observe(header,{childList:true,subtree:true,attributes:true,attributeFilter:['href']})}
 
 const rewritten=new Map();
 const excluded='article,.result,[data-layout="organic"],[data-testid="result"],[data-result],script,style,noscript,textarea,input,pre,code,[contenteditable=true],[role=listbox],[role=option],.search__autocomplete';
 function clean(node){
  if(node.nodeType!==3||!node.parentElement||!/(duckduckgo|duck\.ai)/i.test(node.data)||node.parentElement.closest(excluded))return;
  const el=node.parentElement;
  if(el.closest('[data-sova-app-promo]'))return;
  if(!el.closest('header,#header_wrapper,footer,nav,aside,dialog,[role=dialog],[role=menu],[role=tooltip],[class*="popover" i],[class*="tooltip" i],[class*="modal" i],[class*="menu" i],[class*="privacy" i],[class*="footer" i],[data-testid*="privacy" i]')&&!/не отслеживает ваши поисковые запросы|doesn.t track your searches/i.test(node.data))return;
  const before=node.data;
  const after=/track|отслежива|конфиденциальност|privacy|не собира|не сохраня/i.test(before)?'Поиск в Sova':before.replace(/DuckDuckGo|Duck\.ai/gi,'Sova');
  rewritten.set(node,{before,after});node.data=after;
 }
 function scan(root){
  if(root.nodeType===3){clean(root);return}
  if(root.nodeType!==1||root.closest(excluded))return;
  const walker=document.createTreeWalker(root,NodeFilter.SHOW_TEXT);while(walker.nextNode())clean(walker.currentNode)
 }
 const labels=new MutationObserver(records=>{
  for(const rec of records){
   if(rec.type==='characterData')clean(rec.target);
   else for(const n of rec.addedNodes)scan(n)
  }
  for(const n of rewritten.keys())if(!n.isConnected)rewritten.delete(n)
 });
 if(document.body){scan(document.body);labels.observe(document.body,{childList:true,subtree:true,characterData:true})}
 window[key]={version,sheet,observer,headerObserver,header,restore};
})()




