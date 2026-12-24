import Foundation
import AVFoundation
import VideoToolbox
import CoreVideo

private func kodek(_ druh: UInt32) -> AVVideoCodecType {
    switch druh {
    case 0: return .h264
    case 1: return .hevc
    default: return .proRes422HQ
    }
}

private func typ(_ druh: UInt32) -> AVFileType { druh == 2 ? .mov : .mp4 }

private func rozmerPlatny(_ druh: UInt32, _ w: UInt32, _ h: UInt32) -> Bool {
    druh <= 2 && w > 0 && h > 0 && w <= UInt32(Int32.max) && h <= UInt32(Int32.max)
        && (druh == 2 || (w % 2 == 0 && h % 2 == 0))
}

private func mezKodeku(_ druh: UInt32, _ w: UInt32, _ h: UInt32) -> Bool {
    switch druh {
    case 0: return min(w, h) <= 4320 && UInt64(w) * UInt64(h) <= 7680 * 4320
    case 1: return max(w, h) <= 8192
    default: return true
    }
}

private func formatPixelu(_ druh: UInt32) -> OSType {
    druh == 0 ? kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
        : druh == 1 ? kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange
        : kCVPixelFormatType_422YpCbCr10BiPlanarVideoRange
}

private func nastaveni(_ druh: UInt32, _ w: UInt32, _ h: UInt32, _ fps: UInt32, _ kvalita: UInt8, _ tokCile: UInt32 = 0, _ mezToku: UInt32 = 0)
    -> [String: Any] {
    var volby: [String: Any] = [
        AVVideoCodecKey: kodek(druh), AVVideoWidthKey: w, AVVideoHeightKey: h,
        AVVideoColorPropertiesKey: [
            AVVideoColorPrimariesKey: AVVideoColorPrimaries_ITU_R_709_2,
            AVVideoTransferFunctionKey: AVVideoTransferFunction_ITU_R_709_2,
            AVVideoYCbCrMatrixKey: AVVideoYCbCrMatrix_ITU_R_709_2
        ]
    ]
    if druh != 2 {
        let hustota = 0.35 * pow(Double(kvalita) / 85, 2)
        let tok = tokCile == 0 ? Double(w) * Double(h) * Double(fps) * hustota : Double(tokCile)
        var komprese: [String: Any] = [
            AVVideoAverageBitRateKey: Int(min(Double(Int32.max), max(64_000, tok))),
            AVVideoExpectedSourceFrameRateKey: fps,
            AVVideoMaxKeyFrameIntervalKey: fps,
            AVVideoAllowFrameReorderingKey: false,
            AVVideoProfileLevelKey: druh == 0 ? AVVideoProfileLevelH264HighAutoLevel : kVTProfileLevel_HEVC_Main10_AutoLevel as String
        ]
        if mezToku > 0 {
            komprese[kVTCompressionPropertyKey_DataRateLimits as String] = [Int(mezToku / 8), 1]
        }
        volby[AVVideoCompressionPropertiesKey] = komprese
    }
    return volby
}

private let zamek = NSLock()
private var podpora: [String: Bool] = [:]

