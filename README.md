# BongoCat for Linux Wayland and Windows

[简体中文](./README.zh-CN.md)

This personal fork supports multiplayer, per-device cat placement and transparent multi-cat OBS output on Linux Wayland, tested on Hyprland. Windows can hide the desktop cat, follow one PC’s keyboard and mouse, and serve transparent video locally.

![Three multiplayer cats on a Wayland desktop](./screenshots/multiplayer-three-cats.png)

## Linux Wayland · Build and run

Install Rust and `just` on Linux x86-64, then build from the repository root:

```sh
just build --environment development --target x86_64-unknown-linux-gnu
```

Run the versioned executable in `target/package/`. For version 2.4.1:

```sh
./target/package/BongoCat-2.4.1-linux-x64.bin
```

## Linux Wayland · Multiplayer

1. **Host a room.** On one device, open the server configuration in **Settings → Multiplayer**. Enable the server on this device, choose a listen mode that accepts LAN connections, note the port and room key, and apply the server settings.
2. **Join the room.** On each other device, open the connection settings under **Client**, enter the server address (for example, `ws://192.168.1.10:8787`) and room key, and connect. The host can also join by selecting its local server as the connection source.
3. **Share input.** Turn on input sharing on each device whose input you want the room to receive.
4. **Choose which cats to show.** Use the toggles under **Display devices** to show the local cat and up to two remote cats. The room list shows device names and sharing status automatically. Connection and display settings take effect immediately.

The first row in the status panel shows the local device ID and a copy button.

![Local device ID and copy button in the multiplayer status panel](./screenshots/multiplayer-local-device-id.png)

![Display toggles for local and remote devices](./screenshots/multiplayer-device-switches.png)

### Window visibility and placement

The visibility switch under **Model window** controls all cats. Turn it off to hide every cat. Turn it on to show the cats selected under **Display devices**.

With Wayland layer-shell, BongoCat saves each cat's window position by device ID in the local `window-state.json` on normal exit. It restores that position when you show the same device again. The compositor manages placement for ordinary Wayland windows.

## Linux Wayland · Transparent OBS feed

One V4L2 virtual camera combines the selected cats into a transparent 1280 × 720 feed at 30 FPS, using their relative positions on the local desktop. If a selected device goes offline, its spot stays empty.

1. Install the v4l2loopback driver and `v4l2loopback-ctl` through your distribution. The system also needs `pkexec`, a running graphical polkit authentication agent, and udev.
2. Open **Settings → Model window → Alpha output**, refresh detection, then install the virtual camera and authorize the system prompt. Enable Alpha output.
3. Add a **Video Capture Device** source in OBS and select **BongoCat Alpha**. For a Development build, select **BongoCat Alpha (Development)**.

Reinstall and authorize the virtual camera after reboot. When upgrading from an older Alpha output build, run the installation once to update the device record. Transparent output was verified with OBS 33.0.1 and v4l2loopback 0.15.4.

![Three cats in one transparent V4L2 frame](./screenshots/obs-alpha-composite.png)

## Windows · Transparent video from one PC

In this setup Windows hosts the room and renders the cat. The Linux PC sends keyboard and mouse input. Use a trusted LAN and keep the room key private.

1. **Build on Windows x64.** Install Rust with the x64 MSVC toolchain, Visual Studio C++ Build Tools, the Windows SDK, Python 3 and `just`. From the repository root run `just dev` once, then quit BongoCat from the tray.
2. **Prepare the publisher.** Copy the Linux PC's device ID from **Settings → Multiplayer**. Use the ID, not the display name.
3. **Configure Windows.** Back up `%APPDATA%\com.ayangweb.bongo-cat\development\config.json`. In the existing `network.server` object set `enabled` to `true`, `listen` to `"dual_stack"` and `port` to `8787`. Keep the generated server token as the room key. Leave `network.device` unchanged. Replace only `network.client` with the following object, substituting the PC's ID for `pc-1234abcd`.

```json
{
  "enabled": true,
  "source": "follow_local",
  "url": null,
  "token": null,
  "publish": false,
  "display": ["pc-1234abcd"]
}
```

4. **Start the receiver.** Run this in PowerShell from the repository root. Allow the publisher to reach TCP port 8787 on the private network.

```powershell
.\target\release\bongocat-app.exe --hide --preview-port 29742
```

5. **Connect the Linux PC.** Join `ws://192.168.1.10:8787` using the Windows machine's actual LAN address and server key. Enable input sharing, then hide the model window on Linux. On Windows, omit `--watch` because it accepts any publisher. With the settings above, disconnecting the selected PC leaves the cat idle.
6. **Add the video.** On Windows use `http://127.0.0.1:29742/cat.mkv` as an online video source in Douyin Live Companion or a network media source in OBS. The stream carries transparent RGBA video and accepts one local reader at a time. The preview port needs no LAN access.

To check a frame without going live, close the other reader and run the following command on Windows. Open the new PNG to inspect transparency. Choose another filename if the file already exists.

```powershell
ffmpeg -hide_banner -i http://127.0.0.1:29742/cat.mkv -frames:v 1 -n cat-preview.png
```

## Credits and license

Based on [ayangweb/BongoCat](https://github.com/ayangweb/BongoCat) and [@xiaozhangup's Wayland work](https://github.com/ayangweb/BongoCat/pull/1114). The multiplayer room and key design draws on [JMTeCHNoLOGY/BongoCat](https://github.com/JMTeCHNoLOGY/BongoCat). Licensed under the [Apache License 2.0](./LICENSE).
