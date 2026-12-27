use super::*;
pub fn confirmed(view: &WebView) -> bool {
    use windows::core::{Interface, BOOL};
    let mut enabled = BOOL::default();
    unsafe {
        view.webview()
            .cast::<ICoreWebView2_13>()
            .and_then(|v| v.Profile())
            .and_then(|profile| profile.IsInPrivateModeEnabled(&mut enabled))
            .is_ok()
            && enabled.as_bool()
    }
}
#[test]
#[ignore = "requires Windows WebView2"]
fn offline_window_transfer() {
    use tao::platform::windows::EventLoopBuilderExtWindows;
    let events = EventLoopBuilder::<Msg>::with_user_event()
        .with_any_thread(true)
        .build();
    let win = WindowBuilder::new()
        .with_decorations(false)
        .with_visible(false)
        .build(&events)
        .unwrap();
    fullscreen::check_native_window(&win);
    let dir = tempfile::tempdir().unwrap();
    let mut ctx = WebContext::new(Some(dir.path().to_owned()));
    let (tx, rx) = std::sync::mpsc::channel();
    let v = WebViewBuilder::new_with_web_context(&mut ctx)
        .with_incognito(true)
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_ipc_handler(move |req| {
            let _ = tx.send(req.body().clone());
        })
        .build_as_child(&win)
        .unwrap();
    assert!(confirmed(&v));
    v.load_html("<script>window.ipc.postMessage('ready')</script>")
        .unwrap();
    assert_eq!(webview2_com::wait_with_pump(rx).unwrap(), "ready");
    let second = WindowBuilder::new()
        .with_visible(false)
        .build(&events)
        .unwrap();
    let script = |code: &str| {
        let (sender, receiver) = std::sync::mpsc::channel();
        v.evaluate_script_with_callback(code, move |value| {
            let _ = sender.send(value);
        })
        .unwrap();
        webview2_com::wait_with_pump(receiver).unwrap()
    };
    assert_eq!(script("window.field=document.body.appendChild(document.createElement('input'));field.value='draft';window.player=document.createElement('video');player.currentTime=1191;true"),"true");
    v.reparent(second.hwnd()).unwrap();
    assert_eq!(
        script("[field.value,player.currentTime]"),
        r#"["draft",1191]"#
    );
    v.reparent(win.hwnd()).unwrap();
    assert_eq!(script("field.isConnected"), "true");
    let mut ctx2 = WebContext::new(Some(dir.path().join("Shell")));
    let shell = WebViewBuilder::new_with_web_context(&mut ctx2)
        .with_ipc_handler(|_| {})
        .build_as_child(&win)
        .unwrap();
    check_shell(&shell);
    let (tx, rx) = std::sync::mpsc::channel();
    downloads::clear_native(&shell, move |ok| {
        let _ = tx.send(ok);
    })
    .unwrap();
    assert!(webview2_com::wait_with_pump(rx).unwrap());
    crate::manager::smoke(&win, &events, dir.path());
    shell.set_bounds(rect(1280., 850., 0.)).unwrap();
    appearance::smoke(&shell);
    if std::env::var_os("SOVA_YOUTUBE_SMOKE").is_some() {
        youtube::smoke(&win, &events, dir.path());
    }
}