@_cdecl("tl_umi")
func umi(_ druh: UInt32, _ w: UInt32, _ h: UInt32) -> Bool {
    autoreleasepool {
        guard rozmerPlatny(druh, w, h), mezKodeku(druh, w, h) else { return false }
        let klic = "\(druh):\(w):\(h)"
        zamek.lock()
        defer { zamek.unlock() }
        if let vysledek = podpora[klic] { return vysledek }
        var relace: VTCompressionSession?
        let stav = VTCompressionSessionCreate(allocator: nil, width: Int32(w), height: Int32(h),
            codecType: druh == 0 ? kCMVideoCodecType_H264 : druh == 1 ? kCMVideoCodecType_HEVC : kCMVideoCodecType_AppleProRes422HQ,
            encoderSpecification: nil, imageBufferAttributes: nil, compressedDataAllocator: nil,
            outputCallback: nil, refcon: nil, compressionSessionOut: &relace)
        if stav == kVTAllocationFailedErr { return false }
        var vysledek = false
        if stav == noErr, let relace {
            defer { VTCompressionSessionInvalidate(relace) }
            let profil = druh == 1 ? kVTProfileLevel_HEVC_Main10_AutoLevel : kVTProfileLevel_H264_High_AutoLevel
            let pripraveno = druh == 2
                || (VTSessionSetProperty(relace, key: kVTCompressionPropertyKey_ProfileLevel, value: profil) == noErr
                    && VTSessionSetProperty(relace, key: kVTCompressionPropertyKey_AllowFrameReordering,
                                            value: kCFBooleanFalse) == noErr)
            let priprava = pripraveno ? VTCompressionSessionPrepareToEncodeFrames(relace) : nil
            if priprava == kVTAllocationFailedErr { return false }
            if priprava == noErr {
                if druh == 2 && UInt64(w) * UInt64(h) <= 40_000_000 {
                    vysledek = true
                } else {
                    guard let uspech = zkusebniSnimek(relace, druh, w, h) else { return false }
                    vysledek = uspech
                }
            }
        }
        podpora[klic] = vysledek
        return vysledek
    }
}

private final class Zkouska: @unchecked Sendable {
    private let zamek = NSLock()
    private var hotovo: Bool? = false

    func uloz(_ vysledek: Bool?) {
        zamek.lock()
        hotovo = vysledek
        zamek.unlock()
    }

    func uspech() -> Bool? {
        zamek.lock()
        defer { zamek.unlock() }
        return hotovo
    }
}

// Nedostatek paměti (nil) není trvalá vlastnost kodéru.
private func zkusebniSnimek(_ relace: VTCompressionSession, _ druh: UInt32, _ w: UInt32, _ h: UInt32) -> Bool? {
    var pamet: CVPixelBuffer?
    let volby = [kCVPixelBufferIOSurfacePropertiesKey as String: [String: Int]()] as CFDictionary
    guard CVPixelBufferCreate(nil, Int(w), Int(h), formatPixelu(druh), volby, &pamet) == kCVReturnSuccess,
          let pamet, CVPixelBufferLockBaseAddress(pamet, []) == kCVReturnSuccess else { return nil }
    for i in 0..<CVPixelBufferGetPlaneCount(pamet) {
        if let zaklad = CVPixelBufferGetBaseAddressOfPlane(pamet, i) {
            memset(zaklad, 0, CVPixelBufferGetHeightOfPlane(pamet, i) * CVPixelBufferGetBytesPerRowOfPlane(pamet, i))
        }
    }
    CVPixelBufferUnlockBaseAddress(pamet, [])
    let zkouska = Zkouska()
    let stav = VTCompressionSessionEncodeFrame(relace, imageBuffer: pamet, presentationTimeStamp: .zero,
        duration: CMTime(value: 1, timescale: 30), frameProperties: nil, infoFlagsOut: nil) { stav, vlajky, vzorek in
        if stav == kVTAllocationFailedErr { zkouska.uloz(nil); return }
        guard stav == noErr, !vlajky.contains(.frameDropped), let vzorek else { return }
        zkouska.uloz(CMSampleBufferGetTotalSampleSize(vzorek) > 0)
    }
    guard stav == noErr else { return stav == kVTAllocationFailedErr ? nil : false }
    let konec = VTCompressionSessionCompleteFrames(relace, untilPresentationTimeStamp: .invalid)
    guard konec != kVTAllocationFailedErr, let uspech = zkouska.uspech() else { return nil }
    return konec == noErr && uspech
}

// Převod přes lineární světlo do přenosové funkce Rec.709 odpovídá značkám videa.
// Přehrávač se správou barev tak může převést obraz zpět do prostoru displeje.
private let prenos: [Float] = (0...65535).map {
    let v = Double($0) / 65535
    let l = v <= 0.04045 ? v / 12.92 : pow((v + 0.055) / 1.055, 2.4)
    return Float(l < 0.018 ? 4.5 * l : 1.099 * pow(l, 0.45) - 0.099)
}

