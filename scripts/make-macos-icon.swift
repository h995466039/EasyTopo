#!/usr/bin/env swift

import CoreGraphics
import Foundation
import ImageIO

private let canvas: CGFloat = 1024
private let safeMargin: CGFloat = 84
private let squircleExponent = 5.0

private struct IconRepresentation {
    let filename: String
    let pixels: Int
}

private let representations = [
    IconRepresentation(filename: "icon_16x16.png", pixels: 16),
    IconRepresentation(filename: "icon_16x16@2x.png", pixels: 32),
    IconRepresentation(filename: "icon_32x32.png", pixels: 32),
    IconRepresentation(filename: "icon_32x32@2x.png", pixels: 64),
    IconRepresentation(filename: "icon_128x128.png", pixels: 128),
    IconRepresentation(filename: "icon_128x128@2x.png", pixels: 256),
    IconRepresentation(filename: "icon_256x256.png", pixels: 256),
    IconRepresentation(filename: "icon_256x256@2x.png", pixels: 512),
    IconRepresentation(filename: "icon_512x512.png", pixels: 512),
    IconRepresentation(filename: "icon_512x512@2x.png", pixels: 1024),
]

private func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data("error: \(message)\n".utf8))
    exit(1)
}

private func printUsage() {
    print(
        """
        Usage: make-macos-icon.swift <output.icns> [--preview-png <output.png>]

        Generates the original EasyTopo macOS icon entirely offline.
        """
    )
}

private func squirclePath(
    size: CGFloat,
    margin: CGFloat,
    exponent: Double,
    segments: Int = 512
) -> CGPath {
    let path = CGMutablePath()
    let center = size / 2
    let radius = (size - 2 * margin) / 2

    for index in 0..<segments {
        let angle = 2 * Double.pi * Double(index) / Double(segments)
        let cosine = cos(angle)
        let sine = sin(angle)
        let xUnit = pow(abs(cosine), 2 / exponent) * (cosine < 0 ? -1 : 1)
        let yUnit = pow(abs(sine), 2 / exponent) * (sine < 0 ? -1 : 1)
        let point = CGPoint(
            x: center + CGFloat(xUnit) * radius,
            y: center + CGFloat(yUnit) * radius
        )

        if index == 0 {
            path.move(to: point)
        } else {
            path.addLine(to: point)
        }
    }

    path.closeSubpath()
    return path
}

private func srgbColor(_ hex: UInt32, colorSpace: CGColorSpace) -> CGColor {
    let red = CGFloat((hex >> 16) & 0xFF) / 255
    let green = CGFloat((hex >> 8) & 0xFF) / 255
    let blue = CGFloat(hex & 0xFF) / 255
    return CGColor(
        colorSpace: colorSpace,
        components: [red, green, blue, 1]
    )!
}

private func addNode(
    center: CGPoint,
    radius: CGFloat,
    to context: CGContext
) {
    context.fillEllipse(
        in: CGRect(
            x: center.x - radius,
            y: center.y - radius,
            width: radius * 2,
            height: radius * 2
        )
    )
}

private func renderIcon(pixelSize: Int) -> CGImage {
    guard let colorSpace = CGColorSpace(name: CGColorSpace.sRGB) else {
        fail("could not create the sRGB color space")
    }
    guard
        let context = CGContext(
            data: nil,
            width: pixelSize,
            height: pixelSize,
            bitsPerComponent: 8,
            bytesPerRow: 0,
            space: colorSpace,
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        )
    else {
        fail("could not create the \(pixelSize)x\(pixelSize) bitmap context")
    }

    let size = CGFloat(pixelSize)
    let scale = size / canvas
    context.setAllowsAntialiasing(true)
    context.setShouldAntialias(true)
    context.translateBy(x: 0, y: size)
    context.scaleBy(x: 1, y: -1)

    let body = squirclePath(
        size: size,
        margin: safeMargin * scale,
        exponent: squircleExponent
    )
    let topColor = srgbColor(0x2773DB, colorSpace: colorSpace)
    let bottomColor = srgbColor(0x144FAE, colorSpace: colorSpace)
    guard
        let gradient = CGGradient(
            colorsSpace: colorSpace,
            colors: [topColor, bottomColor] as CFArray,
            locations: [0, 1]
        )
    else {
        fail("could not create the icon gradient")
    }

    context.saveGState()
    context.addPath(body)
    context.clip()
    context.drawLinearGradient(
        gradient,
        start: CGPoint(x: size / 2, y: 0),
        end: CGPoint(x: size / 2, y: size),
        options: []
    )
    context.restoreGState()

    let top = CGPoint(x: 512 * scale, y: 292 * scale)
    let left = CGPoint(x: 326 * scale, y: 508 * scale)
    let right = CGPoint(x: 698 * scale, y: 508 * scale)
    let bottom = CGPoint(x: 512 * scale, y: 724 * scale)

    context.setStrokeColor(
        CGColor(colorSpace: colorSpace, components: [1, 1, 1, 1])!
    )
    context.setFillColor(
        CGColor(colorSpace: colorSpace, components: [1, 1, 1, 1])!
    )
    context.setLineWidth(52 * scale)
    context.setLineCap(.round)
    context.setLineJoin(.round)

    for (start, end) in [
        (top, left),
        (top, right),
        (left, bottom),
        (right, bottom),
    ] {
        context.move(to: start)
        context.addLine(to: end)
    }
    context.strokePath()

    let nodeRadius = 60 * scale
    for node in [top, left, right, bottom] {
        addNode(center: node, radius: nodeRadius, to: context)
    }

    guard let image = context.makeImage() else {
        fail("could not finalize the \(pixelSize)x\(pixelSize) icon image")
    }
    return image
}

