import Foundation
import Synchronization

private let anglicky = Atomic<Bool>(false)

@_cdecl("tl_jazyk")
func nastavJazyk(_ en: Bool) { anglicky.store(en, ordering: .relaxed) }

/// Slovensky mluvícím je čeština bližší než angličtina.
@_cdecl("tl_system_cesky")
func systemCesky() -> Bool {
    let prvni = Locale.preferredLanguages.first ?? "en"
    return prvni.hasPrefix("cs") || prvni.hasPrefix("sk")
}

/// Text podle jazyka aplikace.
func t(_ cs: @autoclosure () -> String, _ en: @autoclosure () -> String) -> String {
    anglicky.load(ordering: .relaxed) ? en() : cs()
}
