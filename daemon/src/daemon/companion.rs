//
// Personal and Educational Free License (PEF License / PEFL)
// Version 1.0 - 2026-05-26
// Copyright (c) 2026 Rubens Rainelli
//
// Contact Details:
//   Email: rubens@rainelli.it
//   GitHub: https://github.com/RubensRainelli/
//   Tel: (+39) 342 811 5882
//
// daemon/src/daemon/companion.rs — companion "pixel stream" per l'editor.
//
// Le layer Noctalia 5.8.0 non espongono coordinate del puntatore nei
// callback delle zone, ma `ui.pixelStream` (plugin_api 40) SÌ: i suoi
// callback onPointerMove/onPointerDown/onPointerUp/onRightClick ricevono
// (x, y) normalizzati 0..1 sul frame. Il prezzo: il controllo mostra i
// frame di un "companion process" che parla un protocollo su socket UNIX
// (SOCK_SEQPACKET, messaggi = sequenze di u32 little-endian, buffer frame
// come memfd via SCM_RIGHTS).
//
// Questo modulo È quel companion: il daemon resta in ascolto su
// `$XDG_RUNTIME_DIR/umbriel-fz-editor.sock` (override `UMBRIEL_FZ_EDITOR_SOCK`)
// e risponde a ogni REQUEST con un frame RGBA trasparente (640×360, alpha=0):
// il controllo diventa una superficie input invisibile sopra le zone, e il
// plugin editor.luau disegna sopra (linea del mouse, ecc.) con i nodi ui.*.
//
// Protocollo (docs.noctalia.dev v5.8.0, sezione "Pixel streams"):
//   Noctalia → companion: HELLO [1, version]  (chiudi se version ≠ 1)
//   Noctalia → companion: REQUEST [2, 0]      (pronto per il frame successivo)
//   companion → Noctalia: BUFFER [1, id, w, h] + 1 fd (memfd sigillato)
//   companion → Noctalia: FRAME  [2, id]       (mostra quel buffer)
//
use std::io::{Read, Write};
use std::os::unix::io::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

/// Dimensione del frame inviato (px). Basta una risoluzione qualsiasi:
/// il controllo lo scala al proprio width×height e i pixel sono trasparenti.
const FRAME_W: u32 = 640;
const FRAME_H: u32 = 360;

/// Percorso del socket del companion (stessa convenzione del socket
/// principale: $XDG_RUNTIME_DIR, override via ambiente).
pub fn socket_path() -> PathBuf {
    if let Ok(p) = std::env::var("UMBRIEL_FZ_EDITOR_SOCK") {
        if !p.is_empty() {
            return PathBuf::from(p);
        }
    }
    let xdg = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
    PathBuf::from(xdg).join("umbriel-fz-editor.sock")
}

/// Crea un memfd con un frame RGBA trasparente (tutti gli zeri:
/// alpha=0 → il controllo resta invisibile ma attivo). Sigillato contro
/// shrinking come da protocollo. Ritorna il fd (da passing via SCM_RIGHTS).
fn make_transparent_buffer() -> std::io::Result<i32> {
    let fd = unsafe { libc::memfd_create(b"fz-editor-frame\0".as_ptr() as *const libc::c_char, libc::MFD_ALLOW_SEALING) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    let size = (FRAME_W as i64) * (FRAME_H as i64) * 4;
    if unsafe { libc::ftruncate(fd, size) } != 0 {
        let e = std::io::Error::last_os_error();
        unsafe { libc::close(fd) };
        return Err(e);
    }
    if unsafe { libc::fcntl(fd, libc::F_ADD_SEALS, libc::F_SEAL_SHRINK) } < 0 {
        // Non fatale: il seal è solo un'ottimizzazione di sicurezza.
        crate::log::warn(&format!("companion: F_ADD_SEALS fallito: {}", std::io::Error::last_os_error()));
    }
    Ok(fd)
}

/// Invia un messaggio senza fd: sequenza di u32 little-endian.
fn send_u32s(stream: &mut UnixStream, vals: &[u32]) -> std::io::Result<()> {
    let mut buf: Vec<u8> = Vec::with_capacity(vals.len() * 4);
    for v in vals {
        buf.extend_from_slice(&v.to_le_bytes());
    }
    stream.write_all(&buf)?;
    Ok(())
}

/// Invia BUFFER [1, id, w, h] allegando il memfd `fd` via SCM_RIGHTS.
fn send_buffer(stream: &UnixStream, id: u32, w: u32, h: u32, fd: i32) -> std::io::Result<()> {
    let mut payload: Vec<u8> = Vec::with_capacity(16);
    payload.extend_from_slice(&1u32.to_le_bytes());
    payload.extend_from_slice(&id.to_le_bytes());
    payload.extend_from_slice(&w.to_le_bytes());
    payload.extend_from_slice(&h.to_le_bytes());

    // cmsghdr per un solo fd: CMSG_SPACE(4) sta in 64 byte su ogni arch.
    let mut cmsg_storage: [u8; 64] = [0; 64];
    let cmsg_len = unsafe { libc::CMSG_SPACE(std::mem::size_of::<libc::c_int>() as libc::c_uint) } as usize;

    unsafe {
        let mut iov: libc::iovec = libc::iovec {
            iov_base: payload.as_mut_ptr() as *mut libc::c_void,
            iov_len: payload.len(),
        };
        let mut hdr: libc::msghdr = std::mem::zeroed();
        hdr.msg_iov = &mut iov;
        hdr.msg_iovlen = 1;
        hdr.msg_control = cmsg_storage.as_mut_ptr() as *mut libc::c_void;
        hdr.msg_controllen = cmsg_len;

        let cmsghdr = libc::CMSG_FIRSTHDR(&mut hdr);
        if cmsghdr.is_null() {
            return Err(std::io::Error::new(std::io::ErrorKind::Other, "CMSG_FIRSTHDR nullo"));
        }
        (*cmsghdr).cmsg_len = libc::CMSG_LEN(std::mem::size_of::<libc::c_int>() as libc::c_uint) as usize;
        (*cmsghdr).cmsg_level = libc::SOL_SOCKET;
        (*cmsghdr).cmsg_type = libc::SCM_RIGHTS;
        let data = libc::CMSG_DATA(cmsghdr) as *mut libc::c_int;
        *data = fd;

        let ret = libc::sendmsg(stream.as_raw_fd(), &hdr, libc::MSG_NOSIGNAL);
        if ret < 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}

/// Gestisce una connessione: legge i messaggi, risponde alle REQUEST con
/// BUFFER+FRAME alternando due memfd trasparenti.
fn handle_conn(mut stream: UnixStream) {
    let mut bufs = [0i32; 2];
    for slot in bufs.iter_mut() {
        match make_transparent_buffer() {
            Ok(fd) => *slot = fd,
            Err(e) => {
                crate::log::warn(&format!("companion: memfd non creati: {}", e));
                return;
            }
        }
    }
    let mut next_id: u32 = 0;
    let mut buf = [0u8; 64];
    // SOCK_SEQPACKET: ogni read() consegna un messaggio intero.
    let mut reader = stream.try_clone().expect("try_clone");
    loop {
        match reader.read(&mut buf) {
            Ok(0) => break, // peer chiuso
            Ok(n) => {
                if n < 4 {
                    continue; // messaggio malformato: ignora
                }
                let msg_type = u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]);
                if msg_type == 1 {
                    // HELLO [1, version]: chiudi se non parliamo la v1.
                    if n >= 8 {
                        let version = u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]);
                        if version != 1 {
                            crate::log::warn(&format!("companion: HELLO con versione inattesa {}", version));
                            break;
                        }
                    }
                } else if msg_type == 2 {
                    // REQUEST [2, 0]: pronto per il frame successivo.
                    let id = next_id;
                    next_id = 1 - next_id;
                    if let Err(e) = send_buffer(&stream, id, FRAME_W, FRAME_H, bufs[id as usize]) {
                        crate::log::warn(&format!("companion: send_buffer: {}", e));
                        break;
                    }
                    if let Err(e) = send_u32s(&mut stream, &[2, id]) {
                        crate::log::warn(&format!("companion: send FRAME: {}", e));
                        break;
                    }
                }
                // Altri tipi di messaggio: ignora (il protocollo non ne
                // prevede altri dal companion... cioè verso il companion).
            }
            Err(e) => {
                // EOF/errore: la connessione è finita (Noctalia riconnette).
                let _ = e;
                break;
            }
        }
    }
    for fd in bufs {
        unsafe { libc::close(fd) };
    }
}