@inline(__always) private func slozky(_ rgba: UnsafePointer<UInt16>) -> (Float, Float, Float) {
    let r = prenos[Int(rgba[0])]
    let g = prenos[Int(rgba[1])]
    let b = prenos[Int(rgba[2])]
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b
    return (y, (b - y) / 1.8556, (r - y) / 1.5748)
}

private func vypln(_ buffer: CVPixelBuffer, _ data: UnsafePointer<UInt16>, _ deset: Bool,
                   _ krokY: Int, _ w: Int, _ h: Int) throws {
    guard CVPixelBufferLockBaseAddress(buffer, []) == kCVReturnSuccess else {
        throw Zprava(t("Paměť snímku nelze uzamknout.", "Couldn’t lock frame memory."))
    }
    defer { CVPixelBufferUnlockBaseAddress(buffer, []) }
    guard let jas = CVPixelBufferGetBaseAddressOfPlane(buffer, 0),
          let barva = CVPixelBufferGetBaseAddressOfPlane(buffer, 1) else {
        throw Zprava(t("Video snímek nemá očekávaný formát.", "The video frame has an unexpected format."))
    }
    let radekJ = CVPixelBufferGetBytesPerRowOfPlane(buffer, 0)
    let radekB = CVPixelBufferGetBytesPerRowOfPlane(buffer, 1)
    @inline(__always) func zapis(_ radek: UnsafeMutableRawPointer, _ x: Int, _ v: Float) {
        if deset {
            radek.assumingMemoryBound(to: UInt16.self)[x] = UInt16((v * 4).rounded()) << 6
        } else {
            radek.assumingMemoryBound(to: UInt8.self)[x] = UInt8(v.rounded())
        }
    }
    let vyskaPasu = 16 * krokY
    DispatchQueue.concurrentPerform(iterations: (h + vyskaPasu - 1) / vyskaPasu) { pas in
        for y in stride(from: pas * vyskaPasu, to: min(h, (pas + 1) * vyskaPasu), by: krokY) {
            let uv = barva + (y / krokY) * radekB
            for x in stride(from: 0, to: w, by: 2) {
                var cb: Float = 0
                var cr: Float = 0
                for dy in 0..<krokY {
                    let radek = jas + min(y + dy, h - 1) * radekJ
                    for dx in 0..<2 {
                        let sloupec = min(x + dx, w - 1)
                        let (l, b, r) = slozky(data + 4 * (min(y + dy, h - 1) * w + sloupec))
                        zapis(radek, sloupec, 16 + 219 * l)
                        cb += b
                        cr += r
                    }
                }
                zapis(uv, x, 128 + 112 / Float(krokY) * cb)
                if (x + 2) * (deset ? 2 : 1) <= radekB {
                    zapis(uv, x + 1, 128 + 112 / Float(krokY) * cr)
                }
            }
        }
    }
    CVBufferSetAttachment(buffer, kCVImageBufferColorPrimariesKey, kCVImageBufferColorPrimaries_ITU_R_709_2, .shouldPropagate)
    CVBufferSetAttachment(buffer, kCVImageBufferTransferFunctionKey, kCVImageBufferTransferFunction_ITU_R_709_2, .shouldPropagate)
    CVBufferSetAttachment(buffer, kCVImageBufferYCbCrMatrixKey, kCVImageBufferYCbCrMatrix_ITU_R_709_2, .shouldPropagate)
}

private final class ZapisVidea {
    let cil: URL
    let tmp: URL
    let zapisovac: AVAssetWriter
    let vstup: AVAssetWriterInput
    let adapter: AVAssetWriterInputPixelBufferAdaptor
    let fps: Int32
    let w: Int
    let h: Int
    let druh: UInt32
    var pocet: Int64 = 0

