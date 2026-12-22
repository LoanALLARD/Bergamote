import AppKit
import BergamoteKit
import SwiftUI
import UniformTypeIdentifiers

/// Le camembert : des parts en anneau autour d'un centre qui résume les fichiers. Une part qui
/// propose des choix (niveaux de compression) ouvre un second anneau quand on la survole.
struct RadialMenuView: View {
    static let size: CGFloat = 464
    static let outerRadius: CGFloat = 160
    static let innerRadius: CGFloat = 62
    /// Bord extérieur du sous-anneau des choix.
    static let subOuterRadius: CGFloat = 222

    let model: RadialMenuModel
    let perform: (FileAction, ActionChoice?, [URL]) -> Void

    var body: some View {
        ZStack {
            if let expanded = model.expanded {
                OptionRing(index: expanded.index, count: model.actions.count, action: expanded.action, highlighted: model.highlightedOption)
                    .transition(.opacity)
            }

            Circle()
                .fill(.ultraThinMaterial)
                .overlay(Circle().strokeBorder(.white.opacity(0.35), lineWidth: 1))
                .frame(width: Self.outerRadius * 2, height: Self.outerRadius * 2)
                .shadow(color: .black.opacity(0.25), radius: 16, y: 6)

            ForEach(Array(model.actions.enumerated()), id: \.element.id) { index, action in
                let isHighlighted = model.highlighted == index
                SliceShape(index: index, count: model.actions.count, innerRadius: Self.innerRadius + 6, outerRadius: Self.outerRadius - 6)
                    .fill(isHighlighted ? Color.accentColor.opacity(0.85) : Color.primary.opacity(0.07))
                SliceLabel(action: action, isHighlighted: isHighlighted)
                    .offset(Self.labelOffset(index: index, count: model.actions.count))
            }

            CenterLabel(model: model)
                .frame(width: (Self.innerRadius - 4) * 2, height: (Self.innerRadius - 4) * 2)
        }
        .frame(width: Self.size, height: Self.size)
        .contentShape(Rectangle())
        .animation(.easeOut(duration: 0.12), value: model.highlighted)
        .animation(.easeOut(duration: 0.12), value: model.highlightedOption)
        .onDrop(of: [.fileURL], delegate: WheelDropDelegate(model: model, perform: perform))
    }

    /// Point de la vue (origine en haut à gauche) dans le repère du cœur : centré, y vers le haut.
    private static func centered(_ location: CGPoint) -> CGPoint {
        CGPoint(x: location.x - size / 2, y: size / 2 - location.y)
    }

    /// Part sous un point de la vue.
    static func slice(at location: CGPoint, count: Int) -> Int? {
        WheelGeometry.slice(at: centered(location), count: count, innerRadius: innerRadius, outerRadius: outerRadius)
    }

    /// Part et choix sous un point de la vue ; `expanded` est la part dont le sous-anneau est
    /// ouvert, avec son nombre de choix.
    static func hit(at location: CGPoint, count: Int, expanded: (slice: Int, options: Int)?) -> WheelGeometry.Hit {
        WheelGeometry.hit(
            at: centered(location), count: count, innerRadius: innerRadius, outerRadius: outerRadius,
            subOuterRadius: subOuterRadius, expanded: expanded)
    }

    @MainActor
    static func hit(at location: CGPoint, in model: RadialMenuModel) -> WheelGeometry.Hit {
        hit(at: location, count: model.actions.count, expanded: model.expanded.map { ($0.index, $0.action.options.count) })
    }

    static func labelOffset(index: Int, count: Int) -> CGSize {
        offset(angle: WheelGeometry.centerAngle(of: index, count: count), radius: (innerRadius + outerRadius) / 2 + 4)
    }

    static func optionOffset(parent: Int, count: Int, option: Int, options: Int) -> CGSize {
        offset(
            angle: WheelGeometry.optionCenterAngle(parent: parent, count: count, option: option, options: options),
            radius: (outerRadius + subOuterRadius) / 2)
    }

