# BongoCat · Linux Wayland 与 Windows

[English](./README.md)

本 fork 在 Linux Wayland 上支持跨设备联机、按设备保存猫窗口位置和多猫透明 OBS 输出，已在 Hyprland 上验证。Windows 可以隐藏桌面猫，只跟随指定 PC 的键鼠输入，并在本机输出透明视频。

![Wayland 桌面上的三只联机猫](./screenshots/multiplayer-three-cats.png)

## Linux Wayland · 构建和运行

在 Linux x86-64 上安装 Rust 和 `just`，然后在仓库根目录构建：

```sh
just build --environment development --target x86_64-unknown-linux-gnu
```

运行 `target/package/` 下带版本号的可执行文件。以 2.4.1 为例：

```sh
./target/package/BongoCat-2.4.1-linux-x64.bin
```

## Linux Wayland · 跨设备联机

1. **创建房间。** 在一台设备上打开「设置 → 联机 → 服务端 → 配置服务端…」。开启「在本机运行联机服务」，选择允许局域网连接的监听方式，记下端口和房间密钥，再点击「应用服务端设置」。
2. **加入房间。** 在其他设备打开「设置 → 联机 → 客户端 → 设置连接…」，选择「手动指定地址」，输入服务端地址（例如 `ws://192.168.1.10:8787`）和房间密钥，点击「连接」。如果运行服务端的设备也要加入同一房间，可选「跟随本机的联机服务」。
3. **共享输入。** 在要共享的设备上开启「把我的输入发到房间」。
4. **选择要显示的猫。** 在「展示设备」中通过开关选择本机和最多两台远端设备。房间名单会自动显示设备名称和共享状态。连接和展示设置即时生效。

「状态」第一行显示本机设备 ID，可点击「复制」。

![联机状态中的本机设备 ID 和复制按钮](./screenshots/multiplayer-local-device-id.png)

![本机与远端设备的展示开关](./screenshots/multiplayer-device-switches.png)

### 窗口显示和位置

「模型窗口」中的显示总开关控制所有猫。关闭时隐藏全部猫，开启时按「展示设备」的选择显示。

在使用 Wayland layer-shell 时，正常退出会按设备 ID 将各只猫的窗口位置保存到本机的 `window-state.json`。再次展示同一设备时会恢复其位置。普通 Wayland 窗口的位置由合成器管理。

## Linux Wayland · 在 OBS 中使用透明画面

一台 V4L2 虚拟摄像头将选中的猫合成为一路 1280 × 720、30 FPS 的透明画面，沿用它们在本机的相对位置。某台已选设备离线时，对应位置留空。

1. 通过发行版的软件包安装 v4l2loopback 驱动和 `v4l2loopback-ctl`。系统还需提供 `pkexec`、正在运行的图形 polkit 授权代理和 udev。
2. 打开「设置 → 模型窗口 → Alpha 输出」，点击「重新检测」，再点击「安装虚拟摄像头」并完成系统授权。然后开启「启用 Alpha 输出」。
3. 在 OBS 中添加「视频采集设备」源，选择 **BongoCat Alpha**。开发构建对应 **BongoCat Alpha (Development)**。

系统重启后需重新安装虚拟摄像头并授权。从旧版 Alpha 输出升级时，也请执行一次安装以更新设备记录。透明输出已使用 OBS 33.0.1 和 v4l2loopback 0.15.4 验证。

![一帧 V4L2 透明画面中的三只猫](./screenshots/obs-alpha-composite.png)

## Windows · 只跟随指定 PC 的透明视频

这个示例由 Windows 创建房间并渲染猫，Linux PC 发送键鼠输入。请在可信局域网内使用，并妥善保管房间密钥。

1. **在 Windows x64 上构建。** 安装 Rust 的 x64 MSVC 工具链、Visual Studio C++ 生成工具、Windows SDK、Python 3 和 `just`。在仓库根目录运行一次 `just dev`，然后从托盘退出 BongoCat。
2. **准备发布端。** 在 Linux PC 的「设置 → 联机」中复制本机设备 ID。注意区分设备 ID 和显示名称。
3. **配置 Windows。** 备份 `%APPDATA%\com.ayangweb.bongo-cat\development\config.json`。在已有的 `network.server` 中将 `enabled` 设为 `true`、`listen` 设为 `"dual_stack"`、`port` 设为 `8787`。保留自动生成的服务端 `token` 作为房间密钥，保持 `network.device` 不变。仅用下面的对象替换 `network.client`，将 `pc-1234abcd` 换成 PC 的设备 ID。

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

4. **启动接收端。** 在仓库根目录用 PowerShell 执行以下命令。在专用网络上允许发布端访问 Windows 的 TCP 8787 端口。

```powershell
.\target\release\bongocat-app.exe --hide --preview-port 29742
```

5. **连接 Linux PC。** 将 `ws://192.168.1.10:8787` 中的地址换成 Windows 的局域网 IP，用服务端密钥加入房间。开启共享输入，再隐藏 Linux 上的模型窗口。Windows 启动时请省略 `--watch`，该参数会跟随任意发布端。按上面的配置，指定 PC 掉线后猫会保持空闲。
6. **添加视频。** 在 Windows 的抖音直播伴侣中添加在线视频素材，或在 OBS 中添加网络媒体源，地址填 `http://127.0.0.1:29742/cat.mkv`。这路 RGBA 视频保留透明度，同一时间只支持一个本机播放器。预览端口无需向局域网开放。

不开播也能检查画面。先关闭其他播放器，再在 Windows 上执行以下命令，打开生成的 PNG 检查透明度。若文件已存在，请换一个文件名。

```powershell
ffmpeg -hide_banner -i http://127.0.0.1:29742/cat.mkv -frames:v 1 -n cat-preview.png
```

## 来源与许可

基于 [ayangweb/BongoCat](https://github.com/ayangweb/BongoCat) 和 [@xiaozhangup 的 Wayland 支持](https://github.com/ayangweb/BongoCat/pull/1114)。联机的房间与密钥设计参考 [JMTeCHNoLOGY/BongoCat](https://github.com/JMTeCHNoLOGY/BongoCat)。本项目采用 [Apache License 2.0](./LICENSE)。
