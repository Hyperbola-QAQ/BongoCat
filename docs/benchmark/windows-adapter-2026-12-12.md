# Windows receiver and FFmpeg, 2026-12-12

The Development build based on `5d50b7be` passed the selected-publisher,
hidden-window and transparent-video checks in two local KVM guests.
The endpoint measured here is a decoded RGBA frame in memory. A player's
presentation queue, monitor scanout and broadcasting are outside this test.

## Setup and measurement

- `bongocat-test-win` used a separate 128 GiB qcow2 disk, Windows 10 Pro
  22H2 x64 (19045), eight vCPUs, 16 GiB RAM and a 1280 × 800 desktop at
  96 DPI. The guest used Microsoft Basic Display Adapter and software D3D11.
  Rust 1.97.1 targeted `x86_64-pc-windows-msvc`. All receiver trials used
  the interactive test user's unelevated Development executable.
- `bongocat-test-pc` ran the Linux x64 Development package under Omarchy
  and Hyprland. Its hidden publisher and input helper received virtual
  keyboard and mouse events from QEMU. The two guests communicated directly
  through libvirt's private network. Neither guest used a physical system disk.
- The Windows relay used the default dual-stack listener on port 29741.
  The client selected only `qa-pc`. The preview was bound to IPv4 loopback
  with `--hide --preview-port 29742 --run-seconds 66`. Each run included
  a Windows foreground key control, a publisher named `qa-other`, then
  two successive connections from `qa-pc`. Room secrets were ephemeral.
- Windows FFmpeg 9.1 wrote RGBA PAM frames to a pipe. The probe recorded
  a monotonic timestamp immediately after reading each complete frame,
  before image analysis. The video command was

```text
ffmpeg.exe -nostdin -hide_banner -loglevel error -rw_timeout 6500000 -xerror -probesize 32 -analyzeduration 1 -threads 1 -i http://127.0.0.1:29742/cat.mkv -an -pix_fmt rgba -f image2pipe -c:v pam -threads 1 -enc_time_base 1:1000 -fps_mode passthrough -flush_packets 1 pipe:1
```

The start time was sampled just before QEMU received each virtual key
request. Two sets of 16 clock exchanges bracketed the run. The probe used
the shortest round trip in each set and interpolated the guest clock
offset. A second WebSocket client in the Windows guest observed the same
room in parallel. Its arrival time is a reference point. It cannot isolate
renderer time or network time. The durations include guest scheduling.

For each event the evaluator checked the paw before injection and across
a stable interval 200–610 ms after injection. The first matching frame
gave the delay. The alternate publisher had to leave the paw raised
throughout the following 850 ms. Absolute delays are estimates from a
small sample.

## End-to-end observations

| Measurement | Initial run | After cold boot |
| --- | ---: | ---: |
| Selected press and release transitions matched | 14/14 | 14/14 |
| Input to decoded frame, minimum / median / maximum | 20.13 / 37.12 / 56.02 ms | 30.67 / 50.30 / 62.28 ms |
| Input to room observer, median | 16.76 ms | 21.45 ms |
| Room observer to decoded frame, median | 18.39 ms | 33.46 ms |
| Larger calibration half round trip / offset change | 2.61 / −2.59 ms | 2.69 / −1.48 ms |
| Analyzed frames after foreground control / rate | 1,911 / 30.00 fps | 1,905 / 30.00 fps |
| Frame interval, p95 / maximum | 47 / 54 ms | 47 / 49 ms |
| Visible model window samples / HWND samples | 0 / 1,418 | 0 / 1,421 |
| Frames with the paw still raised during the Windows control | 25/25 | 25/25 |

In both runs the room observer saw the other publisher's press and release without a
change in the cat. The selected publisher sent seven press/release pairs,
12 pointer events and one mouse click pair. In the first run the keyboard
region contained zero red pad pixels while pressed and 267 after release.
The mouse button indicator changed from 195 blue pixels to zero. Two pointer
positions differed in 2,435 pixels in the mouse region. No receiver Raw
Input window or elevation dialog was observed.

Windows and Linux `ffprobe` identified a four-frame capture as 350 × 203
RGBA raw video at 30 fps. A decoded FFmpeg sample had 25,099 fully
transparent pixels, 1,398 partial and 44,553 opaque. In ordinary window
mode the preview retained transparent corners and 1,404 partial pixels.
The Windows renderer test also checked the opaque window capture.
FFmpeg and both applications exited with code zero and released the
listeners. FFmpeg's error log was empty.

