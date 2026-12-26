import Foundation
import CoreImage
import ImageIO
import UniformTypeIdentifiers
import Darwin

struct Zprava: Error {
    let text: String
    init(_ text: String) { self.text = text }
}

func most(_ prace: () throws -> Void) -> UnsafeMutablePointer<CChar>? {
    autoreleasepool {
        do { try prace(); return nil }
        catch let chyba as Zprava { return strdup(chyba.text) }
        catch { return strdup(t("Operace selhala. \(error.localizedDescription)", "The operation failed. \(error.localizedDescription)")) }
    }
}

func adresa(_ cesta: UnsafePointer<CChar>) -> URL {
    URL(fileURLWithFileSystemRepresentation: cesta, isDirectory: false, relativeTo: nil)
}

func docasna(_ cil: URL) throws -> URL {
    guard !FileManager.default.fileExists(atPath: cil.path) else {
        throw Zprava(t("Cílový soubor už existuje.", "The destination file already exists."))
    }
    return cil.deletingLastPathComponent().appendingPathComponent(".timelapse-\(UUID().uuidString)")
}

func presun(_ zdroj: URL, _ cil: URL) throws {
    try zdroj.withUnsafeFileSystemRepresentation { a in
        try cil.withUnsafeFileSystemRepresentation { b in
            if renamex_np(a!, b!, UInt32(RENAME_EXCL)) == 0 { return }
            let chyba = errno
            if chyba == EEXIST { throw Zprava(t("Cílový soubor už existuje.", "The destination file already exists.")) }
            guard chyba == ENOTSUP || chyba == EINVAL else {
                throw Zprava(t("Výsledný soubor se nepodařilo přejmenovat.", "Couldn’t rename the output file."))
            }
            // Fotky i video zapisujeme do souboru. Na exFAT nejprve obsadíme jeho jméno.
            try presunSoubor(a!, b!)
        }
    }
}

private func presunSoubor(_ a: UnsafePointer<CChar>, _ b: UnsafePointer<CChar>) throws {
    let soubor = Darwin.open(b, O_WRONLY | O_CREAT | O_EXCL, mode_t(0o600))
    guard soubor >= 0 else {
        if errno == EEXIST { throw Zprava(t("Cílový soubor už existuje.", "The destination file already exists.")) }
        throw Zprava(t("Cílový soubor se nepodařilo vytvořit.", "Couldn’t create the destination file."))
    }
    defer { Darwin.close(soubor) }
    if Darwin.rename(a, b) != 0 {
        Darwin.unlink(b)
        throw Zprava(t("Výsledný soubor se nepodařilo přejmenovat.", "Couldn’t rename the output file."))
    }
}

// Stejnou větev jako na exFAT lze takto vyzkoušet i na APFS.
@_cdecl("tl_test_presun")
func testPresun(_ a: UnsafePointer<CChar>, _ b: UnsafePointer<CChar>) -> Bool {
    do { try presunSoubor(a, b); return true }
    catch { return false }
}

let srgb = CGColorSpace(name: CGColorSpace.sRGB)!
let pracovni = CGColorSpace(name: CGColorSpace.extendedLinearITUR_2020)!
// Společný kontext by dekódování RAW řadil za sebe, proto má každé vlákno vlastní.
private let klicKontextu = "timelapse.kontext"
private final class Kontext {
    let ci = CIContext(options: [.workingColorSpace: pracovni, .cacheIntermediates: false, .memoryTarget: 384])
    let zamek = NSLock()
}

private let kontexty = NSHashTable<Kontext>.weakObjects()
private let zamekKontextu = NSLock()

private func kontext() -> Kontext {
    if let k = Thread.current.threadDictionary[klicKontextu] as? Kontext { return k }
    let k = Kontext()
    Thread.current.threadDictionary[klicKontextu] = k
    zamekKontextu.withLock { kontexty.add(k) }
    return k
}

// Jen o stažení požádá a nečeká na něj. Mimo iCloud skončí chybou.
@_cdecl("tl_stahni")
func stahni(_ cesta: UnsafePointer<CChar>) -> UnsafeMutablePointer<CChar>? {
    most { try FileManager.default.startDownloadingUbiquitousItem(at: adresa(cesta)) }
}

