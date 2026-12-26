// Build the app icon from a page, a heading and two columns.
import AppKit

// The icns container and its PNG entries use big-endian chunk lengths.
func chunk(_ name: String, _ content: Data) -> Data {
    var length = UInt32(content.count + 8).bigEndian
    var result = Data(name.utf8)
    withUnsafeBytes(of: &length) { result.append(contentsOf: $0) }
    result.append(content)
    return result
}
var icons = Data()
let tags = [16: ["icp4", "ic11"], 32: ["icp5", "ic12"], 128: ["ic07", "ic13"],
            256: ["ic08", "ic14"], 512: ["ic09", "ic10"]]
for side in [16, 32, 128, 256, 512] {
    for scale in [1, 2] {
        let pixels = side * scale
        let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels,
            bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
            colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: bitmap)
        let zoom = CGFloat(pixels) / 1024
        NSGraphicsContext.current!.cgContext.scaleBy(x: zoom, y: zoom)
        func shape(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat, _ r: CGFloat) -> NSBezierPath {
            NSBezierPath(roundedRect: NSRect(x: x, y: y, width: w, height: h), xRadius: r, yRadius: r)
        }
        let navy = NSColor(srgbRed: 0.06, green: 0.17, blue: 0.3, alpha: 1)
        let teal = NSColor(srgbRed: 0.16, green: 0.65, blue: 0.67, alpha: 1)
        NSGradient(starting: navy, ending: NSColor(srgbRed: 0.11, green: 0.37, blue: 0.53, alpha: 1))!
            .draw(in: shape(75, 75, 874, 874, 204), angle: 80)
        NSColor.white.setFill()
        shape(253, 197, 518, 630, 39).fill()
        navy.setFill()
        shape(309, 615, 406, 150, 11).fill()
        teal.setFill()
        shape(309, 260, 170, 310, 11).fill()
        navy.setFill()
        for y in stride(from: 530, through: 260, by: -90) {
            shape(522, CGFloat(y), y == 260 ? 120 : 193, 40, 9).fill()
        }
        NSGraphicsContext.restoreGraphicsState()
        let png = bitmap.representation(using: .png, properties: [:])!
        if side == 512 && scale == 2 {
            let runtime = URL(fileURLWithPath: CommandLine.arguments[2])
            if (try? Data(contentsOf: runtime)) != png {
                try png.write(to: runtime, options: .atomic)
            }
        }
        icons.append(chunk(tags[side]![scale - 1], png))
    }
}
try chunk("icns", icons).write(to: URL(fileURLWithPath: CommandLine.arguments[1]))