/// Avvia il listener del companion in un thread dedicato (non blocca).
/// In caso di errore di bind riprova ogni secondo (il socket potrebbe essere
/// occupato da un'istanza precedente in chiusura).
pub fn start(path: PathBuf) {
    std::thread::Builder::new()
        .name("fz-editor-companion".into())
        .spawn(move || {
            loop {
                let _ = std::fs::remove_file(&path);
                // Il protocollo pixel-stream exige SOCK_SEQPACKET (messaggi
                // discreti): std::os::unix::net::UnixListener fa solo
                // SOCK_STREAM, quindi il socket è creato via libc.
                let fd = unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC, 0) };
                if fd < 0 {
                    crate::log::warn(&format!("companion: socket(): {}", std::io::Error::last_os_error()));
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    continue;
                }
                let path_str = path.to_string_lossy();
                let src = path_str.as_bytes();
                let mut addr: libc::sockaddr_un = unsafe { std::mem::zeroed() };
                addr.sun_family = libc::AF_UNIX as libc::sa_family_t;
                if src.len() + 1 > addr.sun_path.len() {
                    crate::log::warn(&format!("companion: path troppo lungo: {}", path_str));
                    unsafe { libc::close(fd) };
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    continue;
                }
                unsafe {
                    std::ptr::copy_nonoverlapping(src.as_ptr() as *const libc::c_char, addr.sun_path.as_mut_ptr(), src.len());
                }
                // Lunghezza standard per bind su sockaddr_un: family + path + NUL.
                let addr_len = (std::mem::size_of::<libc::sa_family_t>() + src.len() + 1) as libc::socklen_t;
                let bind_res = unsafe {
                    libc::bind(fd, &addr as *const libc::sockaddr_un as *const libc::sockaddr, addr_len)
                };
                if bind_res != 0 {
                    crate::log::warn(&format!(
                        "companion: bind di {} fallito: {}",
                        path.display(),
                        std::io::Error::last_os_error()
                    ));
                    unsafe { libc::close(fd) };
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    continue;
                }
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
                if unsafe { libc::listen(fd, 4) } != 0 {
                    crate::log::warn(&format!("companion: listen(): {}", std::io::Error::last_os_error()));
                    unsafe { libc::close(fd) };
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    continue;
                }
                crate::log::info(&format!("companion editor in ascolto su {}", path.display()));
                // Accept loop: ogni connessione in un thread proprio.
                loop {
                    let conn = unsafe { libc::accept(fd, std::ptr::null_mut(), std::ptr::null_mut()) };
                    if conn < 0 {
                        break; // accept fallito: re-bind
                    }
                    use std::os::unix::io::FromRawFd;
                    let stream = unsafe { std::os::unix::net::UnixStream::from_raw_fd(conn) };
                    std::thread::Builder::new()
                        .name("fz-editor-conn".into())
                        .spawn(move || handle_conn(stream))
                        .ok();
                }
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        })
        .ok();
}
