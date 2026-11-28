#!/usr/bin/env bash
set -euo pipefail

APP_NAME="中国象棋"
BUNDLE_ID="com.local.chinese-chess"
VERSION="0.1.0"

ROOT_DIR="$(cd "$(dirname "$0")" && pwd)"
cd "$ROOT_DIR"

DIST_DIR="$ROOT_DIR/dist"
APP_DIR="$DIST_DIR/${APP_NAME}.app"
CONTENTS_DIR="$APP_DIR/Contents"
MACOS_DIR="$CONTENTS_DIR/MacOS"
RESOURCES_DIR="$CONTENTS_DIR/Resources"
ICON_PNG="$ROOT_DIR/resources/icon.png"

TMP_WORK="$(mktemp -d /tmp/chess_pkg.XXXXXX)"
trap 'rm -rf "$TMP_WORK"' EXIT

echo "==> 1/5 编译 Release 版本..."
cargo build --release

# 从 Cargo JSON 输出精准获取可执行文件路径（兼容任意 Cargo.toml 包名）
BIN_PATH=$(cargo build --release --message-format=json | python3 -c '
import sys, json
for line in sys.stdin:
    try:
        msg = json.loads(line)
        if msg.get("reason") == "compiler-artifact" and "bin" in msg.get("target", {}).get("kind", []):
            exe = msg.get("executable")
            if exe:
                print(exe)
    except Exception:
        pass
' | tail -n 1)

if [[ -z "${BIN_PATH:-}" || ! -f "$BIN_PATH" ]]; then
    echo "错误: 未能找到编译生成的二进制文件"
    exit 1
fi
BIN_NAME="$(basename "$BIN_PATH")"
echo "    检测到二进制: $BIN_PATH"

echo "==> 2/5 准备 1024x1024 应用图标..."
mkdir -p "$ROOT_DIR/resources"
if [[ ! -f "$ICON_PNG" || "${1:-}" == "--regen-icon" ]]; then
    echo "    未检测到自定义 resources/icon.png，正在自动绘制「深墨绿大理石 + 羊脂白玉帥字」图标..."
    TMP_SWIFT="$TMP_WORK/gen_chess_icon.swift"

    cat > "$TMP_SWIFT" << 'EOF'
import AppKit
import CoreGraphics
import Foundation

let outPath = CommandLine.arguments[1]
let size = 1024
let colorSpace = CGColorSpaceCreateDeviceRGB()

guard let ctx = CGContext(
    data: nil,
    width: size,
    height: size,
    bitsPerComponent: 8,
    bytesPerRow: 0,
    space: colorSpace,
    bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
) else {
    fatalError("无法创建图形上下文")
}

func color(_ r: CGFloat, _ g: CGFloat, _ b: CGFloat, _ a: CGFloat = 1.0) -> CGColor {
    CGColor(colorSpace: colorSpace, components: [r / 255.0, g / 255.0, b / 255.0, a])!
}

// 1. macOS 标准圆角矩形底板（留出外边距与投影空间）
let iconRect = CGRect(x: 100, y: 100, width: 824, height: 824)
let corner: CGFloat = 186
let iconPath = CGPath(roundedRect: iconRect, cornerWidth: corner, cornerHeight: corner, transform: nil)

ctx.saveGState()
ctx.setShadow(offset: CGSize(width: 0, height: -18), blur: 36, color: color(0, 0, 0, 0.45))
ctx.addPath(iconPath)
ctx.setFillColor(color(0x18, 0x22, 0x1d))
ctx.fillPath()
ctx.restoreGState()

// 2. 裁剪进圆角矩形，铺深墨绿大理石渐变 + 石纹 + 金边
ctx.saveGState()
ctx.addPath(iconPath)
ctx.clip()

let bgGrad = CGGradient(
    colorsSpace: colorSpace,
    colors: [color(0x24, 0x30, 0x2a), color(0x12, 0x18, 0x15)] as CFArray,
    locations: [0.0, 1.0]
)!
ctx.drawLinearGradient(bgGrad, start: CGPoint(x: 100, y: 924), end: CGPoint(x: 924, y: 100), options: [])

// 浅玉灰白石纹 & 淡金细脉
ctx.setLineCap(.round)
let vein1 = CGMutablePath()
vein1.move(to: CGPoint(x: 80, y: 760))
vein1.addQuadCurve(to: CGPoint(x: 560, y: 580), control: CGPoint(x: 320, y: 790))
vein1.addQuadCurve(to: CGPoint(x: 960, y: 690), control: CGPoint(x: 780, y: 460))
ctx.addPath(vein1)
ctx.setStrokeColor(color(0xdb, 0xe8, 0xe0, 0.10))
ctx.setLineWidth(18)
ctx.strokePath()

let vein2 = CGMutablePath()
vein2.move(to: CGPoint(x: 120, y: 260))
vein2.addQuadCurve(to: CGPoint(x: 620, y: 420), control: CGPoint(x: 380, y: 210))
vein2.addQuadCurve(to: CGPoint(x: 940, y: 310), control: CGPoint(x: 780, y: 500))
ctx.addPath(vein2)
ctx.setStrokeColor(color(0xd4, 0xaf, 0x37, 0.16))
ctx.setLineWidth(4)
ctx.strokePath()

// 暗金内边框
let innerRect = iconRect.insetBy(dx: 24, dy: 24)
let innerPath = CGPath(roundedRect: innerRect, cornerWidth: corner - 20, cornerHeight: corner - 20, transform: nil)
ctx.addPath(innerPath)
ctx.setStrokeColor(color(0xc8, 0xa4, 0x4a, 0.65))
ctx.setLineWidth(6)
ctx.strokePath()
ctx.restoreGState()

// 3. 立体羊脂白玉棋子外缘 + 投影
let pieceRadius: CGFloat = 292
let pieceRect = CGRect(x: 512 - pieceRadius, y: 512 - pieceRadius, width: pieceRadius * 2, height: pieceRadius * 2)

ctx.saveGState()
ctx.setShadow(offset: CGSize(width: 0, height: -20), blur: 32, color: color(0, 0, 0, 0.62))
ctx.addEllipse(in: pieceRect)
ctx.setFillColor(color(0xd8, 0xce, 0xb8))
ctx.fillPath()
ctx.restoreGState()

ctx.saveGState()
ctx.addEllipse(in: pieceRect)
ctx.clip()
let rimGrad = CGGradient(
    colorsSpace: colorSpace,
    colors: [color(0xff, 0xfd, 0xf7), color(0xb8, 0xa9, 0x8e)] as CFArray,
    locations: [0.0, 1.0]
)!
ctx.drawLinearGradient(rimGrad, start: CGPoint(x: 300, y: 760), end: CGPoint(x: 740, y: 260), options: [])
ctx.restoreGState()

// 4. 玉石内凸面主体
let domeRadius: CGFloat = 258
let domeRect = CGRect(x: 512 - domeRadius, y: 512 - domeRadius, width: domeRadius * 2, height: domeRadius * 2)

ctx.saveGState()
ctx.addEllipse(in: domeRect)
ctx.clip()
let bodyGrad = CGGradient(
    colorsSpace: colorSpace,
    colors: [color(0xff, 0xfe, 0xf9), color(0xe4, 0xd7, 0xbc)] as CFArray,
    locations: [0.0, 1.0]
)!
ctx.drawLinearGradient(bodyGrad, start: CGPoint(x: 320, y: 740), end: CGPoint(x: 720, y: 280), options: [])

// 顶部月牙形抛光高光
let glossRect = CGRect(x: 512 - 180, y: 575, width: 360, height: 175)
ctx.saveGState()
ctx.addEllipse(in: glossRect)
ctx.clip()
let glossGrad = CGGradient(
    colorsSpace: colorSpace,
    colors: [color(0xff, 0xff, 0xff, 0.68), color(0xff, 0xff, 0xff, 0.0)] as CFArray,
    locations: [0.0, 1.0]
)!
ctx.drawLinearGradient(glossGrad, start: CGPoint(x: 512, y: 750), end: CGPoint(x: 512, y: 575), options: [])
ctx.restoreGState()
ctx.restoreGState()

// 亮白倒角边 + 同心圆阴刻凹槽
ctx.addEllipse(in: domeRect)
ctx.setStrokeColor(color(0xff, 0xff, 0xff, 0.75))
ctx.setLineWidth(5)
ctx.strokePath()

let grooveRadius: CGFloat = 216
let grooveRect = CGRect(x: 512 - grooveRadius, y: 512 - grooveRadius, width: grooveRadius * 2, height: grooveRadius * 2)
ctx.addEllipse(in: grooveRect)
ctx.setStrokeColor(color(0x9a, 0x86, 0x66, 0.42))
ctx.setLineWidth(5)
ctx.strokePath()

// 5. 朱砂红阴刻「帥」字（优先使用华文楷体）
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = NSGraphicsContext(cgContext: ctx, flipped: false)

let font = NSFont(name: "STKaiti", size: 300)
    ?? NSFont(name: "Kaiti SC", size: 300)
    ?? NSFont.boldSystemFont(ofSize: 280)

let drawText = { (textColor: NSColor, dx: CGFloat, dy: CGFloat) in
    let attrs: [NSAttributedString.Key: Any] = [
        .font: font,
        .foregroundColor: textColor
    ]
    let str = NSAttributedString(string: "帥", attributes: attrs)
    let textSize = str.size()
    let tx = (CGFloat(size) - textSize.width) / 2.0 + dx
    let ty = (CGFloat(size) - textSize.height) / 2.0 + dy
    str.draw(at: CGPoint(x: tx, y: ty))
}

// 下沿白玉反光
drawText(NSColor(srgbRed: 1, green: 1, blue: 1, alpha: 0.78), 3, -5)
// 朱砂红主刻字
drawText(NSColor(srgbRed: 0.72, green: 0.11, blue: 0.075, alpha: 1.0), 0, 0)

NSGraphicsContext.restoreGraphicsState()

// 6. 导出 PNG
guard let cgImage = ctx.makeImage() else {
    fatalError("生成图像失败")
}
let rep = NSBitmapImageRep(cgImage: cgImage)
guard let pngData = rep.representation(using: .png, properties: [:]) else {
    fatalError("编码 PNG 失败")
}
try pngData.write(to: URL(fileURLWithPath: outPath))
EOF

    swift "$TMP_SWIFT" "$ICON_PNG"
    echo "    已生成图标: $ICON_PNG"
else
    echo "    使用现有图标: $ICON_PNG"
fi

echo "==> 3/5 转换 .icns 苹果图标包..."
ICONSET_DIR="$TMP_WORK/AppIcon.iconset"
mkdir -p "$ICONSET_DIR"

sips -z 16 16     "$ICON_PNG" --out "$ICONSET_DIR/icon_16x16.png"      >/dev/null
sips -z 32 32     "$ICON_PNG" --out "$ICONSET_DIR/icon_16x16@2x.png"   >/dev/null
sips -z 32 32     "$ICON_PNG" --out "$ICONSET_DIR/icon_32x32.png"      >/dev/null
sips -z 64 64     "$ICON_PNG" --out "$ICONSET_DIR/icon_32x32@2x.png"   >/dev/null
sips -z 128 128   "$ICON_PNG" --out "$ICONSET_DIR/icon_128x128.png"    >/dev/null
sips -z 256 256   "$ICON_PNG" --out "$ICONSET_DIR/icon_128x128@2x.png" >/dev/null
sips -z 256 256   "$ICON_PNG" --out "$ICONSET_DIR/icon_256x256.png"    >/dev/null
sips -z 512 512   "$ICON_PNG" --out "$ICONSET_DIR/icon_256x256@2x.png" >/dev/null
sips -z 512 512   "$ICON_PNG" --out "$ICONSET_DIR/icon_512x512.png"    >/dev/null
sips -z 1024 1024 "$ICON_PNG" --out "$ICONSET_DIR/icon_512x512@2x.png" >/dev/null

rm -rf "$APP_DIR"
mkdir -p "$MACOS_DIR" "$RESOURCES_DIR"

iconutil -c icns "$ICONSET_DIR" -o "$RESOURCES_DIR/AppIcon.icns"

echo "==> 4/5 组装 .app 应用包与 Info.plist..."
cp "$BIN_PATH" "$MACOS_DIR/$BIN_NAME"
chmod +x "$MACOS_DIR/$BIN_NAME"

cat > "$CONTENTS_DIR/Info.plist" << EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>zh_CN</string>
    <key>CFBundleDisplayName</key>
    <string>${APP_NAME}</string>
    <key>CFBundleExecutable</key>
    <string>${BIN_NAME}</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>CFBundleIdentifier</key>
    <string>${BUNDLE_ID}</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>${APP_NAME}</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>${VERSION}</string>
    <key>CFBundleVersion</key>
    <string>1</string>
    <key>LSMinimumSystemVersion</key>
    <string>11.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
EOF

echo "==> 5/5 本地签名并刷新图标缓存..."
if command -v codesign >/dev/null 2>&1; then
    codesign --force --deep --sign - "$APP_DIR"
fi
touch "$APP_DIR"

echo ""
echo "✅ 打包完成！输出路径:"
echo "   $APP_DIR"
echo ""
echo "👉 你可以直接执行:"
echo "   open \"$DIST_DIR\"                  # 在访达中打开，双击图标即可运行"
echo "   cp -R \"$APP_DIR\" /Applications/   # 安装到「应用程序」文件夹"