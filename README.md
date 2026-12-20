<p align="center">
  <img src="./assets/logo-animated.svg" alt="imgzip logo" width="560" />
</p>

# imgzip

**面向大量连续照片的高压缩比视频化归档工具与多语言 SDK（Rust Core + Cross-Platform CLI + Node.js/TypeScript SDK）。**

利用 **AV1 帧间预测（Inter-frame Prediction）** 与 **无损帧间差分（Lossless Delta + Zstd）**，将连拍、延时摄影、监控抓拍、工业视觉、相册序列等连续照片压缩为单个支持随机读取、完整保留 EXIF/ICC 元数据与透明通道的 `.imgz` 归档文件。

---

## 核心特性

- **极高压缩比**：利用相邻照片之间的帧间冗余，对连续高清 JPEG 序列通常可再节省 **85% ~ 98%** 存储空间。
- **零外部依赖、商业友好**：纯 Rust + 宽松开源协议（BSD/MIT/Apache-2.0）内嵌 **`rav1e`**（AV1 编码，带 x86_64 AVX2 汇编加速）与 **`rav1d-safe`**（纯安全 Rust SIMD AV1 解码），无需用户安装 FFmpeg，规避 GPL 与 H.265 专利风险。
- **照片级色彩与元数据保真**：
  - 显式锁定 **Full Range（0–255）+ BT.709 / sRGB**，避免普通视频编码导致的画面发灰与偏色；
  - 无损剥离、**内容去重（BLAKE3）** 并还原原始 **EXIF 与 ICC 色彩配置文件**；
  - 保留文件修改时间（`mtime`），自动按自然顺序排序（`img_2.jpg` 排在 `img_10.jpg` 之前）。
- **处理所有真实边界情况**：
  - 自动按 `(分辨率, 透明通道)` 分桶，支持横竖屏/不同分辨率混排；
  - 自动边缘填充并裁剪还原奇数尺寸及极小尺寸图像；
  - 带透明通道的 PNG/WebP 在 AV1 模式下仍以**无损方式独立保存 Alpha 通道**；
  - 可选 `--smart-sort` 感知缩略图近邻重排，即使顺序打乱的相似照片也能高效帧间压缩。
- **快速随机访问与高可靠性**：
  - 分块封闭 GOP（默认 48 帧/块）+ 尾部索引，不解压整包即可瞬间列目录、读 EXIF、或只解码单个 GOP 提取任意一张照片；
  - 内置 Chunk 解码 LRU 缓存，顺序遍历读取与批量解包同样极速；
  - 所有数据块、Alpha 流、元数据块与索引均带 **CRC32 校验**，严格防 Zip Slip 路径穿越。

---

## 实测基准（24 张 1280×720 HD JPEG Q90 连续照片）

在 Windows x64（16 核 CPU，Node.js SDK 原生调用）下运行 `node packages/node/scripts/benchmark.mjs` 的真实测量结果：

### 场景 1：平移连拍序列（原始 24 张 JPEG 共 `3.56 MB`）

| 预设 (`preset`) | 编码策略 | 归档体积 | 节省空间 | 压缩倍率 | 打包耗时 | 随机取单张 | 顺序读全集 |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| `fast` | AV1 YUV420 (speed 10) | **69.3 KB** | **98.1%** | **52.63x** | 0.97 s | 214 ms | 225 ms |
| `balanced`（默认） | AV1 YUV420 (speed 8) | **108.9 KB** | **97.0%** | **33.46x** | 3.09 s | 266 ms | 252 ms |
| `high` | AV1 YUV444 (speed 7) | **477.2 KB** | **86.9%** | **7.64x** | 6.39 s | 531 ms | 563 ms |

### 场景 2：固定机位延时序列（原始 24 张 JPEG 共 `3.23 MB`）

| 预设 (`preset`) | 编码策略 | 归档体积 | 节省空间 | 压缩倍率 | 打包耗时 | 随机取单张 | 顺序读全集 |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| `fast` | AV1 YUV420 (speed 10) | **64.2 KB** | **98.1%** | **51.47x** | 1.09 s | 191 ms | 171 ms |
| `balanced`（默认） | AV1 YUV420 (speed 8) | **110.4 KB** | **96.7%** | **29.95x** | 3.20 s | 217 ms | 227 ms |
| `high` | AV1 YUV444 (speed 7) | **379.9 KB** | **88.5%** | **8.70x** | 7.94 s | 917 ms | 931 ms |

> **关于 `lossless` 预设**：`lossless` 提供 **100% 数学级像素完全无损（RGB/RGBA 逐像素误差为 0）**。适合未压缩 BMP/TIFF、PNG 截图、医学/工业原始图序列（例如 66 MB 原始 RGB 序列可压至 ~10 MB）；若输入本身已经是高压缩率有损 JPEG，建议使用 `balanced`、`high` 或 `ultra`。

---

## 项目结构

```text
imgzip/
├── crates/
│   ├── imgzip-core/     # Rust 核心压缩/解压引擎（可复用于任何语言 SDK）
│   ├── imgzip-cli/      # 跨平台命令行工具 `imgzip`
│   └── imgzip-gui/      # 基于 GPUI 的 IntelliJ IDEA Islands 风格桌面归档管理器
├── packages/
│   └── node/            # Node.js / TypeScript 原生 SDK（NAPI-RS v3）
└── docs/
    └── FORMAT.md        # `.imgz` v1 二进制容器规范
```

---

## 桌面图形界面（GPUI · IntelliJ IDEA Islands 风格）

`crates/imgzip-gui` 使用 Zed 的 GPU 加速框架 **GPUI**（`gpui-kit`）实现了类似 **IntelliJ IDEA New UI (Islands Dark / Islands Light)** 的桌面照片压缩归档软件，提供：

