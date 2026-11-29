#!/usr/bin/env bash
set -euo pipefail

STYLE="${1:-dark}" # 默认 dark（深墨绿黑金）；传 white 可生成爵士白鎏金大理石
ROOT_DIR="$(cd "$(dirname "$0")" && pwd)"
OUT_PNG="$ROOT_DIR/resources/board.png"
mkdir -p "$ROOT_DIR/resources"

TMP_SWIFT="$(mktemp /tmp/gen_board.XXXXXX.swift)"
trap 'rm -f "$TMP_SWIFT"' EXIT

cat > "$TMP_SWIFT" << 'EOF'
import AppKit
import CoreGraphics
import Foundation

let outPath = CommandLine.arguments[1]
let style = CommandLine.arguments.count > 2 ? CommandLine.arguments[2] : "dark"
let isWhite = (style == "white")

let logicalW: CGFloat = 521.0
let logicalH: CGFloat = 577.0
let scale: CGFloat = 2.0 // 2x Retina 高清 (1042 x 1154)
let pixelW = Int(logicalW * scale)
let pixelH = Int(logicalH * scale)

let cs = CGColorSpaceCreateDeviceRGB()
guard let ctx = CGContext(
    data: nil,
    width: pixelW,
    height: pixelH,
    bitsPerComponent: 8,
    bytesPerRow: 0,
    space: cs,
    bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
) else {
    fatalError("无法创建图形上下文")
}

ctx.scaleBy(x: scale, y: scale)

func rgba(_ r: CGFloat, _ g: CGFloat, _ b: CGFloat, _ a: CGFloat = 1.0) -> CGColor {
    CGColor(colorSpace: cs, components: [r / 255.0, g / 255.0, b / 255.0, a])!
}

// 统一坐标系：将逻辑左上角 (x, y) 转为 CoreGraphics 左下角坐标
func pt(_ x: CGFloat, _ y: CGFloat) -> CGPoint {
    CGPoint(x: x, y: logicalH - y)
}

// 与项目中 cell_top_left 完全一致的交叉点中心
func gridCenter(_ row: Int, _ col: Int) -> (CGFloat, CGFloat) {
    let x = CGFloat((col + 1) * 57 - 57 / 2 - 24) + 28.5
    let y = CGFloat((row + 1) * 57 - 57 / 2 - 24) + 28.5
    return (x, y)
}

var seed: UInt64 = 20261129
func rand01() -> CGFloat {
    seed = seed &* 6364136223846793005 &+ 1442695040888963407
    return CGFloat((seed >> 33) & 0xFFFF) / 65535.0
}

// 1. 大理石基色渐变
let bgColors: [CGColor] = isWhite
    ? [rgba(0xf7, 0xf5, 0xf0), rgba(0xdf, 0xda, 0xd0)]
    : [rgba(0x23, 0x2e, 0x28), rgba(0x13, 0x19, 0x16)]
let bgGrad = CGGradient(colorsSpace: cs, colors: bgColors as CFArray, locations: [0.0, 1.0])!
ctx.drawLinearGradient(bgGrad, start: pt(0, 0), end: pt(logicalW, logicalH), options: [])

// 2. 柔和云雾状石材矿斑（模拟天然石材内部层次）
for _ in 0..<22 {
    let cx = rand01() * logicalW
    let cy = rand01() * logicalH
    let radius = 70.0 + rand01() * 140.0
    let c = pt(cx, cy)
    let cloudColor = isWhite
        ? rgba(0x9a, 0x94, 0x88, 0.05 + rand01() * 0.04)
        : rgba(0x09, 0x0d, 0x0b, 0.14 + rand01() * 0.10)
    let clearColor = isWhite ? rgba(0x9a, 0x94, 0x88, 0.0) : rgba(0x09, 0x0d, 0x0b, 0.0)
    let g = CGGradient(colorsSpace: cs, colors: [cloudColor, clearColor] as CFArray, locations: [0.0, 1.0])!
    ctx.drawRadialGradient(g, startCenter: c, startRadius: 0, endCenter: c, endRadius: radius, options: [])
}

