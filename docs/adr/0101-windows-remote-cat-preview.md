# Windows remote cat preview

Status: Accepted after Windows x64 preview verification on 2026-12-10.

The Windows receiver uses the same room protocol and selected publisher ID as
the Linux receiver. In receiver-only mode it must not start a local input
producer. A hidden model window must continue consuming runtime render frames
while a preview output is enabled. Use the existing D3D11 off-screen readback
and preserve the full transparent canvas, including partial alpha.

The receiver starts with `--hide --preview-port <port>`. The listener binds
to IPv4 loopback. For a live companion online-video source, use `/cat.mkv`.
It carries independently timestamped straight-alpha RGBA frames. Bypassing
PNG encoding and decoding costs more loopback bandwidth but avoids the
measured PNG playback delay. A change in frame dimensions ends the track;
the next connection gets the new geometry. The existing PNG sequence at
`/cat.png` and multipart browser view at `/` remain available. The listener
serves one consumer at a time.

Acceptance requires observing press and release from the selected PC in the
live companion preview with the model HWND hidden. Local laptop input must not
animate the cat. Verification takes place in preview with broadcast inactive.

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
