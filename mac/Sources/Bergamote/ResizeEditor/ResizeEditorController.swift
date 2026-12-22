import AppKit
import BergamoteKit
import SwiftUI

/// Ouvre l'écran « Redimensionner » dans sa fenêtre, et la referme une fois les fichiers créés.
/// Bergamote n'a pas de fenêtre principale : celle-ci n'existe que le temps du réglage.
@MainActor
final class ResizeEditorController: NSObject, NSWindowDelegate {
    private var window: NSWindow?
    private var model: ResizeEditorModel?

    /// Ouvre l'écran pour ces images. `perform` exécute les réglages (avec ce qu'ils donnent pour
    /// l'image de l'aperçu) et renvoie le résultat à afficher. Renvoie faux, sans rien ouvrir,
    /// si la première image est illisible.
    func open(files: [URL], perform: @escaping @MainActor (ImageEdit, ImageEdit.Plan) async -> RadialMenuModel.Status) -> Bool {
        guard let first = files.first, let preview = try? FileConverter.preview(of: first, maxPixelSize: 1600) else { return false }
        close()
        let model = ResizeEditorModel(files: files, preview: preview.image, imageSize: (preview.width, preview.height))
        self.model = model

        let view = ResizeEditorView(
            model: model,
            cancel: { [weak self] in self?.close() },
            create: { [weak self, weak model] in
                guard let model, model.status == .idle || model.isFailed else { return }
                model.status = .working(model.title)
                Task {
                    let status = await perform(model.edit, model.plan)
                    model.status = status
                    guard case .done = status else { return }
                    try? await Task.sleep(for: .seconds(1.2))
                    // Entre-temps, un autre écran a pu remplacer celui-ci.
                    if self?.model === model { self?.close() }
                }
            })

        let window = NSWindow(
            contentRect: .zero, styleMask: [.titled, .closable], backing: .buffered, defer: false)
        window.title = model.title
        window.isReleasedWhenClosed = false
        window.delegate = self
        window.contentView = NSHostingView(rootView: view)
        window.setContentSize(window.contentView?.fittingSize ?? CGSize(width: ResizeEditorView.width, height: 560))
        // Sur l'écran où les fichiers viennent d'être lâchés.
        let screen = NSScreen.screens.first { $0.frame.contains(NSEvent.mouseLocation) } ?? NSScreen.main
        if let visible = screen?.visibleFrame {
            window.setFrameOrigin(NSPoint(x: visible.midX - window.frame.width / 2, y: visible.midY - window.frame.height / 2))
        } else {
            window.center()
        }
        self.window = window
        // App sans icône dans le Dock : il faut la mettre au premier plan pour que la fenêtre
        // reçoive le clavier.
        NSApp.activate(ignoringOtherApps: true)
        window.makeKeyAndOrderFront(nil)
        return true
    }

    func close() {
        window?.delegate = nil
        window?.close()
        window = nil
        model = nil
    }

    func windowWillClose(_ notification: Notification) {
        window = nil
        model = nil
    }
}

extension ResizeEditorModel {
    var isFailed: Bool {
        if case .failed = status { true } else { false }
    }
}