- **Islands 浮动岛布局**：统一顶部标题栏（项目徽章 + JetBrains Run Widget）、左右工具条带、可拖拽调节的三栏浮动圆角岛（归档目录树 / 分桶分块、主文件列表/网格与打包工作台、实时 GPU 照片预览与压缩比统计）及底部任务控制台；
- **完整压缩/解压工作流**：支持拖放 `.imgz` 文件打开、拖放照片文件夹直接打包、5 档预设（`Fast`/`Balanced`/`High`/`Ultra`/`Lossless`）、GOP/色度/画质/Smart Sort/EXIF 配置、批量解压、单图随机提取、CRC32 完整性校验；
- **一键体验模式**：点击欢迎页「一键生成演示归档」或带 `--demo` 参数启动，自动合成 18 张多目录（含 Alpha 透明通道）测试帧并打包展示。

```bash
# 推荐以 release 模式启动（开启 AVX2 汇编加速，AV1 编解码速度提升数十倍）
cargo run -p imgzip-gui --release

# 启动并自动生成打开演示 .imgz 归档
cargo run -p imgzip-gui --release -- --demo

# 直接打开指定归档或照片文件夹
cargo run -p imgzip-gui --release -- ./burst.imgz
```

---

## 命令行工具（CLI）使用

### 安装 CLI

```bash
cargo install --path crates/imgzip-cli
```

（若机器未安装 `nasm`，可加 `--no-default-features` 以 100% 纯 Rust 构建；安装了 `nasm` 时默认开启 x86_64 SIMD 汇编加速。）

### 常用命令

```bash
# 1. 压缩整个照片目录（默认 balanced 预设，自动递归并按自然顺序排列）
imgzip pack ./burst_photos -o burst.imgz

# 高画质无色度抽样（YUV444，适合文字/锐利边缘）+ 相似度重排
imgzip pack ./album -o album.imgz --preset high --smart-sort

# 严格像素无损归档（RGB/RGBA 误差为 0）
imgzip pack ./raw_frames -o frames.imgz --preset lossless

# 自定义质量(1..100)、GOP 块大小与线程数
imgzip pack ./timelapse -o tl.imgz --quality 85 --gop 64 -j 8

# 2. 查看归档统计与分桶信息（不解码视频，毫秒级）
imgzip info burst.imgz
imgzip list burst.imgz --filter "001"

# 3. 校验整个归档的 CRC32 数据完整性
imgzip verify burst.imgz

# 4. 随机快速提取单张照片（或转换格式 / 输出到 stdout）
imgzip extract burst.imgz "day1/IMG_0042.jpg" -o restored_42.jpg
imgzip extract burst.imgz "day1/IMG_0042.jpg" -o restored_42.png --format png
imgzip extract burst.imgz "day1/IMG_0042.jpg" -o - > photo.jpg

# 5. 并行解包全部照片（自动还原目录结构、EXIF/ICC 与修改时间）
imgzip unpack burst.imgz ./restored_photos
```

所有命令均支持 `--json` 输出结构化 JSON，方便集成进脚本与自动化流水线。

---

## Node.js / TypeScript SDK 使用

详细 API 文档见 [packages/node/README.md](packages/node/README.md)。

### 本地构建与测试

```bash
cd packages/node
npm install
npm run build      # 编译原生 .node 扩展并生成 index.js 与 index.d.ts
npm run typecheck  # TypeScript 严格类型检查
npm test           # 运行 ESM + CommonJS 完整测试套件
```

### 快速上手（TypeScript / ESM / CommonJS 均原生支持）

```ts
import {
  packDirectory,
  unpackArchive,
  verifyArchive,
  ArchiveReader,
  ArchiveWriter,
} from 'imgzip';

// 1. 异步压缩整个照片目录（运行在 libuv 工作线程，不阻塞事件循环）
const report = await packDirectory('./burst_photos', './burst.imgz', {
  preset: 'balanced',
  gopSize: 48,
  preserveMetadata: true,
});
console.log(`已压缩 ${report.photoCount} 张照片，节省 ${report.spaceSavingsPercent.toFixed(1)}% 空间`);

// 2. 校验完整性并随机提取单张照片
await verifyArchive('./burst.imgz');
const reader = await ArchiveReader.open('./burst.imgz');
console.log(reader.stats());

const photoBuffer = await reader.extractBuffer('frame_0010.jpg');
const exifBuffer = reader.getExif('frame_0010.jpg');

// 3. 增量流式 / 纯内存打包（适合对接相机帧流、Web 上传、OSS/S3）
const writer = ArchiveWriter.inMemory({ preset: 'high' });
await writer.addBuffer('001.jpg', jpgBuf1);
await writer.addBuffer('002.jpg', jpgBuf2);
const { data: archiveBuffer } = await writer.finishToBuffer();

// 4. 批量解包还原
await unpackArchive('./burst.imgz', './restored');
```

---

## 开发与验证

```bash
# 运行 Rust 全工作区严格 Lint
cargo clippy --workspace --all-targets -- -D warnings

# 运行 Rust 核心库与 CLI 全部单元/集成测试
cargo test -p imgzip-core -p imgzip-cli --release

# 验证无 NASM 环境下的纯 Rust 编译兼容性
cargo check -p imgzip-core --no-default-features
```

## 开源协议

本项目采用 **MIT OR Apache-2.0** 双重开源协议。核心内置编解码器均为宽松协议（`rav1e` BSD-2-Clause、`rav1d-safe` BSD-2-Clause、`zstd` BSD-3-Clause）。
