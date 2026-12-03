// Draws the macOS window frame around each still that `cargo test shots::stills` writes: the
// rounded corners, the outline, the close, minimize and zoom buttons and the shadow, which the
// headless renderer doesn't draw. The background stays transparent, so a still sits on a light
// or a dark page. A still named in `pointer.tsv` also gets the pointer named there: the arrow,
// or the closed hand that a drag of a title shows.
//
//     swift compose.swift <raw folder> <output folder> [gif]
//
// With `gif` it frames the frames of the GIF, which `cargo test shots::gif` writes, with square
// corners, no shadow and no room around the window. A GIF has no partly transparent pixels, and
// ffmpeg writes each frame of a GIF with transparent pixels whole, which made the GIF ten times
// larger.

import AppKit

// AppKit gives the arrow pointer an empty image until the process has an application.
_ = NSApplication.shared

let args = CommandLine.arguments
let rawDir = URL(fileURLWithPath: args[1])
let outDir = URL(fileURLWithPath: args[2])
let gif = args.count > 3 && args[3] == "gif"

// The stills are painted at 2 device pixels per logical pixel, and every length below is in
// logical pixels.
let scale: CGFloat = 2
// The corner of a window on macOS 26.
let corner: CGFloat = gif ? 0 : 16
// Room around the window for the shadow, which falls lower than it reaches to the sides.
let margin = gif ? (side: CGFloat(0), top: CGFloat(0), bottom: CGFloat(0)) : (side: CGFloat(56), top: CGFloat(40), bottom: CGFloat(72))
// Ruta asks macOS for the buttons at x 14 and y 13 (`WINDOW_BUTTONS_X` and `WINDOW_BUTTONS_Y`
// in `src/look.rs`), and macOS 26 draws them 14 pixels wide, 23 pixels apart.
let buttons = (x: CGFloat(14), y: CGFloat(13), size: CGFloat(14), step: CGFloat(23))
let buttonColors: [UInt32] = [0xff5f57, 0xfebc2e, 0x28c840]

func color(_ hex: UInt32, _ alpha: CGFloat = 1) -> NSColor {
    NSColor(
        srgbRed: CGFloat((hex >> 16) & 0xff) / 255,
        green: CGFloat((hex >> 8) & 0xff) / 255,
        blue: CGFloat(hex & 0xff) / 255,
        alpha: alpha)
}

/// The pointer of a still: where it points, in logical pixels from the window's top left, and
/// its cursor.
struct Pointer {
    let at: NSPoint
    let cursor: NSCursor
}

/// The pointer of each still that has one. A line without a fourth field is the closed hand.
func pointers() -> [String: Pointer] {
    let file = rawDir.appendingPathComponent("pointer.tsv")
    guard let text = try? String(contentsOf: file, encoding: .utf8) else { return [:] }
    var result: [String: Pointer] = [:]
    for line in text.split(separator: "\n") {
        let fields = line.split(separator: "\t").map(String.init)
        let cursor = fields.count > 3 && fields[3] == "arrow" ? NSCursor.arrow : NSCursor.closedHand
        result[fields[0]] = Pointer(
            at: NSPoint(x: Double(fields[1])!, y: Double(fields[2])!), cursor: cursor)
    }
    return result
}