@_cdecl("tl_uvolni")
func uvolni() {
    autoreleasepool {
        let seznam = zamekKontextu.withLock { kontexty.allObjects }
        for k in seznam where k.zamek.try() {
            defer { k.zamek.unlock() }
            k.ci.clearCaches()
        }
    }
}

private func overJpeg(_ url: URL, cely: Bool) throws -> Bool {
    if cely { return uplnyJpeg(try Data(contentsOf: url, options: .mappedIfSafe)) }
    let soubor = try FileHandle(forReadingFrom: url)
    defer { try? soubor.close() }
    let delka = try soubor.seekToEnd()
    let pocet = min(delka, 4096)
    try soubor.seek(toOffset: delka - pocet)
    let konec = try soubor.read(upToCount: Int(pocet))
    return konec?.range(of: Data([0xff, 0xd9])) != nil
}

@_cdecl("tl_test_jpeg")
func testJpeg(_ cesta: UnsafePointer<CChar>, _ cely: Bool) -> Bool {
    (try? overJpeg(adresa(cesta), cely: cely)) == true
}

// Bez téhle kontroly by chybějící oprávnění vypadalo jako poškozený soubor.
private func overPristup(_ url: URL) throws {
    guard FileManager.default.fileExists(atPath: url.path) else {
        throw Zprava(t("Soubor neexistuje.", "The file doesn’t exist."))
    }
    guard FileManager.default.isReadableFile(atPath: url.path) else {
        throw Zprava(t("Soubor nejde přečíst, chybí oprávnění.", "You don’t have permission to read the file."))
    }
}

// ImageIO vrátí i z useknutého PNG úplný, ale černý obraz. Projdeme délky bloků až ke koncovému.
private func uplnyPng(_ data: Data) -> Bool {
    data.withUnsafeBytes { bajty in
        var i = 8
        while i <= bajty.count - 8 {
            if bajty[(i + 4)..<(i + 8)].elementsEqual("IEND".utf8) { return true }
            let delka = bajty[i..<(i + 4)].reduce(0) { $0 << 8 | Int($1) }
            guard delka <= bajty.count - i - 12 else { return false }
            i += 12 + delka
        }
        return false
    }
}

func zdroj(_ url: URL, cely: Bool = false) throws -> CGImageSource {
    try overPristup(url)
    guard let s = CGImageSourceCreateWithURL(url as CFURL, [kCGImageSourceShouldCache: false] as CFDictionary),
          CGImageSourceGetCount(s) > 0 else {
        throw Zprava(t("Soubor je poškozený nebo má nepodporovaný formát.", "The file is damaged or uses an unsupported format."))
    }
    let typ = CGImageSourceGetType(s) as String?
    if typ == UTType.jpeg.identifier {
        guard try overJpeg(url, cely: cely) else { throw Zprava(t("Obrázek JPEG je poškozený nebo neúplný.", "The JPEG image is damaged or incomplete.")) }
    }
    if typ == UTType.png.identifier {
        guard uplnyPng(try Data(contentsOf: url, options: .mappedIfSafe)) else {
            throw Zprava(t("Obrázek PNG je poškozený nebo neúplný.", "The PNG image is damaged or incomplete."))
        }
    }
    return s
}

// ImageIO umí vrátit obraz i z JPEG bez koncové značky. Značky ověříme bez dekódování pixelů.
private func uplnyJpeg(_ data: Data) -> Bool {
    data.withUnsafeBytes { bajty in
        guard bajty.count >= 4, bajty[0] == 255, bajty[1] == 216 else { return false }
        var i = 2
        var sken = false
        while i < bajty.count {
            if bajty[i] != 255 {
                guard sken else { return false }
                i += 1
                continue
            }
            i += 1
            while i < bajty.count, bajty[i] == 255 { i += 1 }
            guard i < bajty.count else { return false }
            let znacka = bajty[i]
            i += 1
            if znacka == 217 { return sken }
            if sken && (znacka == 0 || (208...215).contains(znacka)) { continue }
            guard i + 1 < bajty.count else { return false }
            let delka = Int(bajty[i]) * 256 + Int(bajty[i + 1])
            guard delka >= 2, delka <= bajty.count - i else { return false }
            i += delka
            if znacka == 218 { sken = true }
        }
        return false
    }
}

