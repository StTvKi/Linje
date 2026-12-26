import AppKit
import CoreGraphics
import CoreText
import Foundation
import PDFKit

private func dictionary(_ value: CGPDFDictionaryRef, _ key: String) -> CGPDFDictionaryRef? {
    var result: CGPDFDictionaryRef?
    return CGPDFDictionaryGetDictionary(value, key, &result) ? result : nil
}

private func name(_ value: CGPDFDictionaryRef, _ key: String) -> String? {
    var result: UnsafePointer<CChar>?
    guard CGPDFDictionaryGetName(value, key, &result), let result else { return nil }
    return String(cString: result)
}

private final class FontInventory {
    var resources = Set<CGPDFDictionaryRef>()
    var fonts = Set<String>()

    func inspect(_ resources: CGPDFDictionaryRef) {
        guard self.resources.insert(resources).inserted else { return }
        let inventory = Unmanaged.passUnretained(self).toOpaque()
        if let fonts = dictionary(resources, "Font") {
            CGPDFDictionaryApplyFunction(fonts, { _, object, context in
                var font: CGPDFDictionaryRef?
                if CGPDFObjectGetValue(object, .dictionary, &font), let font, let context {
                    Unmanaged<FontInventory>.fromOpaque(context).takeUnretainedValue().add(font)
                }
            }, inventory)
        }
        if let objects = dictionary(resources, "XObject") {
            CGPDFDictionaryApplyFunction(objects, { _, object, context in
                var stream: CGPDFStreamRef?
                if CGPDFObjectGetValue(object, .stream, &stream), let stream, let context,
                   let metadata = CGPDFStreamGetDictionary(stream),
                   let nested = dictionary(metadata, "Resources") {
                    Unmanaged<FontInventory>.fromOpaque(context).takeUnretainedValue().inspect(nested)
                }
            }, inventory)
        }
    }

    func add(_ font: CGPDFDictionaryRef) {
        let base = name(font, "BaseFont") ?? "(unnamed)"
        let subtype = name(font, "Subtype") ?? "?"
        var storage = font
        var descendants: CGPDFArrayRef?
        if CGPDFDictionaryGetArray(font, "DescendantFonts", &descendants), let descendants {
            var descendant: CGPDFDictionaryRef?
            if CGPDFArrayGetDictionary(descendants, 0, &descendant), let descendant {
                storage = descendant
            }
        }
        let descriptor = dictionary(storage, "FontDescriptor")
        let embedded = ["FontFile", "FontFile2", "FontFile3"].first { key in
            guard let descriptor else { return false }
            var stream: CGPDFStreamRef?
            return CGPDFDictionaryGetStream(descriptor, key, &stream)
        }
        let parts = base.split(separator: "+", maxSplits: 1)
        let subset = parts.count == 2 && parts[0].count == 6
            && parts[0].utf8.allSatisfy { (65...90).contains($0) }
        let postscript = subset ? String(parts[1]) : base
        // CoreText substitutes Times when asked for private system names.
        // Resolve the system serif through AppKit and verify the base face
        // before reporting its embedding flags for a variable instance.
        let installed: CTFont
        let instance: Bool
        if postscript.hasPrefix(".NewYork-"),
           let design = NSFont.systemFont(ofSize: 12).fontDescriptor.withDesign(.serif),
           let face = NSFont(descriptor: design, size: 12) {
            installed = face as CTFont
            instance = postscript.hasPrefix((CTFontCopyPostScriptName(installed) as String) + "_")
        } else {
            installed = CTFontCreateWithName(postscript as CFString, 12, nil)
            instance = false
        }
        let flags: String
        if !instance && CTFontCopyPostScriptName(installed) as String != postscript {
            flags = "font unavailable by this PostScript name"
        } else if let table = CTFontCopyTable(installed, 0x4f532f32, []) as Data?,
                  table.count >= 10 {
            let version = UInt16(table[0]) << 8 | UInt16(table[1])
            let embedding = UInt16(table[8]) << 8 | UInt16(table[9])
            flags = (instance ? "base face " : "") + String(format: "OS/2 v%u fsType=0x%04X", version, embedding)
        } else {
            flags = "no OS/2 table"
        }
        let status = embedded.map { subset ? "subset (\($0))" : "embedded (\($0))" }
            ?? "no font program in FontDescriptor"
        fonts.insert("\(postscript)\t\(subtype)\t\(status)\t\(flags)")
    }
}

