import BergamoteKit
import Foundation
import Observation

/// État du camembert affiché.
@MainActor
@Observable
final class RadialMenuModel {
    enum Status: Equatable {
        case idle
        case working(String)
        case done(String)
        case failed(String)
    }

    private(set) var kind: WheelKind = .conversion
    private(set) var files: [URL] = []
    private(set) var actions: [FileAction] = []
    var highlighted: Int?
    /// Choix visé dans le sous-anneau de la part `highlighted`.
    var highlightedOption: Int?
    var status: Status = .idle
    /// Résultat de la dernière action, affiché dans le panneau de la barre des menus.
    var lastResult: String?

    func configure(kind: WheelKind, files: [URL], actions: [FileAction]) {
        self.kind = kind
        self.files = files
        self.actions = actions
        highlighted = nil
        highlightedOption = nil
        status = .idle
    }

    /// La part visée, si elle ouvre un sous-anneau de choix.
    var expanded: (index: Int, action: FileAction)? {
        guard status == .idle, let index = highlighted, actions.indices.contains(index), !actions[index].options.isEmpty else { return nil }
        return (index, actions[index])
    }

    /// « 3 JPG · 39,7 Mo » au centre du camembert (texte du cœur partagé).
    var summary: String { FileSummary.describe(files) }
}
