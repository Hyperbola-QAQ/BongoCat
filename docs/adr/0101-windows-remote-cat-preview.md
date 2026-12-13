# Windows remote cat preview

Status: Accepted after Windows x64 preview verification on 2026-12-10.

The Windows receiver uses the same room protocol and selected publisher ID as
the Linux receiver. In receiver-only mode it must not start a local input
producer or prompt for elevation. An incomplete room or a disconnected
publisher does not enable local capture. Publishing local input still needs
the input service. Selecting a specific device requires its ID in the display
list. The explicit `--watch` mode can follow any publisher.

On first start Windows replaces the default device ID with a persisted
random 64-bit ID. A custom ID is preserved, including the `pc-` prefix.
The default dual-stack room accepts IPv4 connections from its own receiver
as well as IPv6 clients. The room key and device ID use independent draws
from the OS through `getrandom`. Failure is reported before saving the change.

The receiver starts with `--hide --preview-port <port>`. The listener binds
to IPv4 loopback. For a live companion online-video source, use `/cat.mkv`.
It carries independently timestamped straight-alpha RGBA frames. Bypassing
PNG encoding and decoding costs more loopback bandwidth but avoids the
measured PNG playback delay. A change in frame dimensions ends the track;
the next connection gets the new geometry. The existing PNG sequence at
`/cat.png` and multipart browser view at `/` remain available. The listener
serves one consumer at a time. Only an active subscription requests runtime
video frames for a hidden window. When rendering resumes, the first readback
waits for a new runtime frame to reach the renderer. A new Matroska track
uses the frame rate in effect for its first frame. HTTP/1.1 clients receive
chunked transfer encoding with a flush per frame and a final zero-length
chunk on a normal stop or resize. HTTP/1.0 clients read until the connection
closes. D3D11 off-screen readback keeps partial alpha in both window modes.
The opaque background still applies to ordinary
window capture. A slow player gets the latest pending frame. Disconnecting
clears that slot. Shutdown skips queued requests and interrupts stalled I/O
after giving a subscribed player up to 250 ms to drain the final frame.

Receiver acceptance requires observing press and release from the selected PC
in decoded video with the model HWND hidden. Input on the receiver or on an
unselected publisher must leave the cat idle. An FFmpeg decode covers the
video stream and alpha channel. Any specific player's presentation latency
requires a separate measurement in that player with broadcasting inactive.

The [2026-12-12 Windows receiver checks](../benchmark/windows-adapter-2026-12-12.md)
cover two local KVM guests, FFmpeg decoding, publisher selection, a cold
boot and reconnects. The earlier player measurements below used a separate
setup.

On the tested Windows laptop, an IPv4 room and a 25 fps online-video source
showed the PC press and release while the model HWND remained hidden. With
the PC publisher paused, a laptop key press left the paw raised. The PC
publisher resumed after the comparison. Broadcasting stayed inactive.

With the PC publisher and loopback relay running, a controlled Right Shift
test measured 9–20 ms to a second room observer on the PC and 25–51 ms
to a decoded frame from the Windows renderer. The original PNG media source
took about 0.8 s to show the input in the companion preview. With raw RGBA
over Matroska, the installed receiver at 30 fps showed two presses and two
releases after 165, 182, 198 and 148 ms, respectively. These times mark the
first screenshot showing the changed key, not a presentation guarantee.
