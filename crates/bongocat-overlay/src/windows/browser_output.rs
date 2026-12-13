//! A loopback browser source for a capture client running on the same machine.
use crate::{OverlayError, cover::CapturedFrame};
use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[path = "preview_matroska.rs"]
mod preview_matroska;

pub(crate) struct BrowserOutput {
    frames: Arc<PreviewFrames>,
    worker: Option<JoinHandle<()>>,
}

// A slow player only needs the latest frame. The worker never holds the lock
// during encoding or socket I/O, and each subscription starts with an empty slot.
#[derive(Default)]
struct PreviewFrames {
    state: Mutex<PreviewState>,
    changed: Condvar,
}

#[derive(Default)]
struct PreviewState {
    socket: Option<TcpStream>,
    subscribed: bool,
    latest: Option<(CapturedFrame, u16)>,
    stopping: bool,
}

impl PreviewFrames {
    fn lock(&self) -> MutexGuard<'_, PreviewState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn submit(&self, frame: CapturedFrame, fps: u16) {
        let mut state = self.lock();
        if state.subscribed && !state.stopping {
            state.latest = Some((frame, fps));
            self.changed.notify_one();
        }
    }

    fn next(&self) -> Option<(CapturedFrame, u16)> {
        self.changed
            .wait_while(self.lock(), |state| {
                state.latest.is_none() && !state.stopping
            })
            .unwrap_or_else(PoisonError::into_inner)
            .latest
            .take()
    }

    fn disconnect(&self) {
        let mut state = self.lock();
        state.subscribed = false;
        state.latest = None;
        state.socket = None;
        self.changed.notify_one();
    }

    fn stop(&self) {
        let mut state = self.lock();
        state.stopping = true;
        self.changed.notify_one();
        // Let a reading player drain the last submitted frame. A stalled writer
        // or an incomplete HTTP request must not block the overlay's shutdown.
        let (mut state, _) = self
            .changed
            .wait_timeout_while(state, Duration::from_millis(250), |state| state.subscribed)
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(socket) = state.socket.take() {
            drop(state);
            let _ = socket.shutdown(Shutdown::Both);
        }
    }
}

impl BrowserOutput {
    pub(crate) fn bind(port: u16) -> Result<Self, OverlayError> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
            .and_then(|socket| {
                socket.set_nonblocking(true)?;
                Ok(socket)
            })
            .map_err(|e| OverlayError::new(format!("bind preview listener: {e}")))?;
        let frames = Arc::new(PreviewFrames::default());
        let receiver = frames.clone();
        let worker = thread::Builder::new()
            .name("cat-browser-output".into())
            .spawn(move || {
                while !receiver.lock().stopping {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let Ok(socket) = stream.try_clone() else {
                                continue;
                            };
                            let mut state = receiver.lock();
                            if state.stopping {
                                break;
                            }
                            state.socket = Some(socket);
                            drop(state);
                            let _ = serve(&mut stream, port, &receiver);
                            receiver.disconnect();
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::park_timeout(Duration::from_millis(50));
                        }
                        Err(_) => break,
                    }
                }
            })
            .map_err(|e| OverlayError::new(format!("start preview worker: {e}")))?;
        Ok(Self {
            frames,
            worker: Some(worker),
        })
    }

    pub(crate) fn connected(&self) -> bool {
        self.frames.lock().subscribed
    }

    pub(crate) fn submit(&self, frame: CapturedFrame, fps: u16) {
        self.frames.submit(frame, fps);
    }
}

impl Drop for BrowserOutput {
    fn drop(&mut self) {
        self.frames.stop();
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            let _ = worker.join();
        }
    }
}

// Length is unknown until the player disconnects or the track ends. Frame
// the response explicitly so a clean end is distinguishable from a broken
// connection. The buffered socket coalesces the small EBML and HTTP headers.
struct ChunkedBody<W>(W);

