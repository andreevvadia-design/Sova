((page) => {
  if (top !== self || !SEARCH_ORIGINS.includes(page.origin)) return;
  const key = Symbol.for('sova.search.appearance');
  const current = document[key];
  const enabled = THEME_ENABLED && SEARCH_PATHS.includes(page.pathname);
  const version = 'COLOR_INDEX:MOTION_ENABLED';
  if (enabled && current?.version === version && document.adoptedStyleSheets.includes(current.sheet)) return;

  // Keep the search page, AI controls and their event handlers intact.
  if (current) {
    current.restore();
    document.adoptedStyleSheets = document.adoptedStyleSheets.filter(sheet => sheet !== current.sheet);
    delete document[key];
  }
  if (!enabled) return;
  const accent = ['#b9afff', '#80d7ff', '#80dfbe', '#ffb69a', '#f2a8d0'][COLOR_INDEX];
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(`/*DESIGN*/`);
  document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
  // Limit changes to navigation, toolbar hints and the search form. Avoid content and account dialogs.
  const replace = text => text
    .replace(/^(Главная страница Google|Google Home|Google)$/i,'Sova')
    .replace(/^(Поиск в Google|Google Поиск|Google Search)$/i,'Поиск Sova')
    .replace(/^(Приложения Google|Google apps)$/i,'Приложения')
    .replace(/^(Google Объектив|Google Lens)$/i,'Поиск по изображению')
    .replace(/^(Режим ИИ от Google|Google AI Mode)$/i,'Режим ИИ')
    .replace(/^(Поиск с помощью Google Объектива|Search by image with Google Lens)$/i,'Поиск по изображению');
  const controls = 'a[href*="/webhp"],#searchform a,#searchform button,form[role=search] :is(button,input,textarea,[role=button]),#gb [aria-label],#top_nav a,#hdtb a';
  const altered = new Map();
  function refresh(){
    for(const [node] of altered)if(!node.isConnected)altered.delete(node);
    for(const node of document.querySelectorAll(controls)){
      if(node.closest('[role=dialog],#rso,article,[contenteditable=true]'))continue;
      const attrs=['title','aria-label','data-tooltip','placeholder'];
      if(node.matches('input[type=submit]'))attrs.push('value');
      for(const attr of attrs){
        const value=node.getAttribute(attr);if(!value)continue;
        const next=replace(value);
        if(next===value)continue;
        if(!altered.has(node))altered.set(node,new Map());
        altered.get(node).set(attr,[value,next]);node.setAttribute(attr,next)
      }
    }
  }
  let pending;
  const observer=new MutationObserver(()=>{
    if(!pending)pending=requestAnimationFrame(()=>{pending=0;refresh()});
  });
  function observeControls(){
    refresh();
    for(const root of document.querySelectorAll('#searchform, #top_nav, #gb, form[role=search]'))
      observer.observe(root,{childList:true,subtree:true});
  }
  if(document.readyState==='loading')document.addEventListener('DOMContentLoaded',observeControls,{once:true});
  else observeControls();
  document[key] = { sheet, version,restore(){
    document.removeEventListener('DOMContentLoaded',observeControls);
    observer.disconnect();if(pending)cancelAnimationFrame(pending);
    for(const [node,attrs] of altered)for(const [attr,[old,changed]] of attrs)
      if(node.getAttribute(attr)===changed)node.setAttribute(attr,old)
  }};
})(location)
