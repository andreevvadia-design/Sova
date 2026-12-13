let step=-1,until=0;
const combo=['ArrowUp','ArrowUp','ArrowDown','ArrowDown','ArrowLeft','ArrowRight','ArrowLeft','ArrowRight','Digit6','Digit7'];
function resetCombo(){step=-1}
window.addEventListener('blur',resetCombo);
document.addEventListener('pointerdown',resetCombo,true);
document.addEventListener('keydown',e=>{
 if(step<0||e.repeat)return;
 if(performance.now()>until||e.target!==mascot||e.ctrlKey||e.altKey||e.metaKey||e.code.replace(/^Numpad/,'Digit')!==combo[step]){resetCombo();return}
 e.preventDefault();
 if(++step===combo.length){resetCombo();send('bonus')}
},true);
function reveal(src){
 if(document.body.classList.contains('site')||document.querySelector('dialog[open]'))return;
 const box=document.createElement('dialog'),photo=new Image();
 box.className='bonus';box.setAttribute('aria-label','Секрет найден');
 photo.alt='Секрет найден';photo.src=src;
 box.append(photo);document.body.append(box);
 box.onclick=()=>box.close();
 box.onclose=()=>box.remove();
 box.showModal()
}
