// Compare two sample trees on the same Mac. PDF metadata and object IDs may vary.
import Foundation
import PDFKit

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(1)
}

func samples(_ root: URL) throws -> Set<String> {
    let paths = try FileManager.default.subpathsOfDirectory(atPath: root.path)
    let pdfs = Set(paths.filter { $0.lowercased().hasSuffix(".pdf") })
    guard !pdfs.isEmpty else { fail("No PDFs under \(root.path)") }
    return pdfs
}

func pixels(_ page: PDFPage) -> Data {
    let bounds = page.bounds(for: .mediaBox)
    guard bounds.width > 0, bounds.height > 0, bounds.width <= 4096, bounds.height <= 4096
    else { fail("Sample page outside supported size range") }
    let width = Int(ceil(bounds.width * 2)), height = Int(ceil(bounds.height * 2))
    guard let ref = page.pageRef,
          let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8,
                                  bytesPerRow: width * 4, space: CGColorSpaceCreateDeviceRGB(),
                                  bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
    else { fail("Cannot rasterize sample page") }
    context.scaleBy(x: 2, y: 2)
    context.translateBy(x: -bounds.minX, y: -bounds.minY)
    context.drawPDFPage(ref)
    return Data(bytes: context.data!, count: width * height * 4)
}

guard CommandLine.arguments.count == 3 else {
    fail("Usage: swift compare-pdf-samples.swift BASELINE CURRENT")
}
let before = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
let after = URL(fileURLWithPath: CommandLine.arguments[2], isDirectory: true)
let paths = try samples(before)
let current = try samples(after)
guard paths == current else {
    fail("Sample sets differ: \(paths.symmetricDifference(current).sorted())")
}
var pages = 0
var differences = 0
for path in paths.sorted() {
    autoreleasepool {
        guard let old = PDFDocument(url: before.appendingPathComponent(path)),
              let new = PDFDocument(url: after.appendingPathComponent(path)),
              old.pageCount > 0, new.pageCount > 0 else { fail("Cannot read \(path)") }
        if old.pageCount != new.pageCount {
            print("\(path) changed from \(old.pageCount) to \(new.pageCount) pages")
            differences += 1
        }
        for index in 0..<min(old.pageCount, new.pageCount) {
            autoreleasepool {
                guard let a = old.page(at: index), let b = new.page(at: index) else {
                    fail("Cannot read \(path) page \(index + 1)")
                }
                var changes = [String]()
                if a.bounds(for: .mediaBox) != b.bounds(for: .mediaBox)
                    || a.bounds(for: .cropBox) != b.bounds(for: .cropBox)
                    || a.rotation != b.rotation { changes.append("geometry") }
                if a.string != b.string { changes.append("text") }
                if pixels(a) != pixels(b) { changes.append("pixels") }
                if !changes.isEmpty {
                    print("\(path) page \(index + 1) differs in \(changes.joined(separator: ", "))")
                    differences += 1
                }
                pages += 1
            }
        }
    }
}
print("Compared \(paths.count) PDFs and \(pages) pages, \(differences) differences")
exit(differences == 0 ? 0 : 1)