    private static func offset(angle: CGFloat, radius: CGFloat) -> CGSize {
        CGSize(width: sin(angle) * radius, height: -cos(angle) * radius)
    }
}

/// Le sous-anneau d'une part : ses choix, posés sur un fond qui prolonge le disque. Le choix par
/// défaut (celui d'un dépôt sur la part elle-même) est teinté tant qu'aucun autre n'est visé.
private struct OptionRing: View {
    let index: Int
    let count: Int
    let action: FileAction
    let highlighted: Int?

    var body: some View {
        let options = action.options.count
        let width = WheelGeometry.optionWidth(count: count, options: options)
        let first = WheelGeometry.optionCenterAngle(parent: index, count: count, option: 0, options: options) - width / 2
        let span = width * CGFloat(options)
        // Un peu de marge de chaque côté, sauf si les choix font déjà le tour.
        let margin = min(0.04, (2 * CGFloat.pi - span) / 2)
        let tray = RingSector(start: first - margin, end: first + span + margin, innerRadius: RadialMenuView.outerRadius - 1, outerRadius: RadialMenuView.subOuterRadius)
        ZStack {
            tray.fill(.ultraThinMaterial)
            tray.stroke(.white.opacity(0.35), lineWidth: 1)
            ForEach(Array(action.options.enumerated()), id: \.element.id) { option, choice in
                let start = first + width * CGFloat(option)
                let isHighlighted = highlighted == option
                let isDefault = highlighted == nil && option == action.defaultOption
                RingSector(start: start + 0.02, end: start + width - 0.02, innerRadius: RadialMenuView.outerRadius + 5, outerRadius: RadialMenuView.subOuterRadius - 6)
                    .fill(isHighlighted ? Color.accentColor.opacity(0.85) : isDefault ? Color.accentColor.opacity(0.3) : Color.primary.opacity(0.07))
                Text(choice.title.uppercased())
                    .font(.system(size: 10, weight: .semibold))
                    .tracking(0.4)
                    .lineLimit(1)
                    .minimumScaleFactor(0.7)
                    .frame(width: 58)
                    .foregroundStyle(isHighlighted ? Color.white : Color.primary.opacity(0.85))
                    .offset(RadialMenuView.optionOffset(parent: index, count: count, option: option, options: options))
            }
        }
    }
}

/// Secteur d'anneau entre deux angles (radians depuis le haut, sens horaire). Tracé point par
/// point pour ne pas dépendre du sens des angles de SwiftUI dans son repère retourné.
struct RingSector: Shape {
    let start: CGFloat
    let end: CGFloat
    let innerRadius: CGFloat
    let outerRadius: CGFloat

    func path(in rect: CGRect) -> Path {
        let center = CGPoint(x: rect.midX, y: rect.midY)
        func point(_ radius: CGFloat, _ angle: CGFloat) -> CGPoint {
            CGPoint(x: center.x + sin(angle) * radius, y: center.y - cos(angle) * radius)
        }
        let steps = max(8, Int((end - start) / 0.05))
        var path = Path()
        path.move(to: point(outerRadius, start))
        for step in 1...steps { path.addLine(to: point(outerRadius, start + (end - start) * CGFloat(step) / CGFloat(steps))) }
        for step in (0...steps).reversed() { path.addLine(to: point(innerRadius, start + (end - start) * CGFloat(step) / CGFloat(steps))) }
        path.closeSubpath()
        return path
    }
}

/// Part du camembert : la part 0 est centrée en haut, puis sens horaire.
struct SliceShape: Shape {
    let index: Int
    let count: Int
    let innerRadius: CGFloat
    let outerRadius: CGFloat

    func path(in rect: CGRect) -> Path {
        let width = 2 * CGFloat.pi / CGFloat(max(count, 1))
        let gap: CGFloat = count > 1 ? 0.025 : 0
        let start = WheelGeometry.centerAngle(of: index, count: count) - width / 2 + gap
        return RingSector(start: start, end: start + width - 2 * gap, innerRadius: innerRadius, outerRadius: outerRadius).path(in: rect)
    }
}

