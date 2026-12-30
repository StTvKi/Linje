import AppKit

let url = URL(fileURLWithPath: CommandLine.arguments[1])
guard let app = Bundle(url: url),
      let name = app.object(forInfoDictionaryKey: "CFBundleIconFile") as? String,
      let icon = app.url(forResource: name, withExtension: nil),
      let image = NSImage(contentsOf: icon), image.isValid,
      let runtime = NSImage(contentsOfFile: CommandLine.arguments[2]), runtime.isValid,
      runtime.representations.contains(where: { $0.pixelsWide == 1024 && $0.pixelsHigh == 1024 })
else { fatalError("Missing or invalid icon for \(url.lastPathComponent)") }

let sizes = Set(image.representations.map { $0.pixelsWide })
precondition(sizes.isSuperset(of: [16, 32, 64, 128, 256, 512, 1024]), "Incomplete icon set")
let contents = try Data(contentsOf: icon)
let master = URL(fileURLWithPath: CommandLine.arguments[2])
let small = URL(fileURLWithPath: master.deletingPathExtension().path + "-16.png")
for source in [small, master] {
    let png = try Data(contentsOf: source)
    precondition(contents.range(of: png) != nil, "Missing \(source.lastPathComponent) in \(name)")
}
print("AppKit loaded \(name) at \(sizes.sorted()) pixels and verified the icon masters.")
