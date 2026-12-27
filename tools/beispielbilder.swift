// Zeichnet die Bilder der Beispielsammlung: `swift tools/beispielbilder.swift <Ordner>`.
//
// Gezeichnet statt fotografiert, damit im Repository nichts liegt, woran ein
// anderer Rechte hat.
import AppKit

let folder = URL(fileURLWithPath: CommandLine.arguments[1])
try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)

struct Model {
    let file: String
    let kind: String
    let body: UInt32
    var trim: UInt32 = 0xC8_1D25
    var chassis: UInt32 = 0x2B2B2B
}

let models = [
    Model(file: "br01", kind: "dampf", body: 0x23262B),
    Model(file: "br44", kind: "dampf", body: 0x2A2D33),
    Model(file: "br64", kind: "tender", body: 0x26292E),
    Model(file: "v200", kind: "diesel", body: 0xA3202A, trim: 0xD8D3C8),
    Model(file: "v100", kind: "rangier", body: 0x9B1F28, trim: 0xD8D3C8),
    Model(file: "e94", kind: "krokodil", body: 0x2F5D3A, trim: 0x9BA39A),
    Model(file: "br103", kind: "elok", body: 0xE8D9B5, trim: 0x8E2A35),
    Model(file: "br218", kind: "diesel", body: 0x3F8F9B, trim: 0xE9E2CE),
    Model(file: "schnellzug", kind: "wagen", body: 0x2C5B3F, trim: 0x20402E),
    Model(file: "tee", kind: "wagen", body: 0xE8D9B5, trim: 0x8E2A35),
    Model(file: "speise", kind: "wagen", body: 0x8E2A35, trim: 0x5E1B23),
    Model(file: "gueter", kind: "gueter", body: 0x7A4A32),
    Model(file: "kessel", kind: "kessel", body: 0xC9CCD0, trim: 0x2F5FA3),
    Model(file: "hochbord", kind: "hochbord", body: 0x6B4A3A),
    Model(file: "schienenbus", kind: "wagen", body: 0xA3202A, trim: 0xE3D7C3),
]

func color(_ hex: UInt32, _ factor: CGFloat = 1) -> NSColor {
    NSColor(
        srgbRed: min(1, CGFloat((hex >> 16) & 255) / 255 * factor),
        green: min(1, CGFloat((hex >> 8) & 255) / 255 * factor), blue: min(1, CGFloat(hex & 255) / 255 * factor), alpha: 1)
}
func rect(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat, _ c: NSColor, _ r: CGFloat = 0) {
    c.setFill()
    NSBezierPath(roundedRect: NSRect(x: x, y: y, width: w, height: h), xRadius: r, yRadius: r).fill()
}
/// A body with light from above.
func body(_ x: CGFloat, _ y: CGFloat, _ w: CGFloat, _ h: CGFloat, _ hex: UInt32, _ r: CGFloat = 8) {
    let path = NSBezierPath(roundedRect: NSRect(x: x, y: y, width: w, height: h), xRadius: r, yRadius: r)
    NSGradient(colors: [color(hex, 0.72), color(hex), color(hex, 1.3)])?.draw(in: path, angle: 90)
}
func wheel(_ x: CGFloat, _ r: CGFloat, _ rim: NSColor) {
    let y: CGFloat = 170 + r
    func disc(_ q: CGFloat, _ c: NSColor) {
        c.setFill()
        NSBezierPath(ovalIn: NSRect(x: x - q, y: y - q, width: 2 * q, height: 2 * q)).fill()
    }
    disc(r, color(0x9A9DA1)); disc(r * 0.86, rim); disc(r * 0.7, color(0x1E1F22))
    rim.setStroke()
    for i in 0..<8 {
        let a = CGFloat(i) * .pi / 4, p = NSBezierPath()
        p.lineWidth = r * 0.1
        p.move(to: NSPoint(x: x, y: y)); p.line(to: NSPoint(x: x + cos(a) * r * 0.8, y: y + sin(a) * r * 0.8)); p.stroke()
    }
    disc(r * 0.22, color(0x9A9DA1))
}
func bogie(_ x: CGFloat, _ hex: UInt32, _ axles: Int = 2) {
    for i in 0..<axles { wheel(x + CGFloat(i) * 78, 30, color(0x55585C)) }
    rect(x - 30, 200, CGFloat(axles - 1) * 78 + 60, 22, color(hex), 6)
}
func windows(_ x: CGFloat, _ y: CGFloat, _ count: Int, _ step: CGFloat, _ w: CGFloat, _ h: CGFloat) {
    for i in 0..<count {
        let r = NSRect(x: x + CGFloat(i) * step, y: y, width: w, height: h)
        let p = NSBezierPath(roundedRect: r, xRadius: 5, yRadius: 5)
        NSGradient(colors: [color(0x5F7C8C), color(0xBFD6DF)])?.draw(in: p, angle: 70)
    }
}

