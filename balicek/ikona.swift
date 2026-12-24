import AppKit
import CoreGraphics

let slozka = URL(fileURLWithPath: CommandLine.arguments[0]).standardizedFileURL.deletingLastPathComponent()
let docasna = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
let sada = docasna.appendingPathComponent("TimeLapse.iconset")
try FileManager.default.createDirectory(at: sada, withIntermediateDirectories: true)
defer { try? FileManager.default.removeItem(at: docasna) }

let prostor = CGColorSpace(name: CGColorSpace.sRGB)!
func barva(_ r: CGFloat, _ g: CGFloat, _ b: CGFloat) -> CGColor {
    CGColor(srgbRed: r / 255, green: g / 255, blue: b / 255, alpha: 1)
}

func kresli(_ velikost: Int) throws -> Data {
    let platno = CGContext(data: nil, width: velikost, height: velikost, bitsPerComponent: 8,
                          bytesPerRow: 0, space: prostor,
                          bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    let meritko = CGFloat(velikost) / 1024
    platno.scaleBy(x: meritko, y: meritko)
    let ramecek = CGPath(roundedRect: CGRect(x: 100, y: 100, width: 824, height: 824),
                         cornerWidth: 184, cornerHeight: 184, transform: nil)
    platno.addPath(ramecek)
    platno.clip()
    let prechod = CGGradient(colorsSpace: prostor,
                             colors: [barva(34, 34, 31), barva(9, 17, 32)] as CFArray,
                             locations: nil)!
    platno.drawLinearGradient(prechod, start: CGPoint(x: 280, y: 920),
                               end: CGPoint(x: 730, y: 100), options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])

    let odstiny = [barva(244, 155, 94), barva(232, 175, 133), barva(177, 189, 213),
                   barva(143, 207, 255), barva(79, 159, 251), barva(50, 130, 240)]
    let sirka = CGFloat.pi / 3
    platno.setLineWidth(57)
    platno.setLineCap(.round)
    for (poradi, odstin) in odstiny.enumerated() {
        let uhel = -.pi / 2 - CGFloat(poradi) * sirka
        platno.setStrokeColor(odstin)
        platno.addArc(center: CGPoint(x: 512, y: 512), radius: 262,
                      startAngle: uhel - 0.15, endAngle: uhel - sirka + 0.15, clockwise: true)
        platno.strokePath()
    }

    platno.setStrokeColor(barva(161, 216, 255))
    platno.setLineWidth(46)
    platno.move(to: CGPoint(x: 350, y: 465))
    platno.addCurve(to: CGPoint(x: 674, y: 465), control1: CGPoint(x: 435, y: 584),
                    control2: CGPoint(x: 562, y: 583))
    platno.strokePath()

    let obraz = NSBitmapImageRep(cgImage: platno.makeImage()!)
    return obraz.representation(using: .png, properties: [:])!
}

for body in [16, 32, 128, 256, 512] {
    for hustota in [1, 2] {
        let pripona = hustota == 2 ? "@2x" : ""
        try kresli(body * hustota).write(to: sada.appendingPathComponent("icon_\(body)x\(body)\(pripona).png"))
    }
}
let prevod = Process()
prevod.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
prevod.arguments = ["-c", "icns", sada.path, "-o", docasna.appendingPathComponent("TimeLapse.icns").path]
try prevod.run()
prevod.waitUntilExit()
let cil = slozka.appendingPathComponent("TimeLapse.icns")
if prevod.terminationStatus == 0 {
    try Data(contentsOf: docasna.appendingPathComponent("TimeLapse.icns"))
        .write(to: cil, options: .atomic)
} else {
    // Náhradní zápis PNG bloků, pokud iconutil sadu nedokáže převést.
    func hlavicka(_ typ: String, _ delka: Int) -> Data {
        var data = Data(typ.utf8)
        var cislo = UInt32(delka).bigEndian
        withUnsafeBytes(of: &cislo) { data.append(contentsOf: $0) }
        return data
    }

    let formaty = [("icp4", 16), ("icp5", 32), ("ic11", 32), ("ic12", 64),
                   ("ic07", 128), ("ic08", 256), ("ic13", 256), ("ic09", 512),
                   ("ic14", 512), ("ic10", 1024)]
    var bloky = Data()
    for (typ, velikost) in formaty {
        let png = try kresli(velikost)
        bloky.append(hlavicka(typ, png.count + 8))
        bloky.append(png)
    }
    var icns = hlavicka("icns", bloky.count + 8)
    icns.append(bloky)
    try icns.write(to: cil, options: .atomic)
}
try kresli(1024).write(to: slozka.appendingPathComponent("ikona.png"), options: .atomic)
