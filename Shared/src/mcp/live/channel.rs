//! Local transport only. Only a port and two disposable random credentials go
//! into app support. The owner of the window alone services requests.
use super::*;
use std::{
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
const TIME: Duration = Duration::from_secs(4);
type Key = [u8; 34];
fn address(key: &Key) -> SocketAddr {
    (Ipv4Addr::LOCALHOST, u16::from_be_bytes([key[0], key[1]])).into()
}
fn configure(s: &TcpStream) -> io::Result<()> {
    s.set_read_timeout(Some(TIME))?;
    s.set_write_timeout(Some(TIME))
}
fn marker(path: &Path) -> io::Result<Key> {
    let mut key = [0; 34];
    file_io::open_regular(path)?.read_exact(&mut key)?;
    Ok(key)
}
fn socket(key: &Key) -> io::Result<TcpStream> {
    let mut s = TcpStream::connect_timeout(&address(key), TIME)?;
    configure(&s)?;
    s.write_all(&key[2..18])?;
    let mut proof = [0; 16];
    s.read_exact(&mut proof)?;
    if key[18..] != proof {
        return Err(Error::other("Reconnect from Settings."));
    }
    Ok(s)
}
fn send(s: &mut TcpStream, data: &Value) -> io::Result<()> {
    let bytes = serde_json::to_vec(data)?;
    s.write_all(&(bytes.len() as u32).to_be_bytes())?;
    s.write_all(&bytes)
}
fn receive(s: &mut TcpStream, limit: usize) -> io::Result<Value> {
    let mut size = [0; 4];
    s.read_exact(&mut size)?;
    let len = u32::from_be_bytes(size) as usize;
    if len > limit {
        return Err(Error::other("Live message too large."));
    }
    let mut data = vec![0; len];
    s.read_exact(&mut data)?;
    Ok(serde_json::from_slice(&data)?)
}
pub(super) fn request(endpoint: &Path, data: &Value) -> io::Result<Value> {
    let key = marker(endpoint)
        .map_err(|_| Error::other("Open this file and enable MCP sharing in Settings."))?;
    let mut s = socket(&key)?;
    send(&mut s, data)?;
    let reply = receive(&mut s, 7 * MAX_SOURCE)?;
    if let Some(msg) = reply["error"].as_str() {
        return Err(Error::other(msg.to_owned()));
    }
    Ok(reply)
}
pub(super) struct Request {
    pub data: Value,
    pub reply: mpsc::Sender<Value>,
}
pub(super) struct Channel {
    path: PathBuf,
    key: Key,
    stop: Arc<AtomicBool>,
    pub incoming: mpsc::Receiver<Request>,
}
impl Drop for Channel {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if marker(&self.path).ok() == Some(self.key) {
            let _ = fs::remove_file(&self.path);
        }
        // Wake a blocked accept, without polling the GUI.
        let _ = TcpStream::connect_timeout(&address(&self.key), Duration::from_millis(80));
    }
}
fn respond(
    mut s: TcpStream,
    key: &Key,
    tx: &mpsc::Sender<Request>,
    ctx: &egui::Context,
) -> io::Result<()> {
    configure(&s)?;
    let mut proof = [0; 16];
    s.read_exact(&mut proof)?;
    if key[2..18] != proof {
        return Err(Error::other("Inactive connection."));
    }
    s.write_all(&key[18..])?;
    let data = receive(&mut s, 256 * 1024)?;
    let (reply, rx) = mpsc::channel();
    tx.send(Request { data, reply })
        .map_err(|_| Error::other("Closed."))?;
    ctx.request_repaint();
    let result = rx.recv_timeout(TIME).map_err(Error::other)?;
    send(&mut s, &result)
}

#[cfg(unix)]
fn random(bytes: &mut [u8]) -> io::Result<()> {
    fs::File::open("/dev/urandom")?.read_exact(bytes)
}
#[cfg(windows)]
fn random(bytes: &mut [u8]) -> io::Result<()> {
    #[link(name = "bcrypt")]
    unsafe extern "system" {
        fn BCryptGenRandom(
            algorithm: *mut std::ffi::c_void,
            buffer: *mut u8,
            len: u32,
            flags: u32,
        ) -> i32;
    }
    // BCRYPT_USE_SYSTEM_PREFERRED_RNG with a writable fixed-size buffer.
    if unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            bytes.as_mut_ptr(),
            bytes.len() as u32,
            2,
        )
    } < 0
    {
        return Err(Error::other("System RNG unavailable."));
    }
    Ok(())
}
pub(super) fn start(ctx: &egui::Context, path: PathBuf) -> io::Result<Channel> {
    let dir = path.parent().unwrap();
    if dir.is_symlink() {
        return Err(Error::other("Use the original settings directory."));
    }
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.recursive(true).create(dir)?;
    if path.try_exists()? {
        let old = marker(&path)?;
        if TcpStream::connect_timeout(&address(&old), Duration::from_millis(120)).is_ok() {
            return Err(Error::other("Already shared by another window."));
        }
        fs::remove_file(&path)?;
    }
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let mut key = [0; 34];
    key[..2].copy_from_slice(&listener.local_addr()?.port().to_be_bytes());
    random(&mut key[2..])?;
    let mut options = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut f = options.write(true).create_new(true).open(&path)?;
    let stop = Arc::new(AtomicBool::new(false));
    let (tx, incoming) = mpsc::channel();
    let channel = Channel {
        path,
        key,
        stop: stop.clone(),
        incoming,
    };
    f.write_all(&key)?;
    drop(f);
    let repaint = ctx.clone();
    // The window owns the channel and wakes the listener when it closes.
    thread::Builder::new()
        .name("Linje live".into())
        .spawn(move || {
            while let Ok((s, _)) = listener.accept() {
                if stop.load(Ordering::Acquire) {
                    break;
                }
                let _ = respond(s, &key, &tx, &repaint);
                if stop.load(Ordering::Acquire) {
                    break;
                }
            }
        })?;
    Ok(channel)
}