func vlastnosti(_ zdroj: CGImageSource) throws -> [CFString: Any] {
    guard let p = CGImageSourceCopyPropertiesAtIndex(zdroj, 0, nil) as? [CFString: Any],
          p[kCGImagePropertyPixelWidth] is UInt32, p[kCGImagePropertyPixelHeight] is UInt32,
          CGImageSourceGetStatusAtIndex(zdroj, 0) == .statusComplete else {
        throw Zprava(t("Obrázek je poškozený nebo neúplný.", "The image is damaged or incomplete."))
    }
    return p
}

@_cdecl("tl_meta")
func metadata(_ cesta: UnsafePointer<CChar>, _ rozmer: UnsafeMutablePointer<UInt32>,
              _ cisla: UnsafeMutablePointer<Double>,
              _ texty: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>) -> UnsafeMutablePointer<CChar>? {
    most {
        let p = try vlastnosti(zdroj(adresa(cesta)))
        let exif = p[kCGImagePropertyExifDictionary] as? [CFString: Any] ?? [:]
        let tiff = p[kCGImagePropertyTIFFDictionary] as? [CFString: Any] ?? [:]
        let w = p[kCGImagePropertyPixelWidth] as? UInt32 ?? 0
        let h = p[kCGImagePropertyPixelHeight] as? UInt32 ?? 0
        let otoc = (5...8).contains(p[kCGImagePropertyOrientation] as? Int ?? 1)
        rozmer[0] = otoc ? h : w
        rozmer[1] = otoc ? w : h
        cisla[0] = exif[kCGImagePropertyExifExposureTime] as? Double ?? .nan
        let clona = exif[kCGImagePropertyExifFNumber] as? Double ?? 0
        cisla[1] = clona > 0 ? clona : .nan
        cisla[2] = (exif[kCGImagePropertyExifISOSpeedRatings] as? [Double])?.first
            ?? exif[kCGImagePropertyExifISOSpeed] as? Double
            ?? exif[kCGImagePropertyExifStandardOutputSensitivity] as? Double ?? .nan
        cisla[3] = exif[kCGImagePropertyExifExposureBiasValue] as? Double ?? .nan
        cisla[4] = .nan
        if let datum = exif[kCGImagePropertyExifDateTimeOriginal] as? String {
            let format = DateFormatter()
            format.locale = Locale(identifier: "en_US_POSIX")
            format.timeZone = TimeZone(secondsFromGMT: 0)
            format.dateFormat = "yyyy:MM:dd HH:mm:ss"
            if let cas = format.date(from: datum) {
                let podsekunda = exif[kCGImagePropertyExifSubsecTimeOriginal] as? String ?? ""
                // Některé fotoaparáty text doplňují mezerami.
                let cislice = podsekunda.trimmingCharacters(in: .whitespacesAndNewlines)
                cisla[4] = cas.timeIntervalSince1970 + (Double("0." + cislice) ?? 0)
            }
        }
        texty[0] = strdup(tiff[kCGImagePropertyTIFFModel] as? String ?? "")
        texty[1] = strdup(exif[kCGImagePropertyExifLensModel] as? String ?? "")
    }
}

func raw(_ url: URL) throws -> CIRAWFilter {
    try overPristup(url)
    guard let filtr = CIRAWFilter(imageURL: url) else {
        throw Zprava(t("RAW je poškozený nebo tento fotoaparát není podporovaný.", "The RAW file is damaged or the camera is unsupported."))
    }
    return filtr
}

@_cdecl("tl_dekoder")
func dekoder(_ cesta: UnsafePointer<CChar>, _ verze: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>,
             _ hodnoty: UnsafeMutablePointer<Float>) -> UnsafeMutablePointer<CChar>? {
    most {
        let f = try raw(adresa(cesta))
        verze.pointee = strdup(f.decoderVersion.rawValue)
        hodnoty[0] = f.neutralTemperature
        hodnoty[1] = f.neutralTint
        hodnoty[2] = f.baselineExposure
    }
}

