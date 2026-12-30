// Draw the four PNG masters. Packaging and the desktop apps read the same files.
import AppKit

func color(_ rgb: Int, _ alpha: CGFloat = 1) -> NSColor {
    NSColor(srgbRed: CGFloat(rgb >> 16) / 255,
            green: CGFloat(rgb >> 8 & 255) / 255,
            blue: CGFloat(rgb & 255) / 255, alpha: alpha)
}

// Use a common footprint with a gradual transition from the edges to the corners.
func tile() -> NSBezierPath {
    let path = NSBezierPath()
    path.move(to: NSPoint(x: -412, y: -144))
    for _ in 0..<4 {
        path.line(to: NSPoint(x: -412, y: 144))
        path.curve(to: NSPoint(x: -144, y: 412),
                   controlPoint1: NSPoint(x: -412, y: 332),
                   controlPoint2: NSPoint(x: -332, y: 412))
        path.transform(using: AffineTransform(rotationByDegrees: 90))
    }
    path.close()
    path.transform(using: AffineTransform(translationByX: 512, byY: 512))
    return path
}

// A repeatable fine grain, so rerunning the tool doesn't churn the artwork.
let grain: CGImage = {
    var seed: UInt32 = 1
    let noise = Data((0..<(1024 * 1024)).map { _ -> UInt8 in
        seed = seed &* 1664525 &+ 1013904223
        return UInt8(seed >> 24)
    })
    return CGImage(width: 1024, height: 1024, bitsPerComponent: 8, bitsPerPixel: 8,
                   bytesPerRow: 1024, space: CGColorSpaceCreateDeviceGray(), bitmapInfo: [],
                   provider: CGDataProvider(data: noise as CFData)!, decode: nil,
                   shouldInterpolate: false, intent: .defaultIntent)!
}()

func paper(_ top: Int, _ bottom: Int, _ scale: CGFloat) {
    let face = tile()
    NSGraphicsContext.saveGraphicsState()
    let shadow = NSShadow()
    shadow.shadowOffset = NSSize(width: 0, height: -12 * scale)
    shadow.shadowBlurRadius = 18 * scale
    shadow.shadowColor = color(0x160f0b, 0.27)
    shadow.set()
    color(bottom).setFill()
    face.fill()
    NSGraphicsContext.restoreGraphicsState()

    NSGradient(starting: color(top), ending: color(bottom))!.draw(in: face, angle: -100)
    guard scale == 1 else { return }

    NSGraphicsContext.saveGraphicsState()
    face.addClip()
    // Cast light and shade from the outside into the clipped face.
    let outside = NSBezierPath(rect: face.bounds.insetBy(dx: -80, dy: -80))
    outside.append(face)
    outside.windingRule = .evenOdd
    for (offset, tint) in [(-5, color(0xffffff, 0.38)), (6, color(0x190f0d, 0.14))] {
        NSGraphicsContext.saveGraphicsState()
        shadow.shadowOffset = NSSize(width: 0, height: offset)
        shadow.shadowBlurRadius = 10
        shadow.shadowColor = tint
        shadow.set()
        outside.fill()
        NSGraphicsContext.restoreGraphicsState()
    }
    let context = NSGraphicsContext.current!.cgContext
    context.setAlpha(0.045)
    context.setBlendMode(.softLight)
    context.draw(grain, in: CGRect(x: 0, y: 0, width: 1024, height: 1024))
    NSGraphicsContext.restoreGraphicsState()
}

func box(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat, _ radius: CGFloat, _ ink: Int) {
    color(ink).setFill()
    NSBezierPath(roundedRect: NSRect(x: x, y: y, width: w, height: h),
                 xRadius: radius, yRadius: radius).fill()
}

// At 16 px draw the mark on the pixel grid so adjacent strokes stay separate.
func masters(_ path: String, top: Int, bottom: Int, mark: (Bool) -> Void) throws {
    for size in [1024, 16] {
        let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size,
            bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
            colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: bitmap)
        NSGraphicsContext.saveGraphicsState()
        let scale = CGFloat(size) / 1024
        NSGraphicsContext.current!.cgContext.scaleBy(x: scale, y: scale)
        paper(top, bottom, scale)
        NSGraphicsContext.restoreGraphicsState()
        mark(size == 16)
        NSGraphicsContext.restoreGraphicsState()
        let url = URL(fileURLWithPath: path + (size == 16 ? "-16.png" : ".png"))
        let png = bitmap.representation(using: .png, properties: [:])!
        if (try? Data(contentsOf: url)) != png {
            try png.write(to: url, options: .atomic)
        }
    }
}

try masters("Shared/assets/Writer", top: 0xfff5df, bottom: 0xffcf7a) { small in
    let ink = 0x2c211c, gold = 0xac6904
    if small {
        box(4, 10, 8, 1, 0.5, ink)
        box(4, 8, 6.5, 1, 0.5, ink)
        box(4, 6, 4.5, 1, 0.5, gold)
        return
    }
    box(248, 600, 528, 56, 28, ink)
    box(248, 484, 424, 56, 28, ink)
    box(248, 368, 292, 56, 28, gold)
}

try masters("Linje Solve/assets/Linje Solve", top: 0xcaf9dd, bottom: 0x67d6a8) { small in
    let ink = 0x0a342b, green = 0x067653
    if small {
        box(3, 8, 5, 1, 0.5, ink)
        box(5, 6, 1, 5, 0.5, ink)
        box(9, 8, 4, 1, 0.5, green)
        return
    }
    box(238, 480, 252, 64, 32, ink)
    box(332, 386, 64, 252, 32, ink)
    box(534, 480, 252, 64, 32, green)
}

try masters("Linje Binder/assets/Linje Binder", top: 0xeedeff, bottom: 0xba99f8) { small in
    let center: CGFloat = small ? 8 : 512
    let dx: CGFloat = small ? 4 : 218
    let dy: CGFloat = small ? 2 : 112
    for layer in 0...2 {
        let y = center + CGFloat(1 - layer) * (small ? 2 : 94)
        let stack = NSBezierPath()
        stack.move(to: NSPoint(x: center - dx, y: y))
        stack.line(to: NSPoint(x: center, y: y - dy))
        stack.line(to: NSPoint(x: center + dx, y: y))
        if layer == 0 {
            stack.line(to: NSPoint(x: center, y: y + dy))
            stack.close()
        }
        stack.lineWidth = small ? 1 : 44
        stack.lineCapStyle = .round
        stack.lineJoinStyle = .round
        color(layer == 2 ? 0x7540b2 : 0x301c4d).setStroke()
        stack.stroke()
    }
}

try masters("Linje Layout/assets/Linje Layout", top: 0x206792, bottom: 0x102b4d) { small in
    let navy = 0x102b4d, teal = 0x25a6ab
    if small {
        box(4, 3, 8, 10, 0.75, 0xffffff)
        box(5, 10, 6, 2, 0, navy)
        box(5, 4, 2, 5, 0, teal)
        for y in [4, 6, 8] {
            box(8, CGFloat(y), y == 4 ? 2 : 3, 1, 0, navy)
        }
        return
    }
    box(274, 222, 476, 580, 36, 0xffffff)
    box(326, 606, 372, 138, 11, navy)
    box(326, 280, 156, 284, 11, teal)
    for y in stride(from: 526, through: 280, by: -82) {
        box(520, CGFloat(y), y == 280 ? 112 : 178, 38, 9, navy)
    }
}