func frame(_ still: NSBitmapImageRep, dark: Bool, pointer: Pointer?) -> NSBitmapImageRep {
    let window = NSSize(width: CGFloat(still.pixelsWide) / scale, height: CGFloat(still.pixelsHigh) / scale)
    let canvas = NSSize(
        width: window.width + 2 * margin.side,
        height: window.height + margin.top + margin.bottom)
    let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: Int(canvas.width * scale),
        pixelsHigh: Int(canvas.height * scale), bitsPerSample: 8, samplesPerPixel: 4,
        hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0,
        bitsPerPixel: 0)!
    rep.size = canvas
    let context = NSGraphicsContext(bitmapImageRep: rep)!
    // The context already maps logical pixels to device pixels, because the bitmap's size is
    // in logical pixels. It is flipped, so y grows downwards as in the stills.
    context.cgContext.translateBy(x: 0, y: canvas.height)
    context.cgContext.scaleBy(x: 1, y: -1)
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(cgContext: context.cgContext, flipped: true)

    let rect = NSRect(x: margin.side, y: margin.top, width: window.width, height: window.height)
    let outline = NSBezierPath(roundedRect: rect, xRadius: corner, yRadius: corner)

    // The wide, soft shadow of an active window and the narrow one that follows its edge.
    for (blur, offset, alpha) in gif ? [] : [(CGFloat(36), CGFloat(18), CGFloat(0.42)), (3, 1, 0.3)] {
        NSGraphicsContext.saveGraphicsState()
        let shadow = NSShadow()
        shadow.shadowColor = color(0x000000, alpha)
        shadow.shadowBlurRadius = blur
        // A flipped context still takes the offset in unflipped space.
        shadow.shadowOffset = NSSize(width: 0, height: -offset)
        shadow.set()
        color(0x000000).setFill()
        outline.fill()
        NSGraphicsContext.restoreGraphicsState()
    }

    NSGraphicsContext.saveGraphicsState()
    outline.addClip()
    // The still's own size is in device pixels, which would draw it at twice the window's size.
    still.size = window
    let image = NSImage(size: window)
    image.addRepresentation(still)
    image.draw(in: rect, from: .zero, operation: .copy, fraction: 1, respectFlipped: true, hints: nil)
    NSGraphicsContext.restoreGraphicsState()

    for (index, hex) in buttonColors.enumerated() {
        let button = NSRect(
            x: rect.minX + buttons.x + CGFloat(index) * buttons.step,
            y: rect.minY + buttons.y, width: buttons.size, height: buttons.size)
        color(hex).setFill()
        NSBezierPath(ovalIn: button).fill()
        color(0x000000, 0.12).setStroke()
        let ring = NSBezierPath(ovalIn: button.insetBy(dx: 0.25, dy: 0.25))
        ring.lineWidth = 0.5
        ring.stroke()
    }

    // macOS draws a hairline around a window: a dark one outside, and in dark mode a light one
    // inside it. A GIF has no room outside the window.
    let hairline = 1 / scale
    if !gif {
        color(0x000000, dark ? 0.6 : 0.16).setStroke()
        let outer = NSBezierPath(roundedRect: rect.insetBy(dx: -hairline / 2, dy: -hairline / 2), xRadius: corner, yRadius: corner)
        outer.lineWidth = hairline
        outer.stroke()
    }
    if dark {
        color(0xffffff, 0.16).setStroke()
        let inner = NSBezierPath(roundedRect: rect.insetBy(dx: hairline / 2, dy: hairline / 2), xRadius: corner, yRadius: corner)
        inner.lineWidth = hairline
        inner.stroke()
    }

    if let pointer {
        let cursor = pointer.cursor
        let at = NSPoint(
            x: rect.minX + pointer.at.x - cursor.hotSpot.x, y: rect.minY + pointer.at.y - cursor.hotSpot.y)
        cursor.image.draw(
            in: NSRect(origin: at, size: cursor.image.size), from: .zero, operation: .sourceOver,
            fraction: 1, respectFlipped: true, hints: nil)
    }

    NSGraphicsContext.restoreGraphicsState()
    return rep
}

try FileManager.default.createDirectory(at: outDir, withIntermediateDirectories: true)
let shown = pointers()
let stills = try FileManager.default.contentsOfDirectory(at: rawDir, includingPropertiesForKeys: nil)
    .filter { $0.pathExtension == "png" }
for file in stills {
    let name = file.deletingPathExtension().lastPathComponent
    let dark = name.hasSuffix("-dark")
    let feature = String(name.dropLast(dark ? "-dark".count : "-light".count))
    let still = NSBitmapImageRep(data: try Data(contentsOf: file))!
    let framed = frame(still, dark: dark, pointer: shown[feature])
    try framed.representation(using: .png, properties: [:])!
        .write(to: outDir.appendingPathComponent(file.lastPathComponent))
}
