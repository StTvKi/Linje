// The MCP fixture uses the same style, content and page size for both exports.
// Measure the saved PDF independently of the layout reported by the apps.
import PDFKit

let arguments = CommandLine.arguments
let expected = Double(arguments[1])!
for path in arguments.dropFirst(2) {
    let document = PDFDocument(url: URL(fileURLWithPath: path))!
    func positions(_ text: String) -> [Double] {
        document.findString(text, withOptions: []).map { match in
            Double(match.bounds(for: match.pages[0]).minX) * 25.4 / 72
        }
    }
    let common = positions("Basis")
    let local = positions("Local")
    precondition(common.count > 4 && common.allSatisfy { abs($0 - expected) < 0.05 },
                 "\(path) expected \(expected) mm, got \(common)")
    precondition(local.count == 1 && abs(local[0] - expected) > 0.05,
                 "\(path) expected one independent table, got \(local)")
}