private struct SliceLabel: View {
    let action: FileAction
    let isHighlighted: Bool

    var body: some View {
        VStack(spacing: 4) {
            Image(systemName: action.systemImage).font(.system(size: 17, weight: .medium))
            Text(action.title.uppercased())
                .font(.system(size: 10, weight: .semibold))
                .tracking(0.6)
                .lineLimit(1)
                .minimumScaleFactor(0.7)
        }
        .frame(width: 78)
        .foregroundStyle(isHighlighted ? Color.white : Color.primary.opacity(0.85))
    }
}

private struct CenterLabel: View {
    let model: RadialMenuModel

    var body: some View {
        ZStack {
            Circle().fill(.regularMaterial)
            VStack(spacing: 3) {
                switch model.status {
                case .idle:
                    Text(model.kind.title.uppercased()).font(.system(size: 9, weight: .bold)).foregroundStyle(.secondary)
                    Text(model.summary).font(.system(size: 11, weight: .semibold)).multilineTextAlignment(.center)
                case .working(let title):
                    ProgressView().controlSize(.small)
                    Text(title).font(.system(size: 10, weight: .semibold))
                case .done(let message):
                    Image(systemName: "checkmark.circle.fill").font(.title2).foregroundStyle(.green)
                    Text(message).font(.system(size: 9)).multilineTextAlignment(.center)
                case .failed(let message):
                    Image(systemName: "exclamationmark.triangle.fill").font(.title2).foregroundStyle(.orange)
                    Text(message).font(.system(size: 9)).multilineTextAlignment(.center)
                }
            }
            .padding(10)
        }
    }
}

/// Dépôt sur le camembert : la part visée suit le curseur, son sous-anneau s'ouvre s'il y en a
/// un, et lâcher les fichiers lance l'action avec le choix visé (ou le choix par défaut).
/// Déposer sur notre propre fenêtre donne aussi à l'app sandboxée l'accès à ces fichiers.
struct WheelDropDelegate: DropDelegate {
    let model: RadialMenuModel
    let perform: (FileAction, ActionChoice?, [URL]) -> Void

    func validateDrop(info: DropInfo) -> Bool {
        model.status == .idle && info.hasItemsConforming(to: [.fileURL])
    }

    func dropUpdated(info: DropInfo) -> DropProposal? {
        let hit = RadialMenuView.hit(at: info.location, in: model)
        if hit.slice != model.highlighted || hit.option != model.highlightedOption {
            model.highlighted = hit.slice
            model.highlightedOption = hit.option
            if hit.slice != nil { WheelSound.tick() }
        }
        return DropProposal(operation: hit.slice == nil ? .forbidden : .copy)
    }

    func dropExited(info: DropInfo) {
        model.highlighted = nil
        model.highlightedOption = nil
    }

    func performDrop(info: DropInfo) -> Bool {
        let hit = RadialMenuView.hit(at: info.location, in: model)
        guard let index = hit.slice else { return false }
        let action = model.actions[index]
        let choice = action.choice(hit.option)
        let providers = info.itemProviders(for: [.fileURL])
        let collector = DroppedURLCollector(count: providers.count) { urls in perform(action, choice, urls) }
        for (position, provider) in providers.enumerated() {
            _ = provider.loadObject(ofClass: URL.self) { url, _ in
                Task { @MainActor in collector.receive(url, at: position) }
            }
        }
        return true
    }
}

/// Rassemble les URL chargées en parallèle, dans l'ordre du glisser (utile pour fusionner en PDF).
@MainActor
final class DroppedURLCollector {
    private var urls: [URL?]
    private var remaining: Int
    private let completion: ([URL]) -> Void

    init(count: Int, completion: @escaping ([URL]) -> Void) {
        urls = Array(repeating: nil, count: count)
        remaining = count
        self.completion = completion
        if count == 0 { completion([]) }
    }

    func receive(_ url: URL?, at position: Int) {
        urls[position] = url
        remaining -= 1
        if remaining == 0 { completion(urls.compactMap { $0 }) }
    }
}
