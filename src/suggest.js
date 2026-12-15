const ac=(()=>{
 const list=document.createElement('div');list.id='acResults';list.hidden=true;list.role='listbox';document.body.append(list);
 let field=null,typed='',rows=[],index=-1,ticket=0,delay,external=false;
 const local=['ютуб','ютуб музыка','ютуб вход','ютуб на русском языке','ютуб скачать','яндекс','вконтакте','погода','переводчик','карты','youtube','github','twitch','discord','reddit','steam','wikipedia'];
 const glass='<svg viewBox="0 0 24 24"><circle cx="10.5" cy="10.5" r="7.5"/><path d="m16 16 5 5"/></svg>';
 function close(){
  const a=get('query').closest('article');a.style.translate='';delete a.dataset.lift;clearTimeout(delay);ticket++;list.hidden=true;list.replaceChildren();rows=[];index=-1;
  if(field){field.setAttribute('aria-expanded','false');field.form.classList.remove('suggesting')}
  field=null;if(external)send('acClose');external=false
 }
 function select(n){
  if(!field||n<0||!rows[n])return;
  field.value=rows[n];field.form.requestSubmit()
 }
 function paint(){
  if(!field||!rows.length)return;
  let r=field.form.getBoundingClientRect();if(field.id==='query'){const a=field.closest('article');const lift=Math.min(Math.max(0,r.top+Number(a.dataset.lift||0)-105),Math.max(0,r.bottom+Number(a.dataset.lift||0)+rows.length*34+22-innerHeight));a.dataset.lift=lift;a.style.translate='0 -'+lift+'px';r=field.form.getBoundingClientRect()}
  field.setAttribute('aria-expanded','true');field.form.classList.add('suggesting');
  if(external){send('acShow '+JSON.stringify([Math.round(r.right),Math.round(r.width),rows,index,ticket]));return}
  list.hidden=false;
  Object.assign(list.style,{left:r.left+'px',width:r.width+'px',top:(r.bottom-1)+'px',maxHeight:Math.max(52,innerHeight-r.bottom-8)+'px'});
  list.replaceChildren();
  rows.forEach((value,i)=>{
   const b=document.createElement('button');b.role='option';b.innerHTML=glass;b.append(document.createTextNode(value));b.classList.toggle('chosen',index===i);
   b.onmousedown=e=>{e.preventDefault();select(i)};list.append(b)
  });
  list.children[index]?.scrollIntoView({block:'nearest'})
 }
 function receive(n,values){
  if(!field||ticket!==n||index>=0)return;if(!values.length){close();return}
  rows=[...new Set(values)].slice(0,10);paint()
 }
 function update(box){
  const text=box.value.trim();clearTimeout(delay);
  if(!text||box.matches(':disabled')){close();return}
  const offline=document.body.classList.contains('incognito')||options.suggestions===false;
  const matches=rows.filter(x=>x.toLowerCase().startsWith(text.toLowerCase()));
  if(field!==box||!matches.length)close();
  field=box;typed=box.value;index=-1;const n=++ticket;
  external=box.id==='bar'&&document.body.classList.contains('site');
  rows=offline?local.filter(x=>x.startsWith(text.toLowerCase())):matches;
  if(rows.length)paint();
  if(!offline)delay=setTimeout(()=>send('acRequest '+n+' '+text),130);}
 for(const box of [get('bar'),get('query')]){
  box.setAttribute('aria-autocomplete','list');box.setAttribute('aria-expanded','false');
  const clear=document.createElement('button');clear.type='button';clear.className='acClear';clear.title='Очистить';clear.innerHTML=icon('x');box.after(clear);
  clear.onmousedown=e=>e.preventDefault();clear.onclick=()=>{box.value='';close();box.focus()};
  box.addEventListener('input',e=>{if(!e.isComposing)update(box)});
  box.addEventListener('compositionend',()=>update(box));
  box.addEventListener('keydown',e=>{
   if(e.isComposing||field!==box)return;
   if(e.key==='Escape'){box.value=typed;close();e.preventDefault();return}
   if(e.key==='ArrowDown'||e.key==='ArrowUp'){
    e.preventDefault();index=(index+1+(e.key==='ArrowDown'?1:-1)+rows.length+1)%(rows.length+1)-1;
    box.value=index<0?typed:rows[index];paint()
   }
  });
  box.form.addEventListener('submit',close,true);
  box.addEventListener('blur',()=>{if(field===box&&!external)close()});
 }
 document.addEventListener('pointerdown',e=>{if(field&&!field.form.contains(e.target)&&!list.contains(e.target))close()},true);
 window.addEventListener('resize',()=>{if(field)paint()});
 return {close,receive,get ticket(){return ticket},choose:(n,i)=>{if(ticket===n)select(i)}}
})();