/// Náhled vložený fotoaparátem. Slouží jen k rychlému zobrazení po importu.
@_cdecl("tl_nahled")
func nahled(_ cesta: UnsafePointer<CChar>, _ maximum: UInt32, _ stav: UnsafeMutableRawPointer,
            _ alokuj: Alokuj) -> UnsafeMutablePointer<CChar>? {
    most {
        let s = try zdroj(adresa(cesta))
        guard let cg = CGImageSourceCreateThumbnailAtIndex(s, 0, [
            kCGImageSourceCreateThumbnailFromImageIfAbsent: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: maximum
        ] as CFDictionary) else { throw Zprava(t("Fotografie nemá čitelný náhled.", "The photo has no readable preview.")) }
        guard let cil = alokuj(stav, UInt32(cg.width), UInt32(cg.height)),
              let kresba = CGContext(data: cil, width: cg.width, height: cg.height, bitsPerComponent: 8,
                                     bytesPerRow: cg.width * 4, space: srgb,
                                     bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue) else {
            throw Zprava(t("Na náhled není dost paměti.", "Not enough memory for the preview."))
        }
        kresba.draw(cg, in: CGRect(x: 0, y: 0, width: cg.width, height: cg.height))
    }
}

typealias Alokuj = @convention(c) (UnsafeMutableRawPointer, UInt32, UInt32) -> UnsafeMutableRawPointer?