    init(_ cil: URL, _ druh: UInt32, _ w: UInt32, _ h: UInt32, _ fps: UInt32, _ kvalita: UInt8, _ tok: UInt32, _ mezToku: UInt32) throws {
        guard rozmerPlatny(druh, w, h) else {
            throw Zprava(t("H.264 a HEVC vyžadují kladné sudé rozměry videa.", "H.264 and HEVC require positive, even video dimensions."))
        }
        guard mezKodeku(druh, w, h) else {
            throw Zprava(t("Kodér nepodporuje požadované rozměry videa.", "The encoder doesn’t support these video dimensions."))
        }
        guard fps > 0, fps <= UInt32(Int32.max) else { throw Zprava(t("Neplatná snímková frekvence.", "Invalid frame rate.")) }
        self.cil = cil
        tmp = try docasna(cil)
        self.druh = druh
        self.fps = Int32(fps)
        self.w = Int(w)
        self.h = Int(h)
        zapisovac = try AVAssetWriter(outputURL: tmp, fileType: typ(druh))
        zapisovac.shouldOptimizeForNetworkUse = tok != 0
        let volby = nastaveni(druh, w, h, fps, kvalita, tok, mezToku)
        guard zapisovac.canApply(outputSettings: volby, forMediaType: .video) else {
            throw Zprava(t("Kodér nepodporuje požadované nastavení videa.", "The encoder doesn’t support these video settings."))
        }
        vstup = AVAssetWriterInput(mediaType: .video, outputSettings: volby)
        adapter = AVAssetWriterInputPixelBufferAdaptor(assetWriterInput: vstup, sourcePixelBufferAttributes: [
            kCVPixelBufferPixelFormatTypeKey as String: formatPixelu(druh),
            kCVPixelBufferWidthKey as String: w,
            kCVPixelBufferHeightKey as String: h,
            kCVPixelBufferIOSurfacePropertiesKey as String: [:]
        ])
        guard zapisovac.canAdd(vstup) else { throw Zprava(t("Nelze přidat obrazovou stopu.", "Couldn’t add the video track.")) }
        zapisovac.add(vstup)
        guard zapisovac.startWriting() else {
            let chyba = selhani()
            try? FileManager.default.removeItem(at: tmp)
            throw chyba
        }
        zapisovac.startSession(atSourceTime: .zero)
    }

    func selhani() -> Zprava {
        Zprava(t("Zápis videa selhal. \(zapisovac.error?.localizedDescription ?? "")", "Couldn’t write the video. \(zapisovac.error?.localizedDescription ?? "")"))
    }

    deinit {
        if zapisovac.status == .writing { zapisovac.cancelWriting() }
        try? FileManager.default.removeItem(at: tmp)
    }

    func overCekani(_ mez: DispatchTime, _ zruseno: () -> Bool) throws {
        if zruseno() { throw Zprava(t("Export je zrušený.", "Export canceled.")) }
        guard DispatchTime.now() < mez else { throw Zprava(t("Kodér pět minut nereaguje.", "The encoder hasn’t responded for five minutes.")) }
    }

    func pridej(_ rgba: UnsafePointer<UInt16>, _ zruseno: () -> Bool) throws {
        let mez = DispatchTime.now() + .seconds(300)
        while !vstup.isReadyForMoreMediaData {
            guard zapisovac.status == .writing else { throw selhani() }
            try overCekani(mez, zruseno)
            Thread.sleep(forTimeInterval: 0.005)
        }
        guard zapisovac.status == .writing else { throw selhani() }
        guard let fond = adapter.pixelBufferPool else { throw selhani() }
        var pamet: CVPixelBuffer?
        var stav: CVReturn
        if w * h > 40_000_000 {
            let volby = [kCVPixelBufferPoolAllocationThresholdKey as String: 3] as CFDictionary
            while true {
                stav = CVPixelBufferPoolCreatePixelBufferWithAuxAttributes(nil, fond, volby, &pamet)
                if stav != kCVReturnWouldExceedAllocationThreshold { break }
                guard zapisovac.status == .writing else { throw selhani() }
                try overCekani(mez, zruseno)
                Thread.sleep(forTimeInterval: 0.005)
            }
        } else {
            stav = CVPixelBufferPoolCreatePixelBuffer(nil, fond, &pamet)
        }
        guard stav == kCVReturnSuccess, let pamet else {
            throw Zprava(t("Nelze vyhradit paměť pro video snímek.", "Couldn’t allocate memory for the video frame."))
        }
        try vypln(pamet, rgba, druh != 0, druh == 2 ? 1 : 2, w, h)
        guard adapter.append(pamet, withPresentationTime: CMTime(value: pocet, timescale: fps)) else {
            throw selhani()
        }
        pocet += 1
    }