// 3. 极细微矿物晶粒噪点
for _ in 0..<2600 {
    let x = rand01() * logicalW
    let y = rand01() * logicalH
    let s = 0.5 + rand01() * 1.1
    let light = rand01() > 0.5
    let dotColor = isWhite
        ? (light ? rgba(255, 255, 255, 0.10) : rgba(90, 85, 75, 0.06))
        : (light ? rgba(219, 232, 224, 0.05) : rgba(0, 0, 0, 0.14))
    ctx.setFillColor(dotColor)
    ctx.fillEllipse(in: CGRect(x: x, y: logicalH - y, width: s, height: s))
}

// 4. 天然大理石纹脉（带柔光晕染 + 主丝 + 金脉）
ctx.setLineCap(.round)
ctx.setLineJoin(.round)

let veinPaths: [(CGFloat, CGColor, CGFloat, [(CGFloat, CGFloat, CGFloat, CGFloat)])] = [
    // (线宽, 颜色, 模糊度, 曲线段)
    (12.0, isWhite ? rgba(0x88, 0x82, 0x76, 0.10) : rgba(0xdb, 0xe8, 0xe0, 0.08), 8.0, [
        (0.02, 0.24, 0.34, 0.14), (0.34, 0.14, 0.72, 0.34), (0.72, 0.34, 1.02, 0.22)
    ]),
    (10.0, isWhite ? rgba(0x7c, 0x77, 0x6c, 0.09) : rgba(0xdb, 0xe8, 0xe0, 0.07), 7.0, [
        (-0.02, 0.80, 0.30, 0.65), (0.30, 0.65, 0.66, 0.84), (0.66, 0.84, 1.02, 0.68)
    ]),
    (2.6, isWhite ? rgba(0x6b, 0x67, 0x5f, 0.18) : rgba(0xdb, 0xe8, 0xe0, 0.13), 1.5, [
        (0.00, 0.19, 0.22, 0.29), (0.22, 0.29, 0.56, 0.16), (0.56, 0.16, 0.86, 0.39), (0.86, 0.39, 1.02, 0.29)
    ]),
    (2.0, isWhite ? rgba(0x62, 0x5f, 0x57, 0.16) : rgba(0xdb, 0xe8, 0xe0, 0.11), 1.2, [
        (0.10, 0.99, 0.34, 0.74), (0.34, 0.74, 0.62, 0.56), (0.62, 0.56, 0.98, 0.42)
    ]),
    (1.0, isWhite ? rgba(0xb5, 0x95, 0x55, 0.24) : rgba(0xd4, 0xaf, 0x37, 0.22), 0.6, [
        (0.18, 0.26, 0.36, 0.38), (0.36, 0.38, 0.60, 0.44), (0.60, 0.44, 0.78, 0.61)
    ]),
    (0.9, isWhite ? rgba(0xb8, 0x99, 0x5a, 0.20) : rgba(0xd4, 0xaf, 0x37, 0.19), 0.6, [
        (0.42, 0.01, 0.54, 0.24), (0.54, 0.24, 0.74, 0.34), (0.74, 0.34, 0.99, 0.18)
    ])
]

for (width, col, blur, segs) in veinPaths {
    ctx.saveGState()
    ctx.setShadow(offset: .zero, blur: blur, color: col)
    let path = CGMutablePath()
    if let first = segs.first {
        path.move(to: pt(first.0 * logicalW, first.1 * logicalH))
        for (x0, y0, x1, y1) in segs {
            let mx = (x0 + x1) * 0.5 + 0.04
            let my = (y0 + y1) * 0.5 - 0.04
            path.addQuadCurve(to: pt(x1 * logicalW, y1 * logicalH), control: pt(mx * logicalW, my * logicalH))
        }
    }
    ctx.addPath(path)
    ctx.setStrokeColor(col)
    ctx.setLineWidth(width)
    ctx.strokePath()
    ctx.restoreGState()
}

