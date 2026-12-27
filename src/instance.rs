use rsa::rand_core::{OsRng, RngCore};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    net::{Ipv4Addr, TcpListener, TcpStream},
    path::Path,
    time::Duration,
};

const WAIT: Duration = Duration::from_secs(2);
#[link(name = "user32")]
extern "system" {
    fn AllowSetForegroundWindow(pid: u32) -> i32;
}

// The profile lock is released by Windows even after a crash. Only a
// per-session endpoint and random authentication values are saved, never URLs.
pub fn route(
    root: &Path,
    link: Option<String>,
    dispatch: impl Fn(String) -> bool + Send + 'static,
) -> io::Result<bool> {
    fs::create_dir_all(root)?;
    let guard = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(root.join("instance.lock"))?;
    let info = root.join("instance.json");
    for attempt in 0..60 {
        match guard.try_lock() {
            Ok(()) => break,
            Err(std::fs::TryLockError::Error(e)) => return Err(e),
            Err(std::fs::TryLockError::WouldBlock) => {
                if attempt == 59 {
                    return Ok(false);
                }
                let Some(url) = link.as_ref() else {
                    return Ok(false);
                };
                if let Ok(data) = fs::read(&info) {
                    if let Ok((port, pid, keys)) =
                        serde_json::from_slice::<(u16, u32, [u8; 32])>(&data)
                    {
                        if let Ok(mut s) =
                            TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), WAIT)
                        {
                            s.set_read_timeout(Some(WAIT))?;
                            s.set_write_timeout(Some(WAIT))?;
                            s.write_all(&keys[..16])?;
                            let mut reply = [0; 16];
                            s.read_exact(&mut reply)?;
                            if reply != keys[16..] {
                                return Ok(false);
                            }
                            unsafe {
                                AllowSetForegroundWindow(pid);
                            }
                            s.write_all(&(url.len() as u32).to_le_bytes())?;
                            s.write_all(url.as_bytes())?;
                            let mut ack = [0];
                            s.read_exact(&mut ack)?;
                            return Ok(ack == [1]);
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(40));
                continue;
            }
        }
    }
    // Never claim an existing endpoint after a timed out startup.

    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let mut keys = [0; 32];
    OsRng.fill_bytes(&mut keys);
    fs::write(
        info,
        serde_json::to_vec(&(listener.local_addr()?.port(), std::process::id(), keys))?,
    )?;
    std::thread::spawn(move || {
        let _guard = guard;
        for mut s in listener.incoming().flatten() {
            let _ = receive(&mut s, &keys, &dispatch);
        }
    });
    Ok(false)
}
fn receive(
    s: &mut TcpStream,
    keys: &[u8; 32],
    dispatch: &impl Fn(String) -> bool,
) -> io::Result<()> {
    s.set_read_timeout(Some(WAIT))?;
    s.set_write_timeout(Some(WAIT))?;
    let mut proof = [0; 16];
    s.read_exact(&mut proof)?;
    if proof != keys[..16] {
        return Ok(());
    }
    s.write_all(&keys[16..])?;
    let mut length = [0; 4];
    s.read_exact(&mut length)?;
    let n = u32::from_le_bytes(length) as usize;
    if n > 131072 {
        return Ok(());
    }
    let mut data = vec![0; n];
    s.read_exact(&mut data)?;
    let ok = String::from_utf8(data).is_ok_and(|url| super::http(&url) && dispatch(url));
    s.write_all(&[ok as u8])
}

#[test]
fn routes_only_external_http_to_original_window_process() {
    let root = tempfile::tempdir().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    assert!(!route(root.path(), None, move |s| tx.send(s).is_ok()).unwrap());
    for url in [
        "https://example.org/a?x=1&y=2#test",
        "http://localhost/тест",
    ] {
        assert!(route(root.path(), Some(url.to_string()), |_| false).unwrap());
        assert_eq!(rx.recv_timeout(WAIT).unwrap(), url);
    }
    assert!(!route(root.path(), Some("javascript:void(0)".into()), |_| false).unwrap());
    assert!(rx.try_recv().is_err());
}
