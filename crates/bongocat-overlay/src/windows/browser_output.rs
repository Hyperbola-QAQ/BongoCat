//! A loopback browser source for a capture client running on the same machine.
use crate::{OverlayError, cover::CapturedFrame};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[path = "preview_matroska.rs"]
mod preview_matroska;

pub(crate) struct BrowserOutput {
    frames: Option<SyncSender<CapturedFrame>>,
    connected: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl BrowserOutput {
    pub(crate) fn bind(port: u16, fps: u16) -> Result<Self, OverlayError> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .and_then(|socket| {
                socket.set_nonblocking(true)?;
                Ok(socket)
            })
            .map_err(|e| OverlayError::new(format!("bind preview listener: {e}")))?;
        let (frames, receiver) = sync_channel(1);
        let connected = Arc::new(AtomicBool::new(false));
        let active = connected.clone();
        let worker = thread::Builder::new()
            .name("cat-browser-output".into())
            .spawn(move || {
                loop {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let _ = serve(&mut stream, port, fps, &receiver, &active);
                            active.store(false, Ordering::Release);
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            if matches!(
                                receiver.recv_timeout(Duration::from_millis(50)),
                                Err(RecvTimeoutError::Disconnected)
                            ) {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
            })
            .map_err(|e| OverlayError::new(format!("start preview worker: {e}")))?;
        Ok(Self {
            frames: Some(frames),
            connected,
            worker: Some(worker),
        })
    }

    pub(crate) fn connected(&self) -> bool {
        self.connected.load(Ordering::Acquire)
    }

    pub(crate) fn submit(&self, frame: CapturedFrame) {
        if let Some(sender) = &self.frames {
            let _ = sender.try_send(frame);
        }
    }
}

impl Drop for BrowserOutput {
    fn drop(&mut self) {
        self.frames.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn serve(
    stream: &mut TcpStream,
    port: u16,
    fps: u16,
    frames: &Receiver<CapturedFrame>,
    active: &AtomicBool,
) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(1)))?;
    stream.set_write_timeout(Some(Duration::from_secs(1)))?;
    let mut reader = BufReader::new(stream.try_clone()?).take(4096);
    let mut request = String::new();
    reader.read_line(&mut request)?;
    let expected_host = format!("127.0.0.1:{port}");
    let mut allowed = false;
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return Ok(());
        }
        if line == "\r\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("host")
        {
            allowed = value.trim() == expected_host;
        }
    }
    if !allowed {
        return Ok(());
    }
    match request.split_whitespace().take(2).collect::<Vec<_>>().as_slice() {
        ["GET", "/cat.mkv"] => {
            stream.set_nodelay(true)?;
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: video/x-matroska\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n")?;
            active.store(true, Ordering::Release);
            let Ok(first) = frames.recv() else { return Ok(()) };
            let origin = Instant::now();
            let size = first.dimensions();
            preview_matroska::header(stream, size, fps)?;
            preview_matroska::frame(stream, 0, first.pixels())?;
            while let Ok(frame) = frames.recv() {
                // Geometry belongs to the track header. Reopen the stream on a resize.
                if frame.dimensions() != size { break; }
                preview_matroska::frame(stream, origin.elapsed().as_millis() as u64, frame.pixels())?;
            }
            Ok(())
        }
        ["GET", "/"] => stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n<!doctype html><style>html,body,img{margin:0;width:100%;height:100%;object-fit:contain;background:transparent}</style><img src='/frames'>"),
        ["GET", path @ ("/frames" | "/cat.png")] => {
            let multipart = *path == "/frames";
            if multipart {
                stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: multipart/x-mixed-replace; boundary=catframe\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n")?;
            } else {
                stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n")?;
            }
            active.store(true, Ordering::Release);
            while let Ok(frame) = frames.recv() {
                let png = frame.preview_png().map_err(std::io::Error::other)?;
                if multipart {
                    write!(stream, "--catframe\r\nContent-Type: image/png\r\nContent-Length: {}\r\n\r\n", png.len())?;
                }
                stream.write_all(&png)?;
                if multipart {
                    stream.write_all(b"\r\n")?;
                }
            }
            Ok(())
        }
        _ => stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn subscriber_receives_transparent_png_and_shutdown_closes_the_stream() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let output = BrowserOutput::bind(port, 30).unwrap();
        let mut client = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        write!(
            client,
            "GET /frames HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"
        )
        .unwrap();
        let deadline = Instant::now() + Duration::from_secs(2);
        while !output.connected() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(2));
        }
        let input = [0, 0, 0, 0, 0, 0, 255, 255];
        output.submit(CapturedFrame::from_premultiplied_bgra(&input, 8, 2, 1).unwrap());
        drop(output);
        let mut response = Vec::new();
        client.read_to_end(&mut response).unwrap();
        let signature = b"\x89PNG\r\n\x1a\n";
        let pos = response
            .windows(signature.len())
            .position(|bytes| bytes == signature)
            .unwrap();
        let image = image::load_from_memory(&response[pos..])
            .unwrap()
            .into_rgba8();
        assert_eq!(image.as_raw(), &[0, 0, 0, 0, 255, 0, 0, 255]);
    }
}