// 5. 四周石板倒角高光与暗边
let borderRect = CGRect(x: 1, y: 1, width: logicalW - 2, height: logicalH - 2)
ctx.setStrokeColor(isWhite ? rgba(255, 255, 255, 0.6) : rgba(219, 232, 224, 0.14))
ctx.setLineWidth(2.0)
ctx.stroke(borderRect)

// 6. 阴刻棋盘线（先画凹槽阴影/反光，再画主刻线）
func drawGridPass(dx: CGFloat, dy: CGFloat, color: CGColor, outerW: CGFloat, innerW: CGFloat) {
    let gpt = { (x: CGFloat, y: CGFloat) in pt(x + dx, y + dy) }
    let (x0, y0) = gridCenter(0, 0)
    let (x8, y9) = gridCenter(9, 8)
    let (_, y4) = gridCenter(4, 0)
    let (_, y5) = gridCenter(5, 0)

    // 粗外框
    let pad: CGFloat = 5.5
    let outer = CGMutablePath()
    outer.move(to: gpt(x0 - pad, y0 - pad))
    outer.addLine(to: gpt(x8 + pad, y0 - pad))
    outer.addLine(to: gpt(x8 + pad, y9 + pad))
    outer.addLine(to: gpt(x0 - pad, y9 + pad))
    outer.closeSubpath()
    ctx.addPath(outer)
    ctx.setStrokeColor(color)
    ctx.setLineWidth(outerW)
    ctx.strokePath()

    // 内网格线
    let inner = CGMutablePath()
    for r in 0..<10 {
        let (_, ry) = gridCenter(r, 0)
        inner.move(to: gpt(x0, ry))
        inner.addLine(to: gpt(x8, ry))
    }
    for c in 0..<9 {
        let (cx, _) = gridCenter(0, c)
        if c == 0 || c == 8 {
            inner.move(to: gpt(cx, y0))
            inner.addLine(to: gpt(cx, y9))
        } else {
            inner.move(to: gpt(cx, y0))
            inner.addLine(to: gpt(cx, y4))
            inner.move(to: gpt(cx, y5))
            inner.addLine(to: gpt(cx, y9))
        }
    }

    // 九宫格斜线
    let (p3_0x, p3_0y) = gridCenter(0, 3)
    let (p5_2x, p5_2y) = gridCenter(2, 5)
    let (p5_0x, p5_0y) = gridCenter(0, 5)
    let (p3_2x, p3_2y) = gridCenter(2, 3)
    inner.move(to: gpt(p3_0x, p3_0y)); inner.addLine(to: gpt(p5_2x, p5_2y))
    inner.move(to: gpt(p5_0x, p5_0y)); inner.addLine(to: gpt(p3_2x, p3_2y))

    let (p3_7x, p3_7y) = gridCenter(7, 3)
    let (p5_9x, p5_9y) = gridCenter(9, 5)
    let (p5_7x, p5_7y) = gridCenter(7, 5)
    let (p3_9x, p3_9y) = gridCenter(9, 3)
    inner.move(to: gpt(p3_7x, p3_7y)); inner.addLine(to: gpt(p5_9x, p5_9y))
    inner.move(to: gpt(p5_7x, p5_7y)); inner.addLine(to: gpt(p3_9x, p3_9y))

    // 炮位 & 兵位花星
    let marks = [
        (2, 1), (2, 7), (7, 1), (7, 7),
        (3, 0), (3, 2), (3, 4), (3, 6), (3, 8),
        (6, 0), (6, 2), (6, 4), (6, 6), (6, 8)
    ]
    let gap: CGFloat = 4.0
    let arm: CGFloat = 8.0
    for (r, c) in marks {
        let (mx, my) = gridCenter(r, c)
        if c > 0 {
            inner.move(to: gpt(mx - gap - arm, my - gap))
            inner.addLine(to: gpt(mx - gap, my - gap))
            inner.addLine(to: gpt(mx - gap, my - gap - arm))
            inner.move(to: gpt(mx - gap - arm, my + gap))
            inner.addLine(to: gpt(mx - gap, my + gap))
            inner.addLine(to: gpt(mx - gap, my + gap + arm))
        }
        if c < 8 {
            inner.move(to: gpt(mx + gap + arm, my - gap))
            inner.addLine(to: gpt(mx + gap, my - gap))
            inner.addLine(to: gpt(mx + gap, my - gap - arm))
            inner.move(to: gpt(mx + gap + arm, my + gap))
            inner.addLine(to: gpt(mx + gap, my + gap))
            inner.addLine(to: gpt(mx + gap, my + gap + arm))
        }
    }

    ctx.addPath(inner)
    ctx.setStrokeColor(color)
    ctx.setLineWidth(innerW)
    ctx.strokePath()
}