#[cfg(test)]
fn check_shell(v: &WebView) {
    fn run(v: &WebView, html: &str, script: &str) {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut token = 0;
        unsafe {
            v.webview()
                .add_NavigationCompleted(
                    &webview2_com::NavigationCompletedEventHandler::create(Box::new(
                        move |_, _| {
                            let _ = tx.send(());
                            Ok(())
                        },
                    )),
                    &mut token,
                )
                .unwrap();
        }
        v.load_html(html).unwrap();
        webview2_com::wait_with_pump(rx).unwrap();
        unsafe {
            v.webview().remove_NavigationCompleted(token).unwrap();
        }
        let (tx, rx) = std::sync::mpsc::channel();
        v.evaluate_script_with_callback(script, move |s| {
            let _ = tx.send(s);
        })
        .unwrap();
        let result = webview2_com::wait_with_pump(rx).unwrap();
        assert_eq!(result, "true", "length={}", html.len());
    }
    run(
        v,
        &shell_html(),
        r#"(()=>{try{
        configure({color:0,motion:false,owl3d:false,tiles:true,statusLine:true});
        const draw=(url,incog=false)=>render([['Test',url,3,false,false,incog,true]],0,true,0,false);
        const searchURL='https://www.google.com/search?q=hello+world';
        draw(searchURL);
        const bar=get('bar');
        if(bar.value!=='Поиск · hello world')return 'search display';
        bar.focus();if(bar.value!==searchURL)return 'url copy';
        bar.blur();if(bar.value!=='Поиск · hello world')return 'query restore';
        if(searchInfo('https://accounts.google.com/')||searchInfo('https://www.google.com.evil.example/search?q=hello')||searchInfo('https://abc@www.google.com/search?q=hello'))return 'origin';
        if(searchInfo(searchURL+'&udm=50')?.mode!=='Режим ИИ')return 'ai caption';
        if(/google|гугл/i.test(get('prefs').textContent))return 'settings brand';
        if(libraryTitle({title:'Example - Google Search',url:searchURL},searchInfo(searchURL))!=='Example')return 'library brand';
        if(searchInfo('https://www.google.com/webhp')?.caption!=='Поиск Sova')return 'home';
        configure({color:0,motion:false,owl3d:false,tiles:true,statusLine:true,searchStyle:false});
        if(bar.value!==searchURL)return 'disabled style';
        configure({color:0,motion:false,owl3d:false,tiles:true,statusLine:true,searchStyle:true});
        draw('https://example.org/');paintStars([{title:'Sample',url:'https://example.org/'}]);if(get('starItems').children.length!==1)return 'bar';
        if(get('star').hidden||get('star').getAttribute('aria-pressed')!=='true')return 'star';
        draw('sova://bookmarks');shelf.draw('bookmarks',[{url:'https://example.org',title:'Example',time:1}]);
        if(get('shelf').hidden||!get('entries').querySelector('.entry'))return 'shelf';
        draw('sova://history');shelf.draw('history',[{url:'https://example.org',title:'Example',time:1}]);
        if(!document.querySelector('#entries time'))return 'time';
        draw('sova://downloads');if(getComputedStyle(get('downloads')).display==='none')return 'files';
        const clear=document.querySelector('[data-transfer="clear"]');
        showDownloads([{id:1,state:'done',name:'file.txt',path:'',source:'site',bytes:12,total:12,time:0}]);
        get('findFile').value='missing';paintFiles();if(clear.disabled)return 'hidden download';
        historyCleared();showDownloads([]);if(!clear.disabled||get('findFile').value)return 'clear downloads';
        showInstalled([{name:'Example',folder:'example',enabled:true,version:'1',launch:'popup',options:'options',side:'side',permissions:[],optional:[]}],'');
        const controls=get('manageList').textContent;
        if(!controls.includes('Настройки')||!controls.includes('Боковая панель'))return 'extension controls';
        draw('',true);if(getComputedStyle(get('privateMark')).display==='none')return 'private';
        draw('');
        render([['Test','',4,false,false,false,false]],0,true,0,false);
        if(document.activeElement!==get('query'))return 'focus';
        for(const field of [get('query'),get('bar')]){
         field.focus();field.value='ю';field.dispatchEvent(new Event('input'));
         if(!get('acResults').hidden)return 'placeholder';ac.receive(ac.ticket-1,['stale']);if(!get('acResults').hidden)return 'stale';ac.receive(ac.ticket,['ютуб','ютюб']);if(get('acResults').hidden)return 'missing';
         field.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowDown'}));
         if(field.value!=='ютуб')return 'arrow';
         field.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape'}));
         if(!get('acResults').hidden||field.value!=='ю')return ['esc',field.id,field.value,get('acResults').hidden];
        }
        updateStatus({current:'0.1.10',version:'0.2.0',state:'offer',popup:false});if(!get('updateStatus').textContent.includes('0.2.0'))return 'update';return get('tabs').children.length===1
    }catch(e){return String(e)}})()"#,
    );
    run(
        v,
        include_str!("menu.html"),
        r#"(()=>{try{init('red',125,true,true,true);return get('zoomReset').textContent==='125%'&&!get('restore').disabled&&get('pinTab').textContent.includes('Открепить')}catch(e){return String(e)}})()"#,
    );
    run(
        v,
        include_str!("suggest.html"),
        r#"(()=>{draw(['ю','ютуб'],1,5);return document.querySelector('.chosen').textContent==='ютуб'})()"#,
    );
    run(
        v,
        include_str!("volume.html"),
        r#"(()=>{draw(230,'red');return document.querySelector('output').textContent==='230%'})()"#,
    );
    run(v,"<video></video>",&format!("{};(()=>{{const v=document.querySelector('video');v.volume=0.8;window.__sovaVolume(25);if(v.volume!==0.25)return false;window.__sovaVolume(100);return Math.abs(v.volume-0.8)<0.001}})()",include_str!("volume.js")));
    run(v,"<audio src='data:audio/wav;base64,UklGRigAAABXQVZFZm10IBAAAAABAAEAQB8AAEAfAAABAAgAZGF0YQQAAACAgICA'></audio>",&format!("{};(()=>{{let gain;const original=AudioContext.prototype.createGain;AudioContext.prototype.createGain=function(){{gain=original.call(this);return gain}};if(window.__sovaVolume(200)!=='boost'||gain.gain.value!==2)return false;window.__sovaVolume(100);return gain.gain.value===1}})()",include_str!("volume.js")));
    run(
        v,
        include_str!("recent.html"),
        r#"(()=>{draw([], 'red', true);if(clearHistory.disabled)return false;draw([], 'red',false);return clearHistory.disabled})()"#,
    );
    let fixture = format!(
        r#"<!doctype html><body>
    <ytd-rich-item-renderer id="promo"><ytd-ad-slot-renderer>Ad</ytd-ad-slot-renderer></ytd-rich-item-renderer>
    <ytd-rich-item-renderer id="normal">Video</ytd-rich-item-renderer>
    <div id="movie" class="html5-video-player">
      <video class="html5-main-video"></video><span class="ytp-ad-text">Ad</span>
      <button class="ytp-skip-ad-button">Skip</button>
    </div><script>{}</script>"#,
        include_str!("youtube.js").replace("location.hostname", "'www.youtube.com'")
    );
    run(
        v,
        &fixture,
        r#"(()=>{try{
        const movie=document.getElementById('movie'),skip=movie.querySelector('button'),video=movie.querySelector('video');
        let clicks=0;skip.onclick=()=>clicks++;
        const enabled=window.__sovaYouTube;
        enabled(true);
        if(getComputedStyle(document.getElementById('promo')).display!=='none'||getComputedStyle(document.getElementById('normal')).display==='none'||clicks!==0)return 'feed';
        enabled(false);movie.classList.add('ad-showing');enabled(true);
        if(clicks!==1)return 'skip';
        enabled(false);skip.disabled=true;video.playbackRate=1.5;
        Object.defineProperty(video,'duration',{value:30});Object.defineProperty(video,'currentSrc',{value:'test-ad'});
        enabled(true);if(!video.muted||video.playbackRate!==8)return 'ad';
        enabled(false);if(video.muted||video.playbackRate!==1.5||video.currentTime!==0)return 'restore';
        movie.classList.remove('ad-showing');enabled(true);
        return !video.muted&&video.playbackRate===1.5&&video.currentTime===0&&clicks===1
    }catch(e){return String(e)}})()"#,
    );
    run(v,&shell_html(),r#"(()=>{configure({color:0,motion:false,owl3d:false});
        flyDownload();
        if(document.querySelector('.file-flight'))return 'motion disabled';
        if(!reduced.matches){
            configure({color:0,motion:true,owl3d:false,tiles:true,statusLine:true});
            flyDownload();
            const file=document.querySelector('.file-flight');
            if(!file||file.getAnimations().length!==1)return 'missing download animation';
            file.getAnimations()[0].finish();
            configure({color:0,motion:false,owl3d:false,tiles:true,statusLine:true});
        }
        return true})()"#);

}
