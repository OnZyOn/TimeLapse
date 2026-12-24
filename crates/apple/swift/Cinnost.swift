import Foundation

private final class Cinnost {
    let token: NSObjectProtocol

    init() {
        token = ProcessInfo.processInfo.beginActivity(
            options: [.userInitiated, .idleSystemSleepDisabled],
            reason: "TimeLapse"
        )
    }

    deinit {
        ProcessInfo.processInfo.endActivity(token)
    }
}

@_cdecl("tl_cinnost_zacni")
func tl_cinnost_zacni() -> UnsafeMutableRawPointer {
    Unmanaged.passRetained(Cinnost()).toOpaque()
}

@_cdecl("tl_cinnost_ukonci")
func tl_cinnost_ukonci(_ ukazatel: UnsafeMutableRawPointer) {
    Unmanaged<Cinnost>.fromOpaque(ukazatel).release()
}