let grooveColor = isWhite ? rgba(255, 255, 255, 0.72) : rgba(0, 0, 0, 0.60)
let mainLineColor = isWhite ? rgba(0x3a, 0x34, 0x2c, 0.90) : rgba(0xc8, 0xa4, 0x4a, 0.88)

drawGridPass(dx: 0.8, dy: 0.8, color: grooveColor, outerW: 2.6, innerW: 1.25)
drawGridPass(dx: 0.0, dy: 0.0, color: mainLineColor, outerW: 2.6, innerW: 1.25)

// 7. 楷体「楚 河」「漢 界」阴刻文字
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = NSGraphicsContext(cgContext: ctx, flipped: false)

let font = NSFont(name: "STKaiti", size: 28)
    ?? NSFont(name: "Kaiti SC", size: 28)
    ?? NSFont.boldSystemFont(ofSize: 26)

let (_, r4y) = gridCenter(4, 0)
let (_, r5y) = gridCenter(5, 0)
let riverCenterY = logicalH - (r4y + r5y) * 0.5
let (leftX, _) = gridCenter(0, 2)
let (rightX, _) = gridCenter(0, 6)

let drawRiverText = { (text: String, centerX: CGFloat, col: NSColor, dx: CGFloat, dy: CGFloat) in
    let attr = NSAttributedString(string: text, attributes: [.font: font, .foregroundColor: col])
    let sz = attr.size()
    attr.draw(at: CGPoint(x: centerX - sz.width * 0.5 + dx, y: riverCenterY - sz.height * 0.5 + dy))
}

let textGroove = isWhite
    ? NSColor(srgbRed: 1, green: 1, blue: 1, alpha: 0.70)
    : NSColor(srgbRed: 0, green: 0, blue: 0, alpha: 0.65)
let textMain = isWhite
    ? NSColor(srgbRed: 0.25, green: 0.21, blue: 0.17, alpha: 0.85)
    : NSColor(srgbRed: 0.78, green: 0.64, blue: 0.29, alpha: 0.88)

drawRiverText("楚  河", leftX,  textGroove, 0.9, -0.9)
drawRiverText("漢  界", rightX, textGroove, 0.9, -0.9)
drawRiverText("楚  河", leftX,  textMain,   0.0,  0.0)
drawRiverText("漢  界", rightX, textMain,   0.0,  0.0)

NSGraphicsContext.restoreGraphicsState()

// 8. 轻微斜向玻璃釉面光泽
let sheenStart = isWhite ? rgba(255, 255, 255, 0.18) : rgba(255, 255, 255, 0.08)
let sheenEnd   = rgba(255, 255, 255, 0.0)
let sheenGrad = CGGradient(colorsSpace: cs, colors: [sheenStart, sheenEnd] as CFArray, locations: [0.0, 1.0])!
ctx.drawLinearGradient(sheenGrad, start: pt(0, 0), end: pt(logicalW * 0.75, logicalH * 0.6), options: [])

// 9. 导出 PNG
guard let image = ctx.makeImage(),
      let pngData = NSBitmapImageRep(cgImage: image).representation(using: .png, properties: [:]) else {
    fatalError("导出 PNG 失败")
}
try pngData.write(to: URL(fileURLWithPath: outPath))
EOF

swift "$TMP_SWIFT" "$OUT_PNG" "$STYLE"
echo "✅ 已生成高清棋盘: $OUT_PNG (1042x1154 @2x)"