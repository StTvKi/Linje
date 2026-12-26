// Inspect PDFKit's accessibility objects in our own hidden view. Does not
// activate VoiceOver or require access to other applications.
import AppKit
import PDFKit

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data((message + "\n").utf8))
    exit(1)
}

guard CommandLine.arguments.count == 2,
      let pdf = PDFDocument(url: URL(fileURLWithPath: CommandLine.arguments[1])) else {
    fail("Usage: swift inspect-pdf-accessibility.swift target/styles/Corporate.pdf")
}

let app = NSApplication.shared
app.setActivationPolicy(.prohibited)
let rect = NSMakeRect(0, 0, 900, 1000)
let window = NSWindow(contentRect: rect, styleMask: .borderless, backing: .buffered, defer: false)
let view = PDFView(frame: rect)
window.contentView = view
view.document = pdf
view.autoScales = true
view.layoutDocumentView()
view.layoutSubtreeIfNeeded()
RunLoop.current.run(until: Date().addingTimeInterval(0.2))

// The style fixture has a cover and contents before the bookmarked body.
// Compare what PDFKit exposes to assistive clients with the reader's outline.
func normalized(_ text: String) -> String {
    text.split(whereSeparator: { $0.isWhitespace }).joined(separator: " ")
}

var headings = [String]()
var linkNames = [String]()
var imageNames = [String]()
var counts = [String: Int]()
var visited = Set<ObjectIdentifier>()
func visit(_ object: AnyObject) {
    guard visited.insert(ObjectIdentifier(object)).inserted,
          let element = object as? NSAccessibilityProtocol else { return }
    if let role = element.accessibilityRole()?.rawValue {
        counts[role, default: 0] += 1
        switch role {
        case "AXHeading":
            guard let level = element.accessibilityValue() as? Int,
                  let title = element.accessibilityTitle(), !normalized(title).isEmpty else {
                fail("Heading without level or title")
            }
            headings.append("\(level) \(normalized(title))")
        case "AXLink":
            linkNames.append(normalized(element.accessibilityTitle() ?? element.accessibilityLabel() ?? ""))
        case "AXImage":
            imageNames.append(normalized(element.accessibilityLabel() ?? ""))
        default:
            break
        }
    }
    for child in element.accessibilityChildren() ?? [] {
        visit(child as AnyObject)
    }
}
visit(view)

var annotations = [String]()
for index in 0..<pdf.pageCount {
    guard let page = pdf.page(at: index) else { fail("Missing page \(index + 1)") }
    for link in page.annotations where link.type == "Link" {
        guard let label = link.contents, !label.isEmpty else {
            fail("Unnamed link on page \(index + 1)")
        }
        annotations.append(normalized(label))
    }
}
for role in ["AXHeading", "AXList", "AXTable", "AXRow", "AXCell", "AXLink"] {
    guard let count = counts[role], count > 0 else { fail("Missing \(role)") }
    print("\(role) \(count)")
}
guard linkNames.sorted() == annotations.sorted(), !linkNames.contains("") else {
    fail("Accessible link names differ from the PDF annotations")
}

// The only image roles in the sample are its five display equations.
let symbols = ["η", "∑", "√", "A =", "∫"]
guard imageNames.count == symbols.count,
      zip(imageNames, symbols).allSatisfy({ $0.contains($1) }) else {
    fail("Unexpected display formula labels or order \(imageNames)")
}

var outlineHeadings = [String]()
func collect(_ parent: PDFOutline, level: Int) {
    for index in 0..<parent.numberOfChildren {
        guard let item = parent.child(at: index), let title = item.label else {
            fail("Missing bookmark title")
        }
        outlineHeadings.append("\(level) \(normalized(title))")
        collect(item, level: level + 1)
    }
}

// Follow the last top-level bookmark in the sample at different reader zooms.
guard let outline = pdf.outlineRoot, outline.numberOfChildren > 0,
      let destination = outline.child(at: outline.numberOfChildren - 1)?.destination,
      let target = destination.page, target.bounds(for: .mediaBox).contains(destination.point) else {
    fail("Missing or unpositioned chapter bookmark")
}
collect(outline, level: 1)
guard headings.count == outlineHeadings.count + 2,
      headings.prefix(2).allSatisfy({ $0.hasPrefix("1 ") }),
      headings.dropFirst(2).elementsEqual(outlineHeadings) else {
    fail("Accessibility headings differ from the bookmark order, names or levels")
}
print("Checked \(headings.count) headings, \(linkNames.count) link names and \(imageNames.count) formulas")
view.autoScales = false
for zoom: CGFloat in [0.75, 1.25, 2] {
    view.goToFirstPage(nil)
    view.scaleFactor = zoom
    view.go(to: destination)
    RunLoop.current.run(until: Date().addingTimeInterval(0.2))
    guard abs(view.scaleFactor - zoom) < 0.001, view.visiblePages.contains(target) else {
        fail("Bookmark did not reach its page at scale \(zoom)")
    }
    print("Bookmark page \(pdf.index(for: target) + 1) at \(Int(zoom * 100))%")
}