    func dokonci(_ zruseno: () -> Bool) throws {
        guard zapisovac.status == .writing, pocet > 0 else { throw selhani() }
        zapisovac.endSession(atSourceTime: CMTime(value: pocet, timescale: fps))
        vstup.markAsFinished()
        let signal = DispatchSemaphore(value: 0)
        zapisovac.finishWriting { signal.signal() }
        let mez = DispatchTime.now() + .seconds(300)
        while signal.wait(timeout: .now() + .milliseconds(50)) == .timedOut {
            let stav = zapisovac.status
            if stav == .completed { break }
            guard stav == .writing else { throw selhani() }
            try overCekani(mez, zruseno)
        }
        guard zapisovac.status == .completed else { throw selhani() }
        try presun(tmp, cil)
    }
}

@_cdecl("tl_video")
func video(_ cesta: UnsafePointer<CChar>, _ druh: UInt32, _ w: UInt32, _ h: UInt32, _ fps: UInt32,
           _ kvalita: UInt8, _ tok: UInt32, _ mezToku: UInt32, _ ven: UnsafeMutablePointer<UnsafeMutableRawPointer?>) -> UnsafeMutablePointer<CChar>? {
    most { ven.pointee = Unmanaged.passRetained(try ZapisVidea(adresa(cesta), druh, w, h, fps, kvalita, tok, mezToku)).toOpaque() }
}

@_cdecl("tl_pridej")
func pridej(_ stav: UnsafeMutableRawPointer, _ data: UnsafePointer<UInt16>, _ stop: UnsafeRawPointer, _ zruseno: @convention(c) (UnsafeRawPointer) -> Bool) -> UnsafeMutablePointer<CChar>? {
    most { try Unmanaged<ZapisVidea>.fromOpaque(stav).takeUnretainedValue().pridej(data) { zruseno(stop) } }
}

@_cdecl("tl_dokonci")
func dokonci(_ stav: UnsafeMutableRawPointer, _ stop: UnsafeRawPointer, _ zruseno: @convention(c) (UnsafeRawPointer) -> Bool) -> UnsafeMutablePointer<CChar>? {
    most { try Unmanaged<ZapisVidea>.fromOpaque(stav).takeUnretainedValue().dokonci { zruseno(stop) } }
}

@_cdecl("tl_zrus")
func zrus(_ stav: UnsafeMutableRawPointer) {
    autoreleasepool { Unmanaged<ZapisVidea>.fromOpaque(stav).release() }
}

private func cti(_ url: URL, _ nastaveni: [String: Any]?) throws
    -> (AVAssetReader, AVAssetReaderTrackOutput, AVAssetTrack) {
    let asset = AVURLAsset(url: url)
    guard let stopa = asset.tracks(withMediaType: .video).first else {
        throw Zprava(t("V souboru není čitelná obrazová stopa.", "The file has no readable video track."))
    }
    let ctecka = try AVAssetReader(asset: asset)
    let vystup = AVAssetReaderTrackOutput(track: stopa, outputSettings: nastaveni)
    vystup.alwaysCopiesSampleData = false
    guard ctecka.canAdd(vystup) else { throw Zprava(t("Obrazovou stopu nelze číst.", "Couldn’t read the video track.")) }
    ctecka.add(vystup)
    guard ctecka.startReading() else { throw Zprava(t("Obrazovou stopu nelze otevřít.", "Couldn’t open the video track.")) }
    return (ctecka, vystup, stopa)
}