private func writePNG(_ image: CGImage, to url: URL) {
    guard
        let destination = CGImageDestinationCreateWithURL(
            url as CFURL,
            "public.png" as CFString,
            1,
            nil
        )
    else {
        fail("could not create PNG destination \(url.path)")
    }
    CGImageDestinationAddImage(destination, image, nil)
    guard CGImageDestinationFinalize(destination) else {
        fail("could not write PNG \(url.path)")
    }
}

private func runIconutil(iconset: URL, output: URL) {
    let process = Process()
    process.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
    process.arguments = [
        "-c",
        "icns",
        iconset.path,
        "-o",
        output.path,
    ]
    process.standardOutput = FileHandle.standardOutput
    process.standardError = FileHandle.standardError

    do {
        try process.run()
    } catch {
        fail("could not run iconutil: \(error.localizedDescription)")
    }
    process.waitUntilExit()
    guard process.terminationStatus == 0 else {
        fail("iconutil exited with status \(process.terminationStatus)")
    }
}

var arguments = Array(CommandLine.arguments.dropFirst())
var outputPath: String?
var previewPath: String?
var index = 0

while index < arguments.count {
    let argument = arguments[index]
    switch argument {
    case "-h", "--help":
        printUsage()
        exit(0)
    case "--preview-png":
        guard index + 1 < arguments.count else {
            fail("--preview-png requires a file path")
        }
        previewPath = arguments[index + 1]
        index += 2
    default:
        guard !argument.hasPrefix("-") else {
            fail("unknown option \(argument)")
        }
        guard outputPath == nil else {
            fail("expected one output path, found \(argument)")
        }
        outputPath = argument
        index += 1
    }
}

guard let outputPath else {
    printUsage()
    fail("missing output .icns path")
}

let fileManager = FileManager.default
let outputURL = URL(fileURLWithPath: outputPath).standardizedFileURL
var outputIsDirectory = ObjCBool(false)
if fileManager.fileExists(atPath: outputURL.path, isDirectory: &outputIsDirectory),
    outputIsDirectory.boolValue
{
    fail("output path is a directory: \(outputURL.path)")
}
do {
    try fileManager.createDirectory(
        at: outputURL.deletingLastPathComponent(),
        withIntermediateDirectories: true
    )
} catch {
    fail("could not create output directory: \(error.localizedDescription)")
}

let temporaryRoot = fileManager.temporaryDirectory.appendingPathComponent(
    "easytopo-icon-\(UUID().uuidString)",
    isDirectory: true
)
defer {
    try? fileManager.removeItem(at: temporaryRoot)
}
do {
    try fileManager.createDirectory(
        at: temporaryRoot,
        withIntermediateDirectories: true
    )
} catch {
    fail("could not create temporary directory: \(error.localizedDescription)")
}

let iconsetURL = temporaryRoot.appendingPathComponent(
    "EasyTopo.iconset",
    isDirectory: true
)
do {
    try fileManager.createDirectory(
        at: iconsetURL,
        withIntermediateDirectories: true
    )
} catch {
    fail("could not create iconset directory: \(error.localizedDescription)")
}

for representation in representations {
    let image = renderIcon(pixelSize: representation.pixels)
    writePNG(
        image,
        to: iconsetURL.appendingPathComponent(representation.filename)
    )
}

let temporaryICNS = temporaryRoot.appendingPathComponent("EasyTopo.icns")
runIconutil(iconset: iconsetURL, output: temporaryICNS)

do {
    let icnsData = try Data(contentsOf: temporaryICNS)
    try icnsData.write(to: outputURL, options: .atomic)
} catch {
    fail("could not write \(outputURL.path): \(error.localizedDescription)")
}

if let previewPath {
    let previewURL = URL(fileURLWithPath: previewPath).standardizedFileURL
    var previewIsDirectory = ObjCBool(false)
    if fileManager.fileExists(
        atPath: previewURL.path,
        isDirectory: &previewIsDirectory
    ), previewIsDirectory.boolValue {
        fail("preview path is a directory: \(previewURL.path)")
    }
    do {
        try fileManager.createDirectory(
            at: previewURL.deletingLastPathComponent(),
            withIntermediateDirectories: true
        )
    } catch {
        fail("could not create preview directory: \(error.localizedDescription)")
    }

    let temporaryPreview = temporaryRoot.appendingPathComponent(
        "EasyTopo-preview.png"
    )
    writePNG(renderIcon(pixelSize: 1024), to: temporaryPreview)
    do {
        let previewData = try Data(contentsOf: temporaryPreview)
        try previewData.write(to: previewURL, options: .atomic)
    } catch {
        fail("could not write preview PNG: \(error.localizedDescription)")
    }
}