// Keep the control PDFs independent of Linje's renderer and finalizer.
// A reader can return the right text for an unmapped glyph via ActualText.
// Test extraction and selection, not just the presence of a ToUnicode map.
private func checkText(_ url: URL, _ phrases: [String]) {
    guard let pdf = PDFDocument(url: url), let text = pdf.string else {
        fatalError("Cannot extract text from \(url.path)")
    }
    for phrase in phrases {
        let selections = pdf.findString(phrase, withOptions: [])
        guard text.components(separatedBy: phrase).count == 2, selections.count == 1,
              selections.first?.string == phrase else {
            fatalError("Expected one searchable and selectable ‘\(phrase)’ in \(url.path)")
        }
    }
    print("Text OK · \(url.deletingLastPathComponent().lastPathComponent)/\(url.lastPathComponent)")
}

private func checkSamples(fonts: URL, styles: URL, controls: URL) throws {
    let phrases = ["日本語", "简体中文", "繁體中文"]
    // Pair the full font samples with their corresponding pagination samples.
    let files = try FileManager.default.contentsOfDirectory(at: styles, includingPropertiesForKeys: nil)
        .filter { $0.pathExtension == "pdf" }
    guard !files.isEmpty else { fatalError("No styles at \(styles.path)") }
    for file in files {
        checkText(file, ["少ないほど良い", "少即是多"])
        checkText(fonts.appendingPathComponent(file.lastPathComponent), phrases + ["blåbær"])
    }

    guard let font = NSFont(name: "PingFangSC-Regular", size: 24) else {
        fatalError("Install PingFangSC-Regular to reproduce the Quartz font warning")
    }
    guard !FileManager.default.fileExists(atPath: controls.path) else {
        throw CocoaError(.fileWriteFileExists)
    }
    try FileManager.default.createDirectory(at: controls, withIntermediateDirectories: false)
    for (index, phrase) in ["少良即是多", phrases.joined()].enumerated() {
        let url = controls.appendingPathComponent("Quartz\(index).pdf")
        var rect = CGRect(x: 0, y: 0, width: 400, height: 100)
        guard let context = CGContext(url as CFURL, mediaBox: &rect, nil) else {
            fatalError("Cannot create \(url.path)")
        }
        context.beginPDFPage(nil)
        context.textPosition = CGPoint(x: 20, y: 45)
        let text = NSAttributedString(string: phrase, attributes: [.font: font])
        CTLineDraw(CTLineCreateWithAttributedString(text), context)
        context.endPDFPage()
        context.closePDF()
        checkText(url, [phrase])
    }
}

if CommandLine.arguments.dropFirst().first == "--check-samples" {
    let paths = CommandLine.arguments.dropFirst(2).map { URL(fileURLWithPath: $0, isDirectory: true) }
    guard paths.count == 3 else {
        fatalError("Usage: --check-samples FONT_DIR STYLE_DIR NEW_CONTROL_DIR")
    }
    try checkSamples(fonts: paths[0], styles: paths[1], controls: paths[2])
    exit(0)
}

for path in CommandLine.arguments.dropFirst() {
    let url = URL(fileURLWithPath: path)
    guard let pdf = CGPDFDocument(url as CFURL), pdf.numberOfPages > 0 else {
        fatalError("Cannot open PDF at \(path)")
    }
    let inventory = FontInventory()
    for number in 1...pdf.numberOfPages {
        var page = pdf.page(at: number)?.dictionary
        while let current = page {
            if let resources = dictionary(current, "Resources") {
                inventory.inspect(resources)
                break
            }
            page = dictionary(current, "Parent")
        }
    }
    print(url.lastPathComponent)
    for font in inventory.fonts.sorted() {
        print("  \(font)")
    }
}
