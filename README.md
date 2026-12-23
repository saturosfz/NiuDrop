# NiuDrop · 牛投

**NiuDrop（中文名“牛投”）** 是一款 Windows 局域网文件互传工具，让手机、平板和电脑在同一个 Wi‑Fi 下直接互传文件，不走流量、不上传云端，移动端无需安装任何 App，使用系统自带的分享入口即可。

- 小米：小米互传 / 小米澎湃 OS 互联
- 华为：华为分享
- OPPO / 一加 / 真我：互传联盟（试验性）

![九宫格.webp](https://img.9niu.top/file/1797599541994_九宫格.webp)
![发送.webp](https://img.9niu.top/file/1797599547496_发送.webp)
![接收.webp](https://img.9niu.top/file/1797599546645_接收.webp)



## 主要功能

### 双向互传

- **电脑 → 手机/平板**：在主窗口“附近的设备”中选择设备，拖入文件或点击发送；也支持直接左键拖动通过悬浮窗快速发送。
- **手机/平板 → 电脑**：手机使用系统分享，在设备列表中选中电脑即可推送文件、文本或备忘录到电脑。
- **默认发送设备**：使用悬浮窗或快捷方式发送时自动发给默认设备。
- **多协议并行**：华为分享、小米澎湃 OS 互联与互传联盟可同时启用，也可在设置中分别开关。

### 悬浮窗与托盘

- 拖动文件到屏幕边缘时显示**悬浮窗**，松手即可通过 Wi‑Fi 直传到附近设备或默认设备。
- 悬浮窗实时显示**进度条、传输速度和剩余时间**；从移动端向电脑推送时也会显示接收进度，传输完成后自动隐藏。
- 单层圆角卡片外观，拖动后会记住停靠位置。

### 设备发现与雷达视图

- 自动发现同一局域网内的华为、小米设备，显示设备名称、类型与在线状态。
- **雷达视图**：以本机圆盘为中心持续旋转扫描，动态寻找周围设备。

### 小米账号登录

- 内置小米账号扫码登录：点击“扫码登录”后，登录二维码直接显示在设置卡片中，使用小米手机或平板的小米账号扫描即可。
- 等待扫码时可“取消扫码”；扫码成功后自动完成设备证书注册（发送端 + 接收端），并自动开启小米互传。
- 已登录状态可“退出登录”，会清理本地证书并停止服务。


## 快速上手

1. 安装并打开 **NiuDrop**，确认右下角托盘出现图标。
2. 让手机/平板与电脑连接**同一个 Wi‑Fi**。
3. **华为设备**：打开“华为分享”，首次可将可见性设为“所有人可见”；电脑端会自动发现。
4. **小米设备**：在“设置 → 小米澎湃 OS 互联”中打开相关开关；首次使用小米互传时按提示在 NiuDrop 设置中扫码登录小米账号。
5. 电脑端向手机发送：把文件拖到主窗口的“拖放文件到这里”区域，或直接拖到上方设备卡片上。
6. 手机端向电脑发送：在相册/文件管理中选择“分享”，在分享面板里选择电脑“牛投”即可；也可使用“文件管理 → 发送 → 我的笔记本”。

## 
## 系统要求

- Windows 10 / 11（x64）
- 手机/平板与电脑处于同一局域网，且防火墙允许 NiuDrop 通信
- 华为分享依赖局域网 UDP 5684 与 TCP 38791
- 小米互传基于 mDNS / Lyra 协议


## 下载
https://niustark.lanzoue.com/b00b64pdwd  
密码:9527
## 
## 许可

NiuDrop 是 [NekoDrop](https://github.com/zheznanohana/nekodrop) 的衍生作品：主程序 `NiuDrop.exe`、安装器 `NiuDrop-Setup.exe` 及 `crates/niudrop-transfer` 按 **GNU 通用公共许可证第 2 版（GPL-2.0-only）** 发布，完整条文见 [LICENSE](LICENSE)。

NiuDrop 复用了 NekoDrop（GPL-2.0-only）的大量代码与资源，并直接或间接使用了 [anDrop](https://github.com/TakeruF/androp)（GPL-3.0-only）的协议实现。各可执行程序与组件的许可如下：

- `NiuDrop.exe`、`NiuDrop-Setup.exe`、`crates/niudrop-transfer`：GPL-2.0-only
- `XiaoMiShare.exe`（`crates/niudrop-xiaomi`）：GPL-2.0-only，源自 NekoDrop
- `HuaweiShare.exe`（`crates/niudrop-huaweishare`）：GPL-3.0-only，源自 NekoDrop 的华为分享实现，其上游基于 anDrop
- `OPPOshare.exe`（`crates/niudrop-opposhare`）：GPL-3.0-only，参考并移植自 anDrop

其他许可文本：[LICENSE-GPL-3.0.txt](LICENSE-GPL-3.0.txt)、[LICENSE-APACHE-2.0.txt](LICENSE-APACHE-2.0.txt)、[LICENSE.hyperclix.txt](LICENSE.hyperclix.txt)。

第三方组件、原版权归属、复用文件与修改说明见 [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt)；本版本对应源码获取方式见 [SOURCE.txt](SOURCE.txt) 或 [v0.3.0 源码](https://github.com/niustark/NiuDrop/tree/v0.3.0)。

NiuDrop 相对上游的主要修改包括：Windows 桌面 GPUI 界面与交互、设备雷达/悬浮窗/托盘、自动检查更新、传输队列、安装器与打包流程等，具体改动见本仓库提交历史与源文件注释。

## 致谢

- [NekoDrop](https://github.com/zheznanohana/nekodrop)：本项目的基础衍生来源，协议实现、图标资源与界面交互均大量参考并复用其 GPL-2.0 代码
- [anDrop](https://github.com/TakeruF/androp)：华为分享与互传联盟协议实现参考（GPL-3.0）
- 感谢 Huawei Share / 小米互传 / HyperClix 相关开源协议实现与社区贡献者