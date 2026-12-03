// Draws the share image of the repo and the site: 1280 by 640 pixels with the app icon, the
// phrase and the still of the grid in its window frame. GitHub crops the image in some places,
// so the icon, the phrase and the window keep a margin from every edge.
//
//     swift share.swift <icon.png> <framed still> <output.png>

import AppKit

let args = CommandLine.arguments
let icon = NSImage(contentsOfFile: args[1])!
let still = NSBitmapImageRep(data: try Data(contentsOf: URL(fileURLWithPath: args[2])))!
let output = URL(fileURLWithPath: args[3])

let canvas = NSSize(width: 1280, height: 640)
let margin: CGFloat = 72
// The room that compose.swift leaves around the window for the shadow, in logical pixels of a
// still at scale 2, and the window's own width.
let frameMargin = (side: CGFloat(56), top: CGFloat(40))
let stillScale: CGFloat = 2
let windowWidth = CGFloat(still.pixelsWide) / stillScale - 2 * frameMargin.side

func color(_ hex: UInt32) -> NSColor {
    NSColor(
        srgbRed: CGFloat((hex >> 16) & 0xff) / 255,
        green: CGFloat((hex >> 8) & 0xff) / 255,
        blue: CGFloat(hex & 0xff) / 255,
        alpha: 1)
}

let rep = NSBitmapImageRep(
    bitmapDataPlanes: nil, pixelsWide: Int(canvas.width), pixelsHigh: Int(canvas.height),
    bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
    colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
rep.size = canvas
let context = NSGraphicsContext(bitmapImageRep: rep)!
// Flipped, so y grows downwards as in the stills.
context.cgContext.translateBy(x: 0, y: canvas.height)
context.cgContext.scaleBy(x: 1, y: -1)
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = NSGraphicsContext(cgContext: context.cgContext, flipped: true)
NSGraphicsContext.current!.imageInterpolation = .high

color(0xf5f5f7).setFill()
NSRect(origin: .zero, size: canvas).fill()

// The window on the right, 660 pixels wide and in the middle from top to bottom.
let window = NSSize(width: 660, height: 660 * 700 / 1100)
let scale = window.width / windowWidth
let windowOrigin = NSPoint(
    x: canvas.width - margin - window.width, y: (canvas.height - window.height) / 2)
let framed = NSSize(
    width: CGFloat(still.pixelsWide) / stillScale * scale,
    height: CGFloat(still.pixelsHigh) / stillScale * scale)
let stillImage = NSImage(size: framed)
still.size = framed
stillImage.addRepresentation(still)
stillImage.draw(
    in: NSRect(
        x: windowOrigin.x - frameMargin.side * scale, y: windowOrigin.y - frameMargin.top * scale,
        width: framed.width, height: framed.height),
    from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)

// The icon over the phrase, on the left, with the two in the middle from top to bottom.
let textWidth = windowOrigin.x - 2 * margin + 32
let phrase = NSMutableAttributedString(
    string: "Ruta,", attributes: [
        .font: NSFont.systemFont(ofSize: 40, weight: .bold), .foregroundColor: color(0x1d1d1f),
    ])
phrase.append(
    NSAttributedString(
        // The line breaks after "grid", so no word stands alone on the last line.
        string: " a terminal grid\u{2028}for coding agents",
        attributes: [
            .font: NSFont.systemFont(ofSize: 40, weight: .regular),
            .foregroundColor: color(0x1d1d1f),
        ]))
let paragraph = NSMutableParagraphStyle()
paragraph.lineHeightMultiple = 1.05
phrase.addAttribute(.paragraphStyle, value: paragraph, range: NSRange(location: 0, length: phrase.length))
let textSize = phrase.boundingRect(
    with: NSSize(width: textWidth, height: canvas.height),
    options: [.usesLineFragmentOrigin, .usesFontLeading]
).size
// The icon's plate fills about four fifths of the image, so it is drawn larger than it looks.
let iconSide: CGFloat = 150
let iconInset = iconSide * 0.1
let gap: CGFloat = 20
let blockHeight = iconSide - 2 * iconInset + gap + textSize.height
let top = (canvas.height - blockHeight) / 2
icon.draw(
    in: NSRect(x: margin - iconInset, y: top - iconInset, width: iconSide, height: iconSide),
    from: .zero, operation: .sourceOver, fraction: 1, respectFlipped: true, hints: nil)
phrase.draw(
    with: NSRect(
        x: margin, y: top + iconSide - 2 * iconInset + gap, width: textWidth,
        height: textSize.height),
    options: [.usesLineFragmentOrigin, .usesFontLeading])

NSGraphicsContext.restoreGraphicsState()
try rep.representation(using: .png, properties: [:])!.write(to: output)