The second run followed a full power cycle with an output-only virtual
HDA device attached. Rebuilding the regular executable after testing the
diagnostic variant changed its hash. The byte-for-byte restore check
therefore failed. The final executable passed `just dev-smoke`, rejected all
three diagnostic entry points as unexpected arguments and was used in
the second run. The two runs do not establish a performance change.

| Executable | SHA-256 |
| --- | --- |
| Windows, first run | `e5b6f87ff3cd5fa07b0703ec201711ca736ccb136d99adc061a29c27ea24b606` |
| Windows, cold boot | `14f24e6f70470a13c3fc859647bc0f68714cecf6a4d47bb386f5c49485a46ec1` |
| Linux publisher | `4ef6cb6865ee551c785ef2ba062caab5d54bca4a33637a48e8eecdd6c38bbc41` |

## Regression cases

| Check | Observation |
| --- | --- |
| Resume after idle | Change the paw while no player is connected, then reopen the stream. The first frame matched in 0/10 trials before the fix and 10/10 after it. The last frame matched in both sets. A separate cold-boot check started a new FFmpeg process on each reconnect. All ten first and last frames matched. |
| End of stream | The same four frames delivered by connection close triggered an HTTP read error under FFmpeg 9.1 with `-xerror`. A known length and a properly terminated chunked response both returned zero. The live HTTP/1.1 output now flushes each frame and sends a final chunk. |
| Idle and blocked clients | An idle listener, three partial HTTP requests and a reader that stopped consuming data all exited normally. With a seven-second timer, elapsed times from listener readiness were 7.306, 7.885 and 7.121 seconds. Both ports were reusable. |
| Routing and recovery | Wrong room key rejected. Disconnect and replacement of a held publisher cleared the paw. Rejoining worked. A receiver without a configured room stayed off local input. The local-input positive control still responded. |
| Binding and identity | IPv4 and IPv6 reached the same room. Fresh profiles generated different device IDs and keys. Both survived restart and a custom ID was preserved. A port conflict left the existing listener intact and the next start succeeded. |
| UI and rendering | Settings, menu, single-instance reactivation, model manager, hidden model switching and startup permission probes passed. The Windows switch test drew 311 frames, switched models nine times and retained the prior model after an injected GPU preparation failure. All three covers contained partial alpha. File selection and cancellation passed. |
| Storage and diagnostics | The separate `storage-test-injection` executable passed settings restoration, panic recovery, diagnostics export and preservation of the previous export on filesystem failure. |

A separate hidden-session test measured the Windows process over three
ten-second intervals using `QueryProcessCycleTime`. It reported 57.75
million cycles/s before a player connected, 1,437.99 million cycles/s
while consuming 301 frames and 54.21 million cycles/s after disconnect.
The guest's CPU-time counters did not advance even during playback, so
these cycle counts are useful only for comparing activity within that run.
They do not provide a CPU utilization percentage.

## Verification and limits

- Windows `just check` passed formatting, all three Clippy groups, 1,480
  workspace tests and the release check. Six tests were ignored by default.
  `just dev-smoke` passed with the in-repository plugins. Global hotkey
  registration, startup registration with restoration and foreground
  missing-release reconciliation passed separately. Reopening audio output
  and replacing voices during rapid previews also passed on the virtual
  audio device. The crash helper is
  exercised by its parent test. The controller smoke covered an empty
  system with no physical gamepad.
- Windows schema checks covered 61 config and eight window-state fixtures,
  nine input fixtures, eight model cases and nine locales with 434 keys.
  Linux passed targeted Clippy, network, preview, startup, settings,
  provenance and platform checks. The publisher was built with
  `just build --environment development --target x86_64-unknown-linux-gnu`.
- `just preview standard 3` reaches a macOS-only entry point. The Windows
  run used `cargo run --locked -p bongocat-overlay --release -- standard 0 --switch-cycles 3`
  and `capture-cover` for standard, keyboard and gamepad.
- Windows `python -B -m unittest discover -s tools/tests -p test_*.py`
  ran 117 tests. Seven failures also reproduced on the unmodified base.
  Six involve the fork's Linux release matrix and one the version check's
  handling of a nested dependency. A separate symlink-creation error under
  a limited Windows account cleared when the four failure-evidence checks
  were run with the required privilege. The full discovery run stays red.
- FFmpeg 9.0.2 required `-multiple_requests 1` in a separate strict HTTP
  termination probe. The two-guest result applies to FFmpeg 9.1.
  No physical input device, hardware GPU, high-DPI display, player
  presentation timing, installer, signed update or eight-hour soak was
  assessed here.
