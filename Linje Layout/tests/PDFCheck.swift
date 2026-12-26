import Foundation
import PDFKit

// Sample the exported page itself, with the same top-left mm coordinates
// as the preview regression. Solid interior colors are independent of antialiasing.
func checkArtwork(_ page: PDFPage, rotated: Bool = false, layers: Bool = false) {
    let width = 840, height = 1188
    let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8,
                            bytesPerRow: width * 4, space: CGColorSpaceCreateDeviceRGB(),
                            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    let size = page.bounds(for: .mediaBox).size
    context.scaleBy(x: CGFloat(width) / size.width, y: CGFloat(height) / size.height)
    context.drawPDFPage(page.pageRef!)
    let data = context.data!.assumingMemoryBound(to: UInt8.self)
    func rgb(_ x: Int, _ y: Int) -> [UInt8] {
        let p = 4 * (y * 4 * width + x * 4)
        return [data[p], data[p + 1], data[p + 2]]
    }
    if layers {
        precondition(rgb(90, 60) == [0, 0, 0])
        precondition(rgb(140, 60).allSatisfy { (125...130).contains($0) })
        let gold = rgb(170, 60)
        precondition(gold[0] > 200 && gold[1] > 140 && gold[2] < 120)
        return
    }
    if rotated {
        let navy = rgb(21, 35), gold = rgb(21, 55)
        precondition(navy[0] < 60 && gold[0] > 200 && gold[2] < 120)
        precondition(rgb(141, 55) == navy && rgb(141, 35) == gold)
        precondition(rgb(105, 70)[1] > 210 && rgb(105, 20) == navy)
        precondition(rgb(139, 87)[0] > 200 && rgb(165, 90)[0] < 60)
        // The upright stack is taller than the quarter-turned word.
        func hasInk(_ x: Int, _ y: Int) -> Bool {
            for row in (y - 2)...(y + 2) {
                for column in (x - 2)...(x + 2) where rgb(column, row)[0] < 100 {
                    return true
                }
            }
            return false
        }
        precondition(hasInk(45, 100) && !hasInk(105, 100) && hasInk(105, 113))
        return
    }
    let night = rgb(20, 20)
    precondition(night[0] < 60 && night[2] < 100 && night[2] > night[0])
    precondition(rgb(147, 16) == night && rgb(170, 85) == night)
    precondition(rgb(170, 24)[0] > 200 && rgb(170, 91) == [255, 255, 255])
    let navy = rgb(16, 97)
    precondition(navy[0] < 60 && navy[2] < 120 && navy[2] > navy[0])
    precondition(rgb(105, 98) == navy && rgb(105, 118) == navy && rgb(194, 155) == navy)
    precondition(rgb(16, 163) == [255, 255, 255])
}

for path in CommandLine.arguments.dropFirst() {
    let file = URL(fileURLWithPath: path)
    guard let pdf = PDFDocument(url: file), pdf.pageCount > 0 else {
        fatalError("Cannot open \(file.lastPathComponent)")
    }
    if file.lastPathComponent == "long.pdf" {
        guard let root = pdf.outlineRoot, root.numberOfChildren == 100 else {
            fatalError("Expected 100 chapter bookmarks")
        }
        for index in 0..<100 {
            let title = "Chapter \(index)"
            guard let item = root.child(at: index), item.label == title,
                  let destination = item.destination, let page = destination.page,
                  page.bounds(for: .mediaBox).contains(destination.point),
                  page.string?.components(separatedBy: .newlines).contains(title) == true else {
                fatalError("Incorrect destination for \(title)")
            }
        }
    }
    for index in 0..<pdf.pageCount {
        guard let page = pdf.page(at: index),
              let text = page.string, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
              let selection = page.selection(for: NSRange(location: 0, length: 1)),
              selection.string?.isEmpty == false else {
            fatalError("No selectable text in \(file.lastPathComponent) on page \(index + 1)")
        }
        if file.lastPathComponent.hasPrefix("Cover-") {
            precondition(pdf.pageCount == 1 && text.contains("Document title"))
            precondition(text.contains("Subtitle") && text.contains("Author"))
        } else if file.lastPathComponent == "InstalledFonts.layout.pdf" {
            let runs = page.attributedString!
            for (word, face) in ["Northbound": "AvenirNext-DemiBold", "Regular": "AvenirNext-Regular",
                                 "Bold": "AvenirNext-Bold", "Italic": "AvenirNext-Italic", "Both": "AvenirNext-BoldItalic",
                                 "Southbound": "GillSans-Bold", "Return": "GillSans"] {
                let range = (runs.string as NSString).range(of: word)
                precondition(range.location != NSNotFound, "Missing \(word)")
                let font = runs.attribute(.font, at: range.location, effectiveRange: nil) as! NSFont
                precondition(font.fontName.hasSuffix(face), "Expected \(face), found \(font.fontName)")
            }
        } else if file.lastPathComponent == "Typography.layout.pdf" {
            let runs = page.attributedString!
            for (word, points) in ["Title": 28.0, "Body": 11.0, "Section": 19.5, "Caption": 14.0,
                                   "Relative": 12.0, "Fourth": 18.0, "Fifth": 17.0, "Sixth": 16.0] {
                let range = (runs.string as NSString).range(of: word)
                precondition(range.location != NSNotFound, "Missing \(word)")
                let font = runs.attribute(.font, at: range.location, effectiveRange: nil) as! NSFont
                precondition(abs(font.pointSize - points) < 0.01, "Unexpected size for \(word)")
            }
        } else if file.lastPathComponent == "Layers.layout.pdf" {
            precondition(pdf.pageCount == 1 && text.contains("Foreground") && text.contains("Background"))
            checkArtwork(page, layers: true)
        } else if file.lastPathComponent == "ShapeBackground.layout.pdf" {
            checkArtwork(page)
        } else if file.lastPathComponent == "Rotation.layout.pdf" {
            checkArtwork(page, rotated: true)
            let words = text.filter { !$0.isWhitespace }
            precondition(words.contains("Next") && words.contains("Win") && words.contains("Up"))
            precondition(words.components(separatedBy: "Linje").count == 4)
        }
        let size = page.bounds(for: .mediaBox).size
        precondition(abs(size.width - 595.28) < 1 && abs(size.height - 841.89) < 1)
    }
    print("\(file.lastPathComponent) · \(pdf.pageCount) A4 · selectable text")
}
