<p align="center">
  <a href="README.md">English</a> | <strong>简体中文</strong>
</p>

# MyShot

一个极致轻量的 Windows 区域截屏与标注工具，使用纯 Rust + Win32 原生 API 构建。

- **极致体积**：Release 独立可执行文件约 **344 KB**，零额外运行时依赖
- **超低内存**：后台托盘待机物理内存约 **2–3 MB**
- **高分屏原生支持**：内置 `PerMonitorV2` DPI 清单与全界面自适应缩放（支持 Retina / 4K / 多显示器）
- **无语言障碍界面**：截屏浮层采用全 SDF 亚像素抗锯齿矢量图标与纯数字尺寸；托盘菜单与系统通知按 Windows 系统语言自动切换中/英文

## 功能特性

- **全局快捷键 `F1`**：支持底层键盘钩子自动降级，即使 `F1` 被其他软件占用也可正常响应
- **区域框选 + 丰富标注**：
  - **5 种工具**：矩形（默认）、椭圆、自由画笔、箭头、文字输入（`T`，完整支持中英文 IME 输入法）
  - **4 种配色**：红 / 黄 / 绿 / 蓝
  - **快捷操作**：撤销（`Ctrl+Z` / `↶`）、取消（`ESC` / 鼠标右键 / `✕`）、确认（`Enter` / `✓`）
- **一键双写**：确认后自动复制到 Windows 剪贴板，同时保存高清 PNG 到本地目录（默认 `%USERPROFILE%\Pictures\Screenshots`，也可通过启动参数指定目录）
- **系统托盘常驻 & 开机自启**：无控制台黑框，支持单实例防多开，右键托盘图标可一键开启/关闭开机自启动或打开保存目录

## 下载与使用

前往 [Releases](https://github.com/aladdin0414/MyShot/releases) 下载 `MyShot.exe` 双击即可运行，无需安装。

```powershell
# 使用默认保存目录运行 (%USERPROFILE%\Pictures\Screenshots)
.\MyShot.exe

# 指定自定义保存目录运行
.\MyShot.exe D:\Screenshots
```

## 从源码编译

```powershell
cargo build --release
# 生成产物：target\release\MyShot.exe
```

## 开源协议

[MIT](LICENSE)