for model in models {
    let image = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: 1200, pixelsHigh: 800, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true,
        isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: image)
    NSGradient(colors: [color(0xC9CDD2), color(0xF3F4F6)])?.draw(in: NSRect(x: 0, y: 0, width: 1200, height: 800), angle: 90)
    NSGradient(colors: [color(0xA7ABB0), color(0xC4C8CC)])?.draw(in: NSRect(x: 0, y: 0, width: 1200, height: 150), angle: 90)
    for i in 0..<20 { rect(20 + CGFloat(i) * 60, 142, 34, 16, color(0x5B4636), 2) }
    rect(0, 158, 1200, 12, color(0x8A8D91))
    let red = color(model.trim), b = model.body
    switch model.kind {
    case "dampf":
        for x in [250.0, 330] { wheel(x, 34, red) }
        for x in [430.0, 560, 690] { wheel(x, 58, red) }
        rect(420, 220, 290, 12, color(0xA9ACB0), 6)
        rect(190, 262, 660, 16, red)
        body(210, 290, 480, 120, b, 40); rect(180, 296, 40, 108, color(b, 0.8), 10)
        rect(240, 400, 46, 62, color(b, 0.9), 6); rect(400, 405, 60, 34, color(b, 1.1), 16); rect(530, 405, 60, 34, color(b, 1.1), 16)
        for x in [300.0, 380, 470, 600] { rect(x, 290, 6, 120, color(b, 1.5)) }
        body(680, 270, 150, 190, b); rect(668, 456, 178, 14, color(b, 0.7), 6); windows(705, 370, 1, 0, 60, 56)
        rect(872, 262, 270, 16, red); body(872, 278, 260, 140, b); rect(900, 414, 200, 22, color(0x15161A), 10)
        for x in [910.0, 985, 1035, 1100] { wheel(x, 32, red) }
        rect(720, 320, 70, 22, color(0xC9A24B), 3)
    case "tender":
        wheel(290, 34, red); for x in [410.0, 540, 670] { wheel(x, 54, red) }; wheel(790, 34, red)
        rect(400, 214, 280, 12, color(0xA9ACB0), 6); rect(210, 262, 700, 16, red)
        body(250, 285, 380, 110, b, 36); rect(290, 388, 44, 70, color(b, 0.9), 6); rect(430, 392, 56, 32, color(b, 1.1), 15)
        body(240, 278, 300, 60, b); body(620, 275, 150, 185, b); rect(608, 456, 174, 14, color(b, 0.7), 6)
        windows(650, 370, 1, 0, 58, 54); body(770, 275, 130, 150, b); rect(650, 320, 70, 20, color(0xC9A24B), 3)
    case "diesel", "elok":
        bogie(250, 0x2B2B2B, 3); bogie(790, 0x2B2B2B, 3)
        body(130, 225, 940, 190, b, 36); rect(140, 250, 920, 34, red); rect(180, 408, 840, 18, color(0x6D7176), 8)
        windows(165, 335, 1, 0, 90, 52); windows(945, 335, 1, 0, 90, 52)
        for i in 0..<5 { rect(330 + CGFloat(i) * 115, 325, 80, 56, color(b, 0.7), 4)
            for j in 0..<6 { rect(334 + CGFloat(i) * 115, 330 + CGFloat(j) * 8, 72, 3, color(b, 1.15)) } }
        if model.kind == "elok" {
            color(0xA8323C).setStroke()
            for x in [330.0, 800] { let p = NSBezierPath(); p.lineWidth = 6
                p.move(to: NSPoint(x: x, y: 426)); p.line(to: NSPoint(x: x + 70, y: 490)); p.line(to: NSPoint(x: x + 10, y: 545)); p.stroke()
                rect(x - 45, 542, 110, 8, color(0x6D7176), 4) }
        }
    case "rangier":
        bogie(300, 0x2B2B2B); bogie(790, 0x2B2B2B)
        body(170, 225, 380, 120, b, 10); body(690, 225, 340, 120, b, 10); body(540, 225, 160, 225, b, 10)
        rect(160, 225, 880, 22, red); rect(528, 444, 184, 14, color(0x6D7176), 6); windows(562, 365, 2, 62, 50, 58)
        for i in 0..<7 { rect(200 + CGFloat(i) * 46, 270, 34, 50, color(b, 0.72), 3) }
    case "krokodil":
        for x in [210.0, 300, 390, 810, 900, 990] { wheel(x, 42, color(0x5B5F63)) }
        rect(150, 238, 900, 18, color(0x33373B)); body(150, 256, 230, 90, b, 12); body(820, 256, 230, 90, b, 12)
        body(395, 250, 410, 170, b, 10); windows(415, 335, 1, 0, 60, 54); windows(725, 335, 1, 0, 60, 54)
        for i in 0..<3 { windows(510 + CGFloat(i) * 70, 345, 1, 0, 42, 40) }
        rect(380, 414, 440, 16, color(0x7E858B), 6)
        color(0x8E2A35).setStroke()
        for x in [430.0, 720] { let p = NSBezierPath(); p.lineWidth = 6
            p.move(to: NSPoint(x: x, y: 430)); p.line(to: NSPoint(x: x + 60, y: 488)); p.line(to: NSPoint(x: x, y: 540)); p.stroke()
            rect(x - 45, 538, 100, 8, color(0x6D7176), 4) }
    case "wagen":
        bogie(200, 0x2B2B2B); bogie(920, 0x2B2B2B)
        body(100, 225, 1000, 190, b, 12); rect(100, 320, 1000, 62, red); rect(110, 408, 980, 24, color(0x6D7176), 12)
        windows(170, 326, 9, 96, 70, 50); rect(112, 240, 40, 160, color(b, 0.8), 4); rect(1048, 240, 40, 160, color(b, 0.8), 4)
        rect(400, 215, 360, 14, color(0x2B2B2B), 4)
    case "gueter":
        wheel(330, 34, color(0x55585C)); wheel(870, 34, color(0x55585C)); rect(200, 226, 800, 16, color(0x2B2B2B))
        body(210, 242, 780, 200, b, 4); rect(200, 438, 800, 22, color(0x6D7176), 10); rect(500, 246, 200, 190, color(b, 0.82), 2)
        for i in 0..<24 { rect(214 + CGFloat(i) * 32.5, 246, 2, 190, color(b, 0.6)) }
        rect(240, 390, 80, 34, color(b, 0.55), 2); rect(880, 390, 80, 34, color(b, 0.55), 2)
    case "kessel":
        wheel(330, 34, color(0x55585C)); wheel(870, 34, color(0x55585C)); rect(200, 226, 800, 18, color(0x2B2B2B))
        for x in [290.0, 590, 880] { rect(x, 240, 30, 50, color(0x3A3D41)) }
        body(230, 270, 740, 160, b, 60); rect(570, 426, 70, 26, color(b, 0.8), 6); rect(380, 325, 440, 44, red, 4)
    default:
        wheel(330, 34, color(0x55585C)); wheel(870, 34, color(0x55585C)); rect(200, 226, 800, 16, color(0x2B2B2B))
        let coal = NSBezierPath(); coal.move(to: NSPoint(x: 220, y: 370))
        for i in 0...19 { coal.line(to: NSPoint(x: 220 + CGFloat(i) * 40, y: 385 + CGFloat((i * 37) % 23))) }
        coal.line(to: NSPoint(x: 980, y: 370)); color(0x1C1D20).setFill(); coal.fill()
        body(210, 242, 780, 135, b, 3); for i in 0..<9 { rect(230 + CGFloat(i) * 92, 242, 10, 135, color(b, 0.65)) }
    }
    let data = image.representation(using: .jpeg, properties: [.compressionFactor: 0.85])!
    try data.write(to: folder.appendingPathComponent("\(model.file).jpg"))
}
print("✓ \(models.count) Bilder in \(folder.path)")
