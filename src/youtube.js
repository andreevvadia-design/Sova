(()=>{
  if(!['youtube.com','www.youtube.com','m.youtube.com','music.youtube.com','youtube-nocookie.com','www.youtube-nocookie.com'].includes(location.hostname))return;
  if(window.__sovaYouTube)return;
  const css=document.createElement('style');
  css.textContent=`
    ytd-ad-slot-renderer,ytm-ad-slot-renderer,ytd-display-ad-renderer,
    ytd-promoted-sparkles-web-renderer,ytd-promoted-video-renderer,
    ytd-in-feed-ad-layout-renderer,ytd-banner-promo-renderer,
    ytd-masthead-ad-v3-renderer,ytd-primetime-promo-renderer,
    ytd-action-companion-ad-renderer,ytd-companion-slot-renderer,
    ytd-video-masthead-ad-v3-renderer,ytd-player-legacy-desktop-watch-ads-renderer,
    ytd-rich-item-renderer:has(ytd-ad-slot-renderer),
    ytd-rich-section-renderer:has(ytd-display-ad-renderer),
    ytm-rich-item-renderer:has(ytm-ad-slot-renderer),
    #masthead-ad,#player-ads,#panels ytd-engagement-panel-section-list-renderer[target-id="engagement-panel-ads"],
    .ytp-ad-overlay-container,.ytp-ad-image-overlay,.ytp-ad-overlay-slot,
    .ytp-ad-player-overlay-flyout-cta,.ytp-ad-action-interstitial-background,
    .ytp-ad-persistent-progress-bar-container,.ytp-ad-companion-slot,
    .ytp-ad-pause-overlay,.ytp-ad-pause-overlay-container{
      display:none!important
    }
  `;
  const skipSelector=[
    'button.ytp-skip-ad-button','button.ytp-ad-skip-button-modern',
    'button.ytp-ad-skip-button','.ytp-ad-skip-button-container button',
    'button.ytp-ad-skip-button-slot','.ytp-ad-skip-button-slot button',
    '.ytp-ad-skip-button-modern[role="button"]','.ytp-skip-ad-button[role="button"]'
  ].join(',');
  const adSelector='.html5-video-player.ad-showing,.html5-video-player.ad-interrupting';
  let running=false,timer=0,current=null,touched=null,clicked=null,lastClick=0;
  function visible(el){
    if(el.disabled||el.closest('[hidden],[aria-hidden="true"],[aria-disabled="true"]'))return false;
    return el.checkVisibility?el.checkVisibility({opacityProperty:true,visibilityProperty:true}):
      el.getClientRects().length>0&&getComputedStyle(el).visibility!=='hidden';
  }
  function restore(){
    if(!touched)return;
    const {video,muted,rate}=touched;touched=null;
    video.removeEventListener('emptied',restore);
    video.removeEventListener('loadedmetadata',restore);
    if(video.muted&&!muted)video.muted=false;
    if(video.playbackRate===8)video.playbackRate=rate;
  }
  function check(){
    timer=0;
    if(!running)return;
    if(!css.isConnected&&document.documentElement)(document.head||document.documentElement).append(css);
    const player=document.querySelector(adSelector);
    if(player!==current){restore();clicked=null;current=player}
    if(!player)return;
    const skip=Array.from(player.querySelectorAll(skipSelector)).find(visible);
    if(skip){
      if(touched&&touched.src!==touched.video.currentSrc)restore();
      if(clicked!==skip||performance.now()-lastClick>1000){
        clicked=skip;lastClick=performance.now();skip.click();
      }
    }else{
      const video=player.querySelector('video.html5-main-video');
      // Only a distinct ad clip with a visible ad label may be accelerated.
      const marked=Array.from(player.querySelectorAll('.ytp-ad-text,.ytp-ad-simple-ad-badge,.ytp-ad-preview-text,.ytp-ad-duration-remaining')).some(visible);
      if(touched&&(touched.video!==video||touched.src!==video.currentSrc||!marked))restore();
      if(!touched&&marked&&video&&video.currentSrc&&video.duration>0&&video.duration<=180&&Number.isFinite(video.duration)){
        touched={video,src:video.currentSrc,muted:video.muted,rate:video.playbackRate};
        video.addEventListener('loadedmetadata',restore);
        video.addEventListener('emptied',restore);
        video.muted=true;
        try{video.playbackRate=8}catch{}
      }
    }
    if(!timer)timer=setTimeout(check,240);
  }
  function schedule(){
    if(!running||timer)return;
    timer=setTimeout(check,30);
  }
  const changes=new MutationObserver(records=>{
    if(current&&(!current.isConnected||!current.matches(adSelector))){restore();clicked=null;current=null;clearTimeout(timer);timer=0}
    if(timer)return;
    for(const record of records){
      if(record.type==='attributes'&&!record.target.classList.contains('html5-video-player'))continue;
      if(record.type==='childList'&&css.isConnected&&!Array.from(record.addedNodes).some(el=>el.nodeType===1&&(el.matches(adSelector)||el.querySelector(adSelector))))continue;
      schedule();break;
    }
  });
  function enable(on){
    if(running===on){if(on&&!css.isConnected)schedule();return;}
    running=on;
    if(on){
      changes.observe(document,{subtree:true,childList:true,attributes:true,attributeFilter:['class']});
      check();
    }else{
      changes.disconnect();clearTimeout(timer);timer=0;current=null;clicked=null;restore();css.remove();
    }
  }
  window.__sovaYouTube=enable;
  window.addEventListener('pagehide',restore);
  const ready=()=>window.ipc.postMessage('sova-yt-ready');window.addEventListener('pageshow',ready);ready();
})();