@_cdecl("tl_nacti")
func nacti(_ cesta: UnsafePointer<CChar>, _ jeRaw: Bool, _ maximum: UInt32,
           _ verze: UnsafePointer<CChar>?, _ hodnoty: UnsafePointer<Float>?, _ stav: UnsafeMutableRawPointer, _ alokuj: Alokuj)
    -> UnsafeMutablePointer<CChar>? {
    most {
        let url = adresa(cesta)
        let obraz: CIImage
        var rastr: CGImage?
        var orientace: Int32 = 1
        if jeRaw {
            let f = try raw(url)
            if let verze {
                let id = String(cString: verze)
                if f.decoderVersion.rawValue != id {
                    guard let zadana = f.supportedDecoderVersions.first(where: { $0.rawValue == id }) else {
                        throw Zprava(t("Požadovaná verze RAW dekodéru není dostupná.", "The requested RAW decoder version is unavailable."))
                    }
                    f.decoderVersion = zadana
                }
            }
            f.isDraftModeEnabled = false
            f.extendedDynamicRangeAmount = 1
            f.boostAmount = 0
            f.boostShadowAmount = 0
            f.shadowBias = 0
            if f.isLocalToneMapSupported { f.localToneMapAmount = 0 }
            f.isGamutMappingEnabled = false
            if f.isLensCorrectionSupported { f.isLensCorrectionEnabled = true }
            if f.isSharpnessSupported { f.sharpnessAmount = 0 }
            if f.isContrastSupported { f.contrastAmount = 0 }
            if f.isDetailSupported { f.detailAmount = 0 }
            if f.isMoireReductionSupported { f.moireReductionAmount = 0 }
            if f.isLuminanceNoiseReductionSupported { f.luminanceNoiseReductionAmount = 0 }
            if f.isColorNoiseReductionSupported { f.colorNoiseReductionAmount = 0 }
            // Vyvážení bílé a základní expozice musí být v celé sekvenci stejné.
            if let hodnoty {
                f.neutralTemperature = hodnoty[0]
                f.neutralTint = hodnoty[1]
                f.baselineExposure = hodnoty[2]
            }
            f.exposure = 0
            if maximum > 0 {
                f.scaleFactor = Float(min(1, Double(maximum) / max(f.nativeSize.width, f.nativeSize.height)))
            }
            guard let vystup = f.outputImage else { throw Zprava(t("RAW se nepodařilo vyvolat.", "Couldn’t develop the RAW photo.")) }
            // Pevné zesílení zachovává poměr expozic i hodnoty světel nad jedničkou.
            obraz = vystup.applyingFilter("CIExposureAdjust", parameters: [kCIInputEVKey: 1.0])
        } else {
            let s = try zdroj(url, cely: true)
            let p = try vlastnosti(s)
            let w = p[kCGImagePropertyPixelWidth] as? UInt32 ?? 0
            let h = p[kCGImagePropertyPixelHeight] as? UInt32 ?? 0
            let delsi = max(w, h)
            let cg: CGImage?
            if maximum > 0, delsi > maximum, (p[kCGImagePropertyDepth] as? Int ?? 8) <= 8 {
                cg = CGImageSourceCreateThumbnailAtIndex(s, 0, [
                    kCGImageSourceCreateThumbnailFromImageAlways: true,
                    kCGImageSourceThumbnailMaxPixelSize: maximum
                ] as CFDictionary)
            } else {
                cg = CGImageSourceCreateImageAtIndex(s, 0, nil)
            }
            guard let cg, CGImageSourceGetStatusAtIndex(s, 0) == .statusComplete else {
                throw Zprava(t("Obrázek je poškozený nebo neúplný.", "The image is damaged or incomplete."))
            }
            let prostor = cg.colorSpace.flatMap { $0.name == nil && $0.copyICCData() == nil && $0.model == .rgb ? nil : $0 } ?? srgb
            let barevny = prostor == cg.colorSpace ? cg : (cg.copy(colorSpace: prostor) ?? cg)
            rastr = barevny
            orientace = p[kCGImagePropertyOrientation] as? Int32 ?? 1
            obraz = CIImage(cgImage: barevny).oriented(forExifOrientation: orientace)
        }
        let plocha = obraz.extent
        guard !plocha.isInfinite, plocha.width > 0, plocha.height > 0,
              plocha.width <= Double(UInt32.max), plocha.height <= Double(UInt32.max) else {
            throw Zprava(t("Obrázek má neplatné rozměry.", "The image has invalid dimensions."))
        }
        let pomer = maximum == 0 ? 1 : min(1, Double(maximum) / max(plocha.width, plocha.height))
        let w = UInt32(max(1, floor(plocha.width * pomer)))
        let h = UInt32(max(1, floor(plocha.height * pomer)))
        guard let cil = alokuj(stav, w, h) else { throw Zprava(t("Na obrázek není dost paměti.", "Not enough memory for the image.")) }
        if let rastr {
            let bity = CGBitmapInfo.floatComponents.rawValue | CGBitmapInfo.byteOrder16Little.rawValue
                | CGImageAlphaInfo.premultipliedLast.rawValue
            if let kresba = CGContext(data: cil, width: Int(w), height: Int(h), bitsPerComponent: 16,
                                     bytesPerRow: Int(w) * 8, space: pracovni, bitmapInfo: bity) {
                kresba.setBlendMode(.copy)
                kresba.interpolationQuality = .high
                kresba.scaleBy(x: Double(w) / plocha.width, y: Double(h) / plocha.height)
                kresba.translateBy(x: -plocha.minX, y: -plocha.minY)
                kresba.concatenate(CIImage(cgImage: rastr).orientationTransform(forExifOrientation: orientace))
                kresba.draw(rastr, in: CGRect(x: 0, y: 0, width: rastr.width, height: rastr.height))
                let kanaly = cil.assumingMemoryBound(to: Float16.self)
                for i in stride(from: 0, to: Int(w) * Int(h) * 4, by: 4) {
                    let alfa = kanaly[i + 3]
                    if alfa > 0 && alfa < 1 {
                        for k in 0..<3 { kanaly[i + k] /= alfa }
                    }
                }
                return
            }
        }
        let posun = obraz.transformed(by: CGAffineTransform(translationX: -plocha.minX, y: -plocha.minY))
        let meritko = posun.transformed(by: CGAffineTransform(
            scaleX: Double(w) / plocha.width, y: Double(h) / plocha.height))
        let cilObrazu = CIRenderDestination(bitmapData: cil, width: Int(w), height: Int(h),
                                              bytesPerRow: Int(w) * 8, format: .RGBAh)
        cilObrazu.colorSpace = pracovni
        cilObrazu.isFlipped = true
        cilObrazu.alphaMode = .unpremultiplied
        cilObrazu.isClamped = false
        cilObrazu.isDithered = false
        do {
            let k = kontext()
            k.zamek.lock()
            defer { k.zamek.unlock() }
            let uloha = try k.ci.startTask(toRender: meritko, to: cilObrazu)
            _ = try uloha.waitUntilCompleted()
        } catch {
            throw Zprava(t("Core Image nedokázalo vykreslit obraz. \(error.localizedDescription)", "Core Image couldn’t render the image. \(error.localizedDescription)"))
        }
    }
}

