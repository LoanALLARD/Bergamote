import BergamoteKit
import Foundation
import os
import Testing
@testable import Bergamote

/// Des réglages gardés en mémoire : les tests n'écrivent rien dans les préférences du Mac.
final class MemoryDefaults: UserDefaults {
    private var values: [String: Any] = [:]

    init() { super.init(suiteName: nil)! }

    override func object(forKey key: String) -> Any? { values[key] }
    override func string(forKey key: String) -> String? { values[key] as? String }
    override func set(_ value: Any?, forKey key: String) { values[key] = value }
    override func set(_ value: Bool, forKey key: String) { values[key] = value }
}

/// La vérification des mises à jour, avec des réponses préparées : rien ne part sur le réseau.
@MainActor
@Suite("Mises à jour")
struct UpdateCheckerTests {
    static let page = "https://github.com/LoanALLARD/Bergamote/releases/latest"
    let defaults = MemoryDefaults()
    let requests = OSAllocatedUnfairLock(initialState: 0)

    private func checker(_ answer: UpdateAnswer, current: String = "0.1.0") -> UpdateChecker {
        UpdateChecker(defaults: defaults, currentVersion: current) { [requests] in
            requests.withLock { $0 += 1 }
            return answer
        }
    }

    @Test func aNewerVersionIsOfferedUntilItIsInstalled() async {
        let checker = checker(.release(AppUpdate(version: "0.2.0", url: Self.page)))
        #expect(checker.available == nil && checker.canCheck)
        await checker.checkIfDue()
        #expect(checker.available?.version == "0.2.0")

        // Relancée sans réseau, l'app la propose toujours ; une fois installée, plus rien.
        #expect(self.checker(.unreachable).available?.version == "0.2.0")
        #expect(self.checker(.unreachable, current: "0.2.0").available == nil)
    }

    @Test func oneRequestADayAndNoneWhenTurnedOff() async {
        let checker = checker(.release(AppUpdate(version: "0.1.0", url: Self.page)))
        let start = Date(timeIntervalSince1970: 1_800_000_000)
        await checker.checkIfDue(now: start)
        await checker.checkIfDue(now: start.addingTimeInterval(23 * 3600))
        #expect(requests.withLock { $0 } == 1 && checker.available == nil && checker.status == .upToDate)
        await checker.checkIfDue(now: start.addingTimeInterval(25 * 3600))
        #expect(requests.withLock { $0 } == 2)

        defaults.set(false, forKey: UpdateChecker.enabledKey)
        await checker.checkIfDue(now: start.addingTimeInterval(100 * 3600))
        #expect(requests.withLock { $0 } == 2)
        // « Vérifier », dans les réglages, marche quand même.
        await checker.check(now: start.addingTimeInterval(100 * 3600))
        #expect(requests.withLock { $0 } == 3)
    }

    @Test func aFailureIsQuietUnlessAsked() async {
        let checker = checker(.unreachable)
        await checker.checkIfDue()
        #expect(checker.status == .idle)
        // Sans réponse, la vérification du jour reste à faire.
        await checker.checkIfDue()
        #expect(requests.withLock { $0 } == 2)
        await checker.check()
        #expect(checker.status == .failed && checker.statusText == L("update.failed"))
    }

    @Test func anAddressFromElsewhereIsNeverOffered() async {
        let checker = checker(.release(AppUpdate(version: "9.0.0", url: "https://example.com/Bergamote.dmg")))
        await checker.check()
        #expect(checker.available == nil)
        // Même glissée dans les réglages enregistrés.
        defaults.set("9.0.0", forKey: UpdateChecker.versionKey)
        defaults.set("https://example.com/Bergamote.dmg", forKey: UpdateChecker.urlKey)
        #expect(self.checker(.unreachable).available == nil)
    }

    @Test func theServiceAnswerIsReadAsTheCoreWritesIt() {
        #expect(AppUpdate(json: "{\"version\":\"0.2.0\",\"url\":\"\(Self.page)\"}")
            == AppUpdate(version: "0.2.0", url: Self.page))
        #expect(AppUpdate(json: "{") == nil)
    }
}
