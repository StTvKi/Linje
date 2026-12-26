import AppKit

let url = URL(fileURLWithPath: CommandLine.arguments[1])
guard let app = Bundle(url: url),
      let name = app.object(forInfoDictionaryKey: "CFBundleIconFile") as? String,
      let icon = app.url(forResource: name, withExtension: nil),
      let image = NSImage(contentsOf: icon), image.isValid,
      let runtime = NSImage(contentsOfFile: CommandLine.arguments[2]), runtime.isValid,
      runtime.representations.contains(where: { $0.pixelsWide == 1024 && $0.pixelsHigh == 1024 })
else { fatalError("Missing or invalid Linje Layout icon") }

let sizes = Set(image.representations.map { $0.pixelsWide })
precondition(sizes.isSuperset(of: [16, 32, 64, 128, 256, 512, 1024]), "Incomplete icon set")
print("AppKit loaded \(name) at \(sizes.sorted()) pixels and the runtime Dock icon.")