@_cdecl("tl_uloz")
func uloz(_ cesta: UnsafePointer<CChar>, _ w: UInt32, _ h: UInt32,
          _ rgba: UnsafePointer<UInt16>, _ kvalita: UInt8, _ tiff: Bool) -> UnsafeMutablePointer<CChar>? {
    most { try zapis(adresa(cesta), Int(w), Int(h), rgba, kvalita, tiff, srgb, [:]) }
}

func zapis(_ cil: URL, _ w: Int, _ h: Int, _ rgba: UnsafePointer<UInt16>,
           _ kvalita: UInt8, _ tiff: Bool, _ prostor: CGColorSpace,
           _ vlastnosti: [CFString: Any]) throws {
    let tmp = try docasna(cil)
    defer { try? FileManager.default.removeItem(at: tmp) }
    let pocet = w * h
    let velikost = pocet * (tiff ? 8 : 4)
    let poskytovatel: CGDataProvider?
    if tiff {
        // Vstup od Rustu zůstává platný do dokončení zápisu.
        poskytovatel = CGDataProvider(dataInfo: nil, data: rgba, size: velikost) { _, _, _ in }
    } else {
        guard let pamet = malloc(velikost) else { throw Zprava(t("Na uložení JPEG není dost paměti.", "Not enough memory to save the JPEG.")) }
        let osm = pamet.assumingMemoryBound(to: UInt8.self)
        for i in 0..<velikost { osm[i] = UInt8((UInt32(rgba[i]) + 128) / 257) }
        poskytovatel = CGDataProvider(dataInfo: nil, data: pamet, size: velikost) { _, data, _ in
            free(UnsafeMutableRawPointer(mutating: data))
        }
        if poskytovatel == nil { free(pamet) }
    }
    let bity = tiff ? 16 : 8
    let alfa = tiff ? CGImageAlphaInfo.last : CGImageAlphaInfo.noneSkipLast
    let bitmapa = CGBitmapInfo(rawValue: alfa.rawValue).union(tiff ? .byteOrder16Little : [])
    guard let poskytovatel,
          let obraz = CGImage(width: w, height: h, bitsPerComponent: bity, bitsPerPixel: bity * 4,
                              bytesPerRow: w * bity / 2, space: prostor, bitmapInfo: bitmapa,
                              provider: poskytovatel, decode: nil, shouldInterpolate: false, intent: .defaultIntent),
          let zapisovac = CGImageDestinationCreateWithURL(tmp as CFURL,
                        (tiff ? UTType.tiff : UTType.jpeg).identifier as CFString, 1, nil) else {
        throw Zprava(t("Fotografii se nepodařilo připravit k uložení.", "Couldn’t prepare the photo for saving."))
    }
    var volby = vlastnosti
    if !tiff { volby[kCGImageDestinationLossyCompressionQuality] = Double(kvalita) / 100 }
    CGImageDestinationAddImage(zapisovac, obraz, volby as CFDictionary)
    guard CGImageDestinationFinalize(zapisovac) else { throw Zprava(t("Fotografii se nepodařilo uložit.", "Couldn’t save the photo.")) }
    try presun(tmp, cil)
}

// Vstup pro testy můstku. Vytváří profil a EXIF přímo přes ImageIO.
@_cdecl("tl_test_fotka")
func testFotka(_ cesta: UnsafePointer<CChar>, _ rgba: UnsafePointer<UInt16>, _ p3: Bool)
    -> UnsafeMutablePointer<CChar>? {
    most {
        let prostor = p3 ? CGColorSpace(name: CGColorSpace.displayP3)! : srgb
        try zapis(adresa(cesta), 32, 16, rgba, 100, false, prostor, [
            kCGImagePropertyOrientation: 6,
            kCGImagePropertyTIFFDictionary: [kCGImagePropertyTIFFModel: "Zkušební fotoaparát"],
            kCGImagePropertyExifDictionary: [
                kCGImagePropertyExifExposureTime: 0.125,
                kCGImagePropertyExifFNumber: 4.0,
                kCGImagePropertyExifISOSpeedRatings: [200],
                kCGImagePropertyExifExposureBiasValue: -0.5,
                kCGImagePropertyExifDateTimeOriginal: "2026:12:24 00:00:00",
                kCGImagePropertyExifSubsecTimeOriginal: "125",
                kCGImagePropertyExifLensModel: "Zkušební objektiv"
            ]
        ])
    }
}
