import AppKit
import BergamoteKit
import Observation
import SwiftUI

/// État d'une compression affichée : une vidéo prend du temps, le camembert s'efface et cette
/// fenêtre montre où elle en est.
@MainActor
@Observable
final class CompressionModel {
    enum Status: Equatable {
        case running
        /// Message, et ce qui a été gagné (« 184 Mo → 41 Mo »).
        case done(String, String?)
        case failed(String)
        case cancelled
    }

    let files: [URL]
    private(set) var progress = CompressionProgress(index: 0, fraction: 0)
    /// « 42 % · encore 2 min »
    private(set) var detail = L("progress.preparing")
    var status = Status.running
    @ObservationIgnored private let started = Date()

    init(files: [URL]) {
        self.files = files
    }

    var title: String {
        files.count == 1
            ? L("progress.title_one", ["name": files[0].lastPathComponent])
            : L("progress.title_many", ["count": String(files.count)])
    }

    /// « Fichier 2 sur 5 », s'il y en a plusieurs.
    var step: String? {
        files.count > 1 ? L("progress.step", ["index": String(progress.index + 1), "count": String(files.count)]) : nil
    }

    func update(_ progress: CompressionProgress, elapsed: TimeInterval? = nil) {
        // Les rapports arrivent d'un autre fil : le dernier peut suivre la fin.
        guard status == .running, progress.fraction >= self.progress.fraction else { return }
        self.progress = progress
        if progress.fraction > 0 {
            detail = CompressionProgress.text(fraction: progress.fraction, elapsed: elapsed ?? Date().timeIntervalSince(started))
        }
    }
}

struct CompressionView: View {
    static let width: CGFloat = 340

    let model: CompressionModel
    let cancel: () -> Void
    let close: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text(model.title)
                .font(.headline)
                .lineLimit(1)
                .truncationMode(.middle)
            switch model.status {
            case .running:
                ProgressView(value: model.progress.fraction)
                HStack {
                    Text([model.step, model.detail].compactMap(\.self).joined(separator: " · "))
                        .font(.callout)
                        .foregroundStyle(.secondary)
                        .monospacedDigit()
                    Spacer()
                    Button(L("progress.cancel"), action: cancel)
                }
            case .done(let message, let saving):
                result(message, detail: saving, icon: "checkmark.circle.fill", color: .green)
            case .failed(let message):
                result(message, detail: nil, icon: "exclamationmark.triangle.fill", color: .orange)
            case .cancelled:
                result(L("progress.cancelled"), detail: nil, icon: "xmark.circle.fill", color: .secondary)
            }
        }
        .padding(16)
        .frame(width: Self.width, alignment: .leading)
        .frame(minHeight: 100)
    }

    private func result(_ message: String, detail: String?, icon: String, color: Color) -> some View {
        HStack(alignment: .top, spacing: 8) {
            Image(systemName: icon).foregroundStyle(color)
            VStack(alignment: .leading, spacing: 2) {
                Text(message).fixedSize(horizontal: false, vertical: true)
                if let detail { Text(detail).foregroundStyle(.secondary).monospacedDigit() }
            }
            Spacer()
            Button(L("settings.close"), action: close)
        }
        .font(.callout)
    }
}

/// Mène les compressions de vidéos, chacune dans sa petite fenêtre, sous la barre des menus. Elle
/// ne prend pas le clavier : on continue à travailler pendant ce temps.
@MainActor
final class CompressionController {
    private var panels: [NSPanel] = []

    /// Compresse ces fichiers. `work` fait le travail et rend compte de l'avancement ; `finished`
    /// reçoit le résultat, une seule fois.
    func start(
        files: [URL],
        work: @escaping @Sendable (_ progress: @escaping @Sendable (CompressionProgress) -> Void) async throws -> CompressionReport,
        finished: @escaping @MainActor (CompressionModel.Status) -> Void
    ) {
        let model = CompressionModel(files: files)
        let panel = NSPanel(contentRect: .zero, styleMask: [.titled, .nonactivatingPanel, .fullSizeContentView], backing: .buffered, defer: false)
        let task = Task { try await work { progress in Task { @MainActor in model.update(progress) } } }
        panel.contentView = NSHostingView(rootView: CompressionView(
            model: model,
            cancel: { task.cancel() },
            close: { [weak self, weak panel] in self?.close(panel) }))
        show(panel, title: model.title)

        Task {
            do {
                let report = try await task.value
                model.status = .done(FileConverter.summary(ofCreated: report.outputs.count), report.saving)
            } catch is CancellationError {
                model.status = .cancelled
            } catch {
                model.status = .failed(error.localizedDescription)
            }
            finished(model.status)
            // Une erreur reste affichée jusqu'à ce qu'on l'ait lue.
            if case .failed = model.status { return }
            try? await Task.sleep(for: .seconds(model.status == .cancelled ? 1.5 : 5))
            close(panel)
        }
    }

    private func show(_ panel: NSPanel, title: String) {
        panel.title = title
        panel.titleVisibility = .hidden
        panel.titlebarAppearsTransparent = true
        panel.isMovableByWindowBackground = true
        panel.isFloatingPanel = true
        panel.hidesOnDeactivate = false
        panel.isReleasedWhenClosed = false
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        let size = panel.contentView?.fittingSize ?? CGSize(width: CompressionView.width, height: 110)
        panel.setContentSize(size)
        // En haut à droite de l'écran où l'on vient de lâcher les fichiers, sous les précédentes.
        let screen = NSScreen.screens.first { $0.frame.contains(NSEvent.mouseLocation) } ?? NSScreen.main
        if let visible = screen?.visibleFrame {
            let offset = CGFloat(panels.count) * (panel.frame.height + 8)
            panel.setFrameOrigin(NSPoint(x: visible.maxX - panel.frame.width - 16, y: max(visible.maxY - panel.frame.height - 12 - offset, visible.minY)))
        }
        panels.append(panel)
        panel.orderFrontRegardless()
    }

    private func close(_ panel: NSPanel?) {
        guard let panel, panels.contains(panel) else { return }
        panels.removeAll { $0 === panel }
        panel.close()
    }
}
