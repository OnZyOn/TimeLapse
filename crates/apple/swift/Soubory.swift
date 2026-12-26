import CoreServices
import Foundation

typealias PrijmiSoubor = @convention(c) (UnsafePointer<CChar>?) -> Void

/// Dvojklik na projekt a soubory puštěné na ikonu v Docku posílá systém jako událost.
private final class PrijemSouboru: NSObject {
    private let prijmi: PrijmiSoubor

    init(_ prijmi: @escaping PrijmiSoubor) {
        self.prijmi = prijmi
    }

    @objc func otevri(_ udalost: NSAppleEventDescriptor, odpoved: NSAppleEventDescriptor) {
        guard let seznam = udalost.paramDescriptor(forKeyword: AEKeyword(keyDirectObject)) else { return }
        // Jediný soubor nemusí přijít jako seznam.
        let polozky = seznam.numberOfItems > 0
            ? (1...seznam.numberOfItems).compactMap { seznam.atIndex($0) } : [seznam]
        for url in polozky.compactMap(\.fileURLValue) where url.isFileURL {
            url.path.withCString { prijmi($0) }
        }
        // Prázdná cesta uzavře dávku.
        prijmi(nil)
    }
}

nonisolated(unsafe) private var prijem: PrijemSouboru?

// Knihovna okna událost neobslouží. Obsluha se musí zapsat před koncem spouštění,
// jinak by se ztratil soubor, kterým se aplikace spustila.
@_cdecl("tl_prijem_souboru")
func prijemSouboru(_ prijmi: @escaping PrijmiSoubor) {
    let p = PrijemSouboru(prijmi)
    prijem = p
    NotificationCenter.default.addObserver(
        forName: Notification.Name("NSApplicationWillFinishLaunchingNotification"), object: nil, queue: nil
    ) { _ in
        guard let p = prijem else { return }
        NSAppleEventManager.shared().setEventHandler(
            p, andSelector: #selector(PrijemSouboru.otevri(_:odpoved:)),
            forEventClass: AEEventClass(kCoreEventClass), andEventID: AEEventID(kAEOpenDocuments))
    }
}