impl<W: Write> Write for ChunkedBody<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if !bytes.is_empty() {
            write!(self.0, "{:x}\r\n", bytes.len())?;
            self.0.write_all(bytes)?;
            self.0.write_all(b"\r\n")?;
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

fn write_track(out: &mut impl Write, frames: &PreviewFrames) -> io::Result<()> {
    frames.lock().subscribed = true;
    // A new track uses the rate in effect when its first frame was rendered,
    // even if the listener predates a settings change.
    let Some((first, fps)) = frames.next() else {
        return Ok(());
    };
    let origin = Instant::now();
    let size = first.dimensions();
    preview_matroska::header(out, size, fps)?;
    preview_matroska::frame(out, 0, first.pixels())?;
    out.flush()?;
    while let Some((frame, _)) = frames.next() {
        // Geometry belongs to the track header. Reopen the stream on a resize.
        if frame.dimensions() != size {
            break;
        }
        preview_matroska::frame(out, origin.elapsed().as_millis() as u64, frame.pixels())?;
        out.flush()?;
    }
    Ok(())
}

fn serve(stream: &mut TcpStream, port: u16, frames: &PreviewFrames) -> io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(1)))?;
    stream.set_write_timeout(Some(Duration::from_secs(1)))?;
    let mut reader = BufReader::new(&mut *stream).take(4096);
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
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: video/x-matroska\r\nCache-Control: no-store\r\nConnection: close\r\n")?;
            if request.split_whitespace().nth(2) == Some("HTTP/1.1") {
                stream.write_all(b"Transfer-Encoding: chunked\r\n\r\n")?;
                let mut socket = BufWriter::new(stream);
                write_track(&mut ChunkedBody(&mut socket), frames)?;
                socket.write_all(b"0\r\n\r\n")?;
                socket.flush()
            } else {
                stream.write_all(b"\r\n")?;
                write_track(stream, frames)
            }
        }
        ["GET", "/"] => stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n<!doctype html><style>html,body,img{margin:0;width:100%;height:100%;object-fit:contain;background:transparent}</style><img src='/frames'>"),
        ["GET", path @ ("/frames" | "/cat.png")] => {
            let multipart = *path == "/frames";
            if multipart {
                stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: multipart/x-mixed-replace; boundary=catframe\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n")?;
            } else {
                stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n")?;
            }
            frames.lock().subscribed = true;
            while let Some((frame, _)) = frames.next() {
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

    fn start_output() -> (BrowserOutput, u16) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        (BrowserOutput::bind(port).unwrap(), port)
    }

    fn subscribe(
        output: &BrowserOutput,
        port: u16,
        path: &str,
        mime: &str,
    ) -> BufReader<TcpStream> {
        let mut client = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        write!(
            client,
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"
        )
        .unwrap();
        let mut client = BufReader::new(client);
        let mut headers = String::new();
        while !headers.ends_with("\r\n\r\n") {
            assert_ne!(client.read_line(&mut headers).unwrap(), 0);
        }
        assert!(headers.starts_with("HTTP/1.1 200 OK\r\n"));
        assert!(headers.contains(&format!("Content-Type: {mime}\r\n")));
        if path == "/cat.mkv" {
            assert!(headers.contains("Transfer-Encoding: chunked\r\n"));
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        while !output.connected() {
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(2));
        }
        client
    }

    #[test]
    fn a_slow_player_gets_the_latest_frame_and_reconnect_starts_empty() {
        let frames = PreviewFrames::default();
        let frame =
            |red| CapturedFrame::from_premultiplied_bgra(&[0, 0, red, 255], 4, 1, 1).unwrap();
        frames.lock().subscribed = true;
        frames.submit(frame(1), 30);
        frames.submit(frame(2), 60);
        let (latest, fps) = frames.next().unwrap();
        assert_eq!(latest.pixels(), &[2, 0, 0, 255]);
        assert_eq!(fps, 60);
        frames.submit(frame(3), 60);
        frames.disconnect();
        frames.submit(frame(4), 60);
        assert!(frames.lock().latest.is_none());
        frames.lock().subscribed = true;
        frames.submit(frame(5), 30);
        let (reopened, fps) = frames.next().unwrap();
        assert_eq!(reopened.pixels(), &[5, 0, 0, 255]);
        assert_eq!(fps, 30);
    }

    #[test]
    fn shutdown_interrupts_an_incomplete_request_and_skips_waiting_clients() {
        let (output, port) = start_output();
        let mut waiting = Vec::new();
        for _ in 0..3 {
            let mut client = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
            client.write_all(b"GET /cat.mkv HTTP/1.1\r\n").unwrap();
            waiting.push(client);
        }
        thread::sleep(Duration::from_millis(100));
        let start = Instant::now();
        drop(output);
        assert!(
            start.elapsed() < Duration::from_secs(1),
            "{:?}",
            start.elapsed()
        );
    }

    #[test]
    fn subscriber_receives_transparent_png_and_shutdown_closes_the_stream() {
        let (output, port) = start_output();
        let mut client = subscribe(
            &output,
            port,
            "/frames",
            "multipart/x-mixed-replace; boundary=catframe",
        );
        let input = [0, 0, 0, 0, 0, 0, 255, 255];
        output.submit(
            CapturedFrame::from_premultiplied_bgra(&input, 8, 2, 1).unwrap(),
            30,
        );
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

    fn read_chunk(client: &mut impl BufRead) -> Vec<u8> {
        let mut line = String::new();
        client.read_line(&mut line).unwrap();
        let size = usize::from_str_radix(line.trim_end(), 16).unwrap();
        assert!(size < 4096, "unexpected test payload size");
        let mut bytes = vec![0; size];
        client.read_exact(&mut bytes).unwrap();
        let mut trailer = [0; 2];
        client.read_exact(&mut trailer).unwrap();
        assert_eq!(trailer, *b"\r\n");
        bytes
    }

    fn assert_track_start(
        client: &mut impl BufRead,
        dimensions: (u32, u32),
        fps: u16,
        rgba: &[u8],
    ) {
        let mut expected = Vec::new();
        preview_matroska::header(&mut expected, dimensions, fps).unwrap();
        preview_matroska::frame(&mut expected, 0, rgba).unwrap();
        let mut actual = Vec::new();
        while actual.len() < expected.len() {
            let bytes = read_chunk(client);
            assert!(!bytes.is_empty());
            actual.extend(bytes);
        }
        assert_eq!(actual, expected);
    }

    #[test]
    fn matroska_preserves_straight_alpha_and_restarts_the_track_after_resize() {
        let (output, port) = start_output();
        let mut client = subscribe(&output, port, "/cat.mkv", "video/x-matroska");
        let pixels = [0, 0, 128, 128, 0, 0, 0, 0];
        output.submit(
            CapturedFrame::from_premultiplied_bgra(&pixels, 8, 2, 1).unwrap(),
            30,
        );
        assert_track_start(&mut client, (2, 1), 30, &[255, 0, 0, 128, 0, 0, 0, 0]);

        // Wait until the worker has taken the next frame from its one-slot queue.
        let changed = [255, 0, 0, 255, 0, 255, 0, 255];
        output.submit(
            CapturedFrame::from_premultiplied_bgra(&changed, 8, 2, 1).unwrap(),
            30,
        );
        assert!(!client.fill_buf().unwrap().is_empty());
        // The byte count stays the same but the track geometry is now different.
        let resized = CapturedFrame::from_premultiplied_bgra(&pixels, 4, 1, 2).unwrap();
        output.submit(resized.clone(), 60);
        let mut last_cluster = Vec::new();
        loop {
            let bytes = read_chunk(&mut client);
            if bytes.is_empty() {
                break;
            }
            last_cluster.extend(bytes);
        }
        assert!(client.fill_buf().unwrap().is_empty());
        assert!(last_cluster.ends_with(&[0, 0, 255, 255, 0, 255, 0, 255]));

        let mut reopened = subscribe(&output, port, "/cat.mkv", "video/x-matroska");
        output.submit(resized, 60);
        assert_track_start(&mut reopened, (1, 2), 60, &[255, 0, 0, 128, 0, 0, 0, 0]);
        drop(output);
        assert!(read_chunk(&mut reopened).is_empty());
        assert!(reopened.fill_buf().unwrap().is_empty());
    }
}