@_cdecl("tl_info")
func info(_ cesta: UnsafePointer<CChar>, _ cisla: UnsafeMutablePointer<UInt32>,
          _ fps: UnsafeMutablePointer<Double>, _ kod: UnsafeMutablePointer<UInt32>) -> UnsafeMutablePointer<CChar>? {
    most {
        let (ctecka, vystup, stopa) = try cti(adresa(cesta), nil)
        guard let prvni = stopa.formatDescriptions.first,
              CFGetTypeID(prvni as CFTypeRef) == CMFormatDescriptionGetTypeID() else {
            throw Zprava(t("Chybí popis video formátu.", "The video format description is missing."))
        }
        let popis = prvni as! CMFormatDescription
        let velikost = CMVideoFormatDescriptionGetDimensions(popis)
        guard velikost.width > 0, velikost.height > 0 else { throw Zprava(t("Neplatné rozměry videa.", "Invalid video dimensions.")) }
        cisla[0] = UInt32(velikost.width)
        cisla[1] = UInt32(velikost.height)
        cisla[2] = 0
        fps.pointee = Double(stopa.nominalFrameRate)
        kod.pointee = CMFormatDescriptionGetMediaSubType(popis)
        // Čtečka vrací i prázdné značky bez obrazu a může spojit víc snímků do jednoho bufferu.
        while let pocet = autoreleasepool(invoking: {
            vystup.copyNextSampleBuffer().map { CMSampleBufferGetNumSamples($0) }
        }) {
            cisla[2] += UInt32(pocet)
        }
        guard ctecka.status == .completed else { throw Zprava(t("Počet snímků nelze zjistit.", "Couldn’t determine the frame count.")) }
    }
}

private func doSrgb(_ vzorek: UInt8) -> UInt8 {
    let v = Double(vzorek) / 255
    let l = v < 0.081 ? v / 4.5 : pow((v + 0.099) / 1.099, 1 / 0.45)
    let s = l <= 0.0031308 ? 12.92 * l : 1.055 * pow(l, 1 / 2.4) - 0.055
    return UInt8((s * 255).rounded())
}

private let zpet = (0...255).map { doSrgb(UInt8($0)) }

@_cdecl("tl_snimek")
func snimek(_ cesta: UnsafePointer<CChar>, _ index: UInt32, _ stav: UnsafeMutableRawPointer,
            _ alokuj: Alokuj) -> UnsafeMutablePointer<CChar>? {
    most {
        let (ctecka, vystup, _) = try cti(adresa(cesta), [
            kCVPixelBufferPixelFormatTypeKey as String: kCVPixelFormatType_32BGRA
        ])
        defer { ctecka.cancelReading() }
        for _ in 0..<index {
            guard autoreleasepool(invoking: { vystup.copyNextSampleBuffer() != nil }) else {
                throw Zprava(t("Požadovaný snímek ve videu chybí.", "The requested frame is missing from the video."))
            }
        }
        guard let vzorek = vystup.copyNextSampleBuffer(), let pamet = vzorek.imageBuffer,
              CVPixelBufferLockBaseAddress(pamet, .readOnly) == kCVReturnSuccess else {
            throw Zprava(t("Požadovaný snímek videa nelze přečíst.", "Couldn’t read the requested video frame."))
        }
        defer { CVPixelBufferUnlockBaseAddress(pamet, .readOnly) }
        let w = CVPixelBufferGetWidth(pamet)
        let h = CVPixelBufferGetHeight(pamet)
        guard let zdroj = CVPixelBufferGetBaseAddress(pamet),
              let cil = alokuj(stav, UInt32(w), UInt32(h))?.assumingMemoryBound(to: UInt8.self) else {
            throw Zprava(t("Na video snímek není dost paměti.", "Not enough memory for the video frame."))
        }
        for y in 0..<h {
            let radek = (zdroj + y * CVPixelBufferGetBytesPerRow(pamet)).assumingMemoryBound(to: UInt8.self)
            for x in 0..<w {
                let k = x * 4
                let i = (y * w + x) * 4
                cil[i] = zpet[Int(radek[k + 2])]
                cil[i + 1] = zpet[Int(radek[k + 1])]
                cil[i + 2] = zpet[Int(radek[k])]
                cil[i + 3] = 255
            }
        }
    }
}
